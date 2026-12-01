use serde::Serialize;

use crate::dashboard::DashboardSpec;

/// Normalized dashboard document imported from a Grafana source.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct ImportedDashboard {
    /// Dashboard-domain definition built from the source document.
    pub(crate) spec: DashboardSpec,
    /// Warnings produced while importing the document.
    pub(crate) diagnostics: Vec<ImportDiagnostic>,
}

/// A warning produced while importing a Grafana dashboard.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct ImportDiagnostic {
    /// Stable diagnostic code.
    pub(crate) code: String,
    /// JSON-ish source path for the warning.
    pub(crate) path: String,
    /// Human-readable diagnostic message.
    pub(crate) message: String,
}

impl ImportDiagnostic {
    pub(super) fn new(code: &str, path: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code: code.to_string(),
            path: path.into(),
            message: message.into(),
        }
    }
}
