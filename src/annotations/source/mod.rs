mod command;
mod file;

use crate::annotations::config::AnnotationSourceConfig;
use crate::annotations::provider::AnnotationProvider;

/// Exposed to the annotations state tests, which write oversized files to
/// check last-good snapshot retention.
#[cfg(test)]
pub(super) use file::MAX_FILE_BYTES;

pub(crate) fn build_provider(source: AnnotationSourceConfig) -> Box<dyn AnnotationProvider> {
    match source {
        AnnotationSourceConfig::File(path) => Box::new(file::JsonlFileProvider::new(path)),
        AnnotationSourceConfig::Command(config) => Box::new(command::CommandProvider::new(config)),
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::time::Duration;

    use crate::annotations::config::{AnnotationCommandConfig, AnnotationSourceConfig};
    use crate::annotations::provider::{AnnotationRefreshContext, ProviderPoll};

    use super::build_provider;

    fn temp_path(name: &str) -> PathBuf {
        let suffix = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!(
            "grafatui-provider-{name}-{}-{suffix}.jsonl",
            std::process::id()
        ))
    }

    #[tokio::test]
    async fn builds_file_provider_that_loads_jsonl() {
        let path = temp_path("construction");
        tokio::fs::write(
            &path,
            "{\"time\":\"2026-08-12T10:00:00Z\",\"text\":\"deploy\"}\n",
        )
        .await
        .unwrap();
        let mut provider = build_provider(AnnotationSourceConfig::File(path.clone()));
        let context = AnnotationRefreshContext::from_unix_window(200, Duration::from_secs(10));

        let ProviderPoll::Loaded(snapshot) = provider.refresh(&context).await else {
            panic!("expected file provider to load a snapshot");
        };
        assert_eq!(snapshot.events()[0].text, "deploy");

        tokio::fs::remove_file(path).await.unwrap();
    }

    #[tokio::test]
    async fn builds_command_provider_that_identifies_spawn_failure() {
        let missing_program = std::env::temp_dir()
            .join(format!(
                "grafatui-missing-provider-factory-{}",
                std::process::id()
            ))
            .to_string_lossy()
            .into_owned();
        let mut provider =
            build_provider(AnnotationSourceConfig::Command(AnnotationCommandConfig {
                program: missing_program.clone(),
                args: Vec::new(),
                timeout: Duration::from_secs(1),
            }));
        let context = AnnotationRefreshContext::from_unix_window(200, Duration::from_secs(10));

        let ProviderPoll::Failed(error) = provider.refresh(&context).await else {
            panic!("expected command provider spawn failure");
        };
        assert!(error.to_string().contains(&missing_program));
        assert!(error.to_string().contains("could not start"));
    }
}
