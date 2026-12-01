use anyhow::{Context, Result};
use serde_json::Value;

use super::result::ImportedDashboard;
use super::{classic, import, model, v2};

/// Serialization of a dashboard file, chosen from its extension.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum DocumentFormat {
    Json,
    Yaml,
}

impl DocumentFormat {
    pub(super) fn from_path(path: &std::path::Path) -> Self {
        match path
            .extension()
            .and_then(|extension| extension.to_str())
            .map(str::to_ascii_lowercase)
            .as_deref()
        {
            Some("yaml" | "yml") => Self::Yaml,
            _ => Self::Json,
        }
    }
}

pub(crate) fn load_grafana_dashboard(path: &std::path::Path) -> Result<ImportedDashboard> {
    let data = std::fs::read_to_string(path)
        .with_context(|| format!("reading grafana dashboard: {}", path.display()))?;
    import_document(&data, DocumentFormat::from_path(path))
}

pub(super) fn import_document(data: &str, format: DocumentFormat) -> Result<ImportedDashboard> {
    let value = parse_document(data, format)?;
    if format == DocumentFormat::Yaml {
        ensure_v2_yaml_resource(&value)?;
    }
    import::finish(detect_and_adapt(value)?)
}

/// Parses a dashboard document into JSON values.
///
/// Grafana exports Classic dashboards as JSON and V2 resources as JSON or YAML.
/// Both formats feed the same importer, so YAML is converted to `serde_json::Value`.
pub(super) fn parse_document(data: &str, format: DocumentFormat) -> Result<Value> {
    match format {
        DocumentFormat::Json => {
            serde_json::from_str(data).context("parsing Grafana dashboard JSON")
        }
        DocumentFormat::Yaml => parse_yaml(data),
    }
}

fn parse_yaml(data: &str) -> Result<Value> {
    let value: Value = serde_saphyr::from_str(data).context("parsing Grafana dashboard YAML")?;
    anyhow::ensure!(
        value.is_object(),
        "parsing Grafana dashboard YAML: expected a mapping at the document root"
    );
    Ok(value)
}

fn ensure_v2_yaml_resource(value: &Value) -> Result<()> {
    match value.get("apiVersion") {
        Some(Value::String(version)) if version == v2::V2_API_VERSION => Ok(()),
        Some(Value::String(version)) => anyhow::bail!(
            "unsupported Grafana YAML resource apiVersion `{version}` at apiVersion; supported YAML resource version is `{}`",
            v2::V2_API_VERSION
        ),
        Some(_) => anyhow::bail!(
            "invalid Grafana YAML resource apiVersion at apiVersion: expected a string"
        ),
        None => anyhow::bail!(
            "invalid Grafana V2 YAML resource at apiVersion: missing required field `apiVersion`"
        ),
    }
}

fn detect_and_adapt(value: Value) -> Result<model::Dashboard> {
    match value.get("apiVersion") {
        None => {
            if value.as_object().is_some_and(|object| {
                ["kind", "spec", "metadata", "status"]
                    .iter()
                    .any(|marker| object.contains_key(*marker))
            }) {
                anyhow::bail!(
                    "invalid Grafana dashboard resource at apiVersion: missing required field `apiVersion`"
                );
            }
            classic::adapt(value)
        }
        Some(Value::String(version)) if version == v2::V2_API_VERSION => v2::adapt(value),
        Some(Value::String(version)) => anyhow::bail!(
            "unsupported Grafana dashboard resource apiVersion `{version}` at apiVersion; supported resource version is `{}`",
            v2::V2_API_VERSION
        ),
        Some(_) => anyhow::bail!(
            "invalid Grafana dashboard resource apiVersion at apiVersion: expected a string"
        ),
    }
}

#[cfg(test)]
pub(super) fn parse_grafana_dashboard(data: &str) -> Result<ImportedDashboard> {
    import_document(data, DocumentFormat::Json)
}
