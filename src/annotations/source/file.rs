use std::path::PathBuf;

use crate::annotations::codec::{AnnotationLoadError, parse_jsonl};
use crate::annotations::model::{AnnotationEvent, AnnotationSnapshot};
use crate::annotations::provider::{
    AnnotationProvider, AnnotationProviderError, AnnotationRefreshContext, ProviderFuture,
    ProviderPoll,
};

#[derive(Debug, Clone, PartialEq, Eq)]
enum SourceFingerprint {
    Missing,
    Present {
        len: u64,
        modified: std::time::SystemTime,
    },
}

/// Largest annotation file read; larger files are rejected with a warning.
pub(crate) const MAX_FILE_BYTES: u64 = 16 * 1024 * 1024;

#[derive(Debug)]
pub(crate) struct JsonlFileProvider {
    path: PathBuf,
    last_seen: Option<SourceFingerprint>,
    max_bytes: u64,
}

impl JsonlFileProvider {
    pub(crate) fn new(path: PathBuf) -> Self {
        Self {
            path,
            last_seen: None,
            max_bytes: MAX_FILE_BYTES,
        }
    }

    /// Reads the file, failing once it exceeds `max_bytes`. The limit applies
    /// to what is read, not the size seen beforehand, so a file growing in the
    /// meantime is still bounded.
    async fn read_limited(&self) -> std::io::Result<Option<String>> {
        use tokio::io::AsyncReadExt;

        let file = tokio::fs::File::open(&self.path).await?;
        let mut bytes = Vec::new();
        file.take(self.max_bytes + 1)
            .read_to_end(&mut bytes)
            .await?;
        if bytes.len() as u64 > self.max_bytes {
            return Ok(None);
        }
        String::from_utf8(bytes)
            .map(Some)
            .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, error))
    }

    fn too_large(&self) -> AnnotationProviderError {
        AnnotationProviderError::new(
            AnnotationLoadError::new(
                self.path.display().to_string(),
                format!(
                    "annotation file exceeds the {} MiB limit",
                    self.max_bytes / (1024 * 1024)
                ),
            )
            .to_string(),
        )
    }

    async fn poll_file(&mut self) -> ProviderPoll {
        let fingerprint = match tokio::fs::metadata(&self.path).await {
            Ok(metadata) => match metadata.modified() {
                Ok(modified) => SourceFingerprint::Present {
                    len: metadata.len(),
                    modified,
                },
                Err(error) => return ProviderPoll::Failed(self.io_error(error)),
            },
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                SourceFingerprint::Missing
            }
            Err(error) => return ProviderPoll::Failed(self.io_error(error)),
        };

        if self.last_seen.as_ref() == Some(&fingerprint) {
            return ProviderPoll::Unchanged;
        }

        match fingerprint {
            SourceFingerprint::Missing => {
                self.last_seen = Some(SourceFingerprint::Missing);
                ProviderPoll::Failed(AnnotationProviderError::new(
                    AnnotationLoadError::new(
                        self.path.display().to_string(),
                        "annotation file does not exist",
                    )
                    .to_string(),
                ))
            }
            SourceFingerprint::Present { len, .. } if len > self.max_bytes => {
                self.last_seen = Some(fingerprint);
                ProviderPoll::Failed(self.too_large())
            }
            SourceFingerprint::Present { len, modified } => match self.read_limited().await {
                Ok(None) => {
                    self.last_seen = Some(SourceFingerprint::Present { len, modified });
                    ProviderPoll::Failed(self.too_large())
                }
                Ok(Some(input)) => {
                    self.last_seen = Some(SourceFingerprint::Present { len, modified });
                    match parse_jsonl(&input) {
                        Ok(events) => ProviderPoll::Loaded(AnnotationSnapshot::new(
                            events.into_iter().map(AnnotationEvent::from).collect(),
                        )),
                        Err(error) => ProviderPoll::Failed(AnnotationProviderError::new(
                            error
                                .with_source(self.path.display().to_string())
                                .to_string(),
                        )),
                    }
                }
                Err(error) => ProviderPoll::Failed(self.io_error(error)),
            },
        }
    }

    fn io_error(&self, error: std::io::Error) -> AnnotationProviderError {
        AnnotationProviderError::new(
            AnnotationLoadError::new(
                self.path.display().to_string(),
                format!("could not read annotation file: {error}"),
            )
            .to_string(),
        )
    }
}

impl AnnotationProvider for JsonlFileProvider {
    fn refresh<'a>(&'a mut self, _context: &'a AnnotationRefreshContext) -> ProviderFuture<'a> {
        Box::pin(async move { self.poll_file().await })
    }

    fn invalidate_after_discard(&mut self) {
        self.last_seen = None;
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::time::Duration;

    use crate::annotations::provider::{
        AnnotationProvider, AnnotationRefreshContext, ProviderPoll,
    };

    use super::JsonlFileProvider;

    fn temp_path(name: &str) -> PathBuf {
        let suffix = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!(
            "grafatui-annotations-{name}-{}-{suffix}.jsonl",
            std::process::id()
        ))
    }

    fn refresh_context() -> AnnotationRefreshContext {
        AnnotationRefreshContext::from_unix_window(200, Duration::from_secs(100))
    }

    #[tokio::test]
    async fn loads_only_after_metadata_changes() {
        let path = temp_path("changed");
        tokio::fs::write(
            &path,
            "{\"time\":\"2026-07-23T14:30:00Z\",\"text\":\"deploy\"}\n",
        )
        .await
        .unwrap();
        let mut provider = JsonlFileProvider::new(path.clone());
        let context = refresh_context();

        assert!(
            matches!(provider.refresh(&context).await, ProviderPoll::Loaded(snapshot) if snapshot.len() == 1)
        );
        assert!(matches!(
            provider.refresh(&context).await,
            ProviderPoll::Unchanged
        ));

        tokio::fs::write(&path, "").await.unwrap();
        assert!(
            matches!(provider.refresh(&context).await, ProviderPoll::Loaded(snapshot) if snapshot.len() == 0)
        );

        tokio::fs::remove_file(path).await.unwrap();
    }

    #[tokio::test]
    async fn oversized_files_are_rejected_without_rereading() {
        let path = temp_path("oversized");
        std::fs::write(
            &path,
            r#"{"time":"2026-07-23T13:00:00Z","text":"too much"}"#,
        )
        .unwrap();
        let mut provider = JsonlFileProvider::new(path.clone());
        provider.max_bytes = 16;

        let ProviderPoll::Failed(error) = provider.refresh(&refresh_context()).await else {
            panic!("expected a size warning");
        };
        let unchanged = provider.refresh(&refresh_context()).await;

        assert!(error.to_string().contains("limit"), "{error}");
        assert!(matches!(unchanged, ProviderPoll::Unchanged));
        std::fs::remove_file(path).unwrap();
    }

    #[tokio::test]
    async fn discarded_load_can_be_retried_after_source_cache_invalidation() {
        let path = temp_path("discarded-load");
        std::fs::write(
            &path,
            "{\"time\":\"2026-07-23T14:30:00Z\",\"text\":\"deploy\"}\n",
        )
        .unwrap();
        let mut provider = JsonlFileProvider::new(path.clone());
        let context = refresh_context();

        assert!(matches!(
            provider.refresh(&context).await,
            ProviderPoll::Loaded(_)
        ));
        assert!(matches!(
            provider.refresh(&context).await,
            ProviderPoll::Unchanged
        ));
        provider.invalidate_after_discard();
        assert!(matches!(
            provider.refresh(&context).await,
            ProviderPoll::Loaded(_)
        ));

        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn snapshots_keep_only_the_newest_events() {
        use crate::annotations::model::{AnnotationSnapshot, MAX_EVENTS};

        let events = (0..MAX_EVENTS + 3)
            .rev()
            .map(|second| crate::annotations::test_event_at(second as f64, "event"))
            .collect();

        let snapshot = AnnotationSnapshot::new(events);

        assert_eq!(snapshot.len(), MAX_EVENTS);
        assert_eq!(snapshot.events()[0].time.timestamp(), 3);
    }

    #[tokio::test]
    async fn reports_missing_then_loads_when_file_appears() {
        let path = temp_path("appears");
        let mut provider = JsonlFileProvider::new(path.clone());
        let context = refresh_context();

        assert!(matches!(
            provider.refresh(&context).await,
            ProviderPoll::Failed(_)
        ));
        assert!(matches!(
            provider.refresh(&context).await,
            ProviderPoll::Unchanged
        ));

        tokio::fs::write(
            &path,
            "{\"time\":\"2026-07-23T14:30:00Z\",\"text\":\"deploy\"}\n",
        )
        .await
        .unwrap();
        assert!(
            matches!(provider.refresh(&context).await, ProviderPoll::Loaded(snapshot) if snapshot.len() == 1)
        );

        tokio::fs::remove_file(path).await.unwrap();
    }

    #[tokio::test]
    async fn invalid_replacement_is_reported_as_failed() {
        let path = temp_path("invalid");
        tokio::fs::write(
            &path,
            "{\"time\":\"2026-07-23T14:30:00Z\",\"text\":\"deploy\"}\n",
        )
        .await
        .unwrap();
        let mut provider = JsonlFileProvider::new(path.clone());
        let context = refresh_context();
        assert!(matches!(
            provider.refresh(&context).await,
            ProviderPoll::Loaded(_)
        ));

        tokio::fs::write(&path, "{\"time\":").await.unwrap();
        assert!(matches!(
            provider.refresh(&context).await,
            ProviderPoll::Failed(_)
        ));
        assert!(matches!(
            provider.refresh(&context).await,
            ProviderPoll::Unchanged
        ));

        tokio::fs::remove_file(path).await.unwrap();
    }

    #[tokio::test]
    async fn retries_read_failure_when_metadata_fingerprint_is_unchanged() {
        let path = temp_path("read-retry");
        let valid = b"{\"time\":\"2026-07-23T14:30:00Z\",\"text\":\"deploy\"}\n";
        let mut invalid_utf8 = valid.to_vec();
        let text_start = invalid_utf8
            .windows(b"deploy".len())
            .position(|window| window == b"deploy")
            .unwrap();
        invalid_utf8[text_start] = 0xff;
        tokio::fs::write(&path, invalid_utf8).await.unwrap();
        let initial_metadata = tokio::fs::metadata(&path).await.unwrap();
        let initial_modified = initial_metadata.modified().unwrap();
        let mut provider = JsonlFileProvider::new(path.clone());
        let context = refresh_context();

        assert!(
            matches!(provider.refresh(&context).await, ProviderPoll::Failed(error) if error.to_string().contains("could not read annotation file"))
        );

        tokio::fs::write(&path, valid).await.unwrap();
        std::fs::OpenOptions::new()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(initial_modified)
            .unwrap();
        let recovered_metadata = tokio::fs::metadata(&path).await.unwrap();
        assert_eq!(recovered_metadata.len(), initial_metadata.len());
        assert_eq!(recovered_metadata.modified().unwrap(), initial_modified);

        assert!(matches!(
            provider.refresh(&context).await,
            ProviderPoll::Loaded(snapshot) if snapshot.len() == 1
        ));

        tokio::fs::remove_file(path).await.unwrap();
    }
}
