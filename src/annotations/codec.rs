use std::fmt;

use chrono::{DateTime, Utc};
use serde::Deserialize;

use super::model::{AnnotationEvent, AnnotationTarget};

/// A validated annotation event as parsed from one JSONL line.
///
/// The codec is pure: it knows the wire format, not where the text came
/// from. Errors describe the offending line; attach a source label with
/// [`AnnotationLoadError::with_source`] before displaying them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RawAnnotationEvent {
    pub(crate) time: DateTime<Utc>,
    pub(crate) text: String,
    pub(crate) tags: Vec<String>,
    pub(crate) target: AnnotationTarget,
}

impl From<RawAnnotationEvent> for AnnotationEvent {
    fn from(raw: RawAnnotationEvent) -> Self {
        Self {
            time: raw.time,
            text: raw.text,
            tags: raw.tags,
            target: raw.target,
        }
    }
}

#[derive(Deserialize)]
struct WireAnnotationEvent {
    time: String,
    text: String,
    #[serde(default)]
    tags: Vec<String>,
    #[serde(default)]
    panel_titles: WirePanelTitles,
}

#[derive(Default, Deserialize)]
#[serde(untagged)]
enum WirePanelTitles {
    Null(()),
    Titles(Vec<String>),
    #[default]
    Missing,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AnnotationLoadError {
    source: String,
    line: Option<usize>,
    reason: String,
}

impl AnnotationLoadError {
    /// An error that is not tied to a specific line, already labeled with
    /// the source it came from.
    pub(crate) fn new(source: impl Into<String>, reason: impl Into<String>) -> Self {
        Self {
            source: source.into(),
            line: None,
            reason: reason.into(),
        }
    }

    #[cfg(test)]
    pub(crate) fn line(&self) -> Option<usize> {
        self.line
    }

    /// Attaches the label identifying where the annotation text came from,
    /// so the message reads `{source}:{line}: {reason}`, or `{source}:
    /// {reason}` when no line applies.
    pub(crate) fn with_source(mut self, source: impl Into<String>) -> Self {
        self.source = source.into();
        self
    }

    fn at_line(line: usize, reason: impl Into<String>) -> Self {
        Self {
            source: String::new(),
            line: Some(line),
            reason: reason.into(),
        }
    }
}

impl fmt::Display for AnnotationLoadError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.line {
            Some(line) => write!(formatter, "{}:{line}: {}", self.source, self.reason),
            None => write!(formatter, "{}: {}", self.source, self.reason),
        }
    }
}

impl std::error::Error for AnnotationLoadError {}

pub(crate) fn parse_jsonl(input: &str) -> Result<Vec<RawAnnotationEvent>, AnnotationLoadError> {
    let mut events = Vec::new();

    for (index, line) in input.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }

        let line_number = index + 1;
        let wire: WireAnnotationEvent = serde_json::from_str(line).map_err(|error| {
            AnnotationLoadError::at_line(
                line_number,
                format!(
                    "invalid annotation event (time, text, tags, and panel_titles must have valid types): {error}"
                ),
            )
        })?;
        let time = DateTime::parse_from_rfc3339(&wire.time)
            .map_err(|error| {
                AnnotationLoadError::at_line(
                    line_number,
                    format!("time must be an RFC 3339 timestamp: {error}"),
                )
            })?
            .with_timezone(&Utc);

        if wire.text.trim().is_empty() {
            return Err(AnnotationLoadError::at_line(
                line_number,
                "text must not be empty",
            ));
        }
        if wire.tags.iter().any(|tag| tag.trim().is_empty()) {
            return Err(AnnotationLoadError::at_line(
                line_number,
                "tags must not contain empty strings",
            ));
        }

        let target = match wire.panel_titles {
            WirePanelTitles::Missing => AnnotationTarget::All,
            WirePanelTitles::Null(()) => {
                return Err(AnnotationLoadError::at_line(
                    line_number,
                    "panel_titles must not be null",
                ));
            }
            WirePanelTitles::Titles(titles) if titles.is_empty() => {
                return Err(AnnotationLoadError::at_line(
                    line_number,
                    "panel_titles must contain at least one title",
                ));
            }
            WirePanelTitles::Titles(titles)
                if titles.iter().any(|title| title.trim().is_empty()) =>
            {
                return Err(AnnotationLoadError::at_line(
                    line_number,
                    "panel_titles must not contain blank strings",
                ));
            }
            WirePanelTitles::Titles(titles) => {
                AnnotationTarget::PanelTitles(titles.into_iter().collect())
            }
        };

        events.push(RawAnnotationEvent {
            time,
            text: wire.text,
            tags: wire.tags,
            target,
        });
    }

    Ok(events)
}

#[cfg(test)]
mod tests {
    use crate::annotations::model::AnnotationTarget;

    use super::parse_jsonl;

    #[test]
    fn parses_valid_jsonl_and_ignores_blank_lines_and_unknown_fields() {
        let input = concat!(
            "\n",
            r#"{"time":"2026-07-23T14:30:00+02:00","text":"deploy","tags":["prod"],"extra":1}"#,
            "\n",
            r#"{"time":"2026-07-23T13:00:00Z","text":"rollback"}"#,
            "\n",
        );

        let events = parse_jsonl(input).unwrap();

        assert_eq!(events.len(), 2);
        assert_eq!(events[0].text, "deploy");
        assert_eq!(events[0].tags, vec!["prod"]);
        assert_eq!(events[1].tags, Vec::<String>::new());
    }

    #[test]
    fn parses_optional_panel_titles_and_deduplicates_them() {
        let events = parse_jsonl(
            concat!(
                r#"{"time":"2026-08-11T14:30:00Z","text":"global"}"#,
                "\n",
                r#"{"time":"2026-08-11T14:31:00Z","text":"targeted","panel_titles":["CPU","CPU","Errors"]}"#,
            ),
        )
        .unwrap();

        assert_eq!(events[0].target, AnnotationTarget::All);
        assert_eq!(
            events[1].target,
            AnnotationTarget::PanelTitles(
                ["CPU".to_string(), "Errors".to_string()]
                    .into_iter()
                    .collect()
            )
        );
    }

    #[test]
    fn rejects_empty_or_blank_panel_titles_with_line_numbers() {
        for input in [
            r#"{"time":"2026-08-11T14:30:00Z","text":"x","panel_titles":[]}"#,
            r#"{"time":"2026-08-11T14:30:00Z","text":"x","panel_titles":["  "]}"#,
        ] {
            let error = parse_jsonl(input).unwrap_err();
            assert_eq!(error.line(), Some(1));
            assert!(error.to_string().contains("panel_titles"));
        }
    }

    #[test]
    fn rejects_null_panel_titles_with_line_number() {
        let error =
            parse_jsonl(r#"{"time":"2026-08-11T14:30:00Z","text":"x","panel_titles":null}"#)
                .unwrap_err();

        assert_eq!(error.line(), Some(1));
        assert!(error.to_string().contains("panel_titles"));
    }

    #[test]
    fn rejects_invalid_required_fields_with_line_number() {
        let error = parse_jsonl("{\"time\":1700000000000,\"text\":\"deploy\"}\n")
            .unwrap_err()
            .with_source("events.jsonl");

        assert_eq!(error.line(), Some(1));
        assert!(error.to_string().contains("events.jsonl:1"));
        assert!(error.to_string().contains("time"));
    }

    #[test]
    fn rejects_blank_text_and_tags() {
        let blank_text = parse_jsonl(r#"{"time":"2026-07-23T14:30:00Z","text":"  "}"#).unwrap_err();
        assert!(blank_text.to_string().contains("text must not be empty"));

        let blank_tag =
            parse_jsonl(r#"{"time":"2026-07-23T14:30:00Z","text":"deploy","tags":[""]}"#)
                .unwrap_err();
        assert!(
            blank_tag
                .to_string()
                .contains("tags must not contain empty strings")
        );
    }
}
