//! Immutable variable declarations and lexical scope topology.
//!
//! A declaration describes what a variable *is* as imported from a Grafana
//! dashboard: its name, query, refresh policy, repeatability, all-option
//! semantics, and the selection saved in the dashboard document. Resolved
//! options, selections, errors, and classic values are runtime state owned by
//! `crate::app::variables::VariableRuntime`, which is constructed from these
//! declarations and never rewrites them.

/// Transparent scope identifier; preserves the existing scope/index semantics.
pub(crate) type VariableScopeId = usize;

/// A value/text pair for one option of a variable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct VariableOption {
    pub(crate) value: String,
    pub(crate) text: String,
}

/// When Grafana re-runs a variable query after the dashboard loads.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum VariableRefreshPolicy {
    #[default]
    OnLoad,
    OnTimeRangeChange,
}

/// A Prometheus-backed template variable query.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct QueryVariable {
    /// Variable name used in PromQL expressions.
    pub(crate) name: String,
    /// Prometheus variable query expression.
    pub(crate) query: String,
    /// Optional Grafana regex extractor.
    pub(crate) regex: Option<String>,
    /// JSON-ish source path for the variable query.
    pub(crate) query_path: String,
    /// When the query re-runs after the dashboard loads.
    pub(crate) refresh: VariableRefreshPolicy,
}

/// The selection a dashboard document saved for a variable.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct SavedSelection {
    pub(crate) values: Vec<String>,
    pub(crate) texts: Vec<String>,
    pub(crate) options: Vec<VariableOption>,
}

/// Selection controls available for a dashboard variable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PickerOptions {
    pub(crate) multi: bool,
    pub(crate) include_all: bool,
}

/// One declared variable: immutable semantics plus its saved defaults.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct VariableDeclaration {
    pub(crate) name: String,
    pub(crate) picker: Option<PickerOptions>,
    /// Whether the saved selection is "All".
    pub(crate) all: bool,
    /// Custom value substituted when "All" is selected.
    pub(crate) all_value: Option<String>,
    /// Whether repeating panels may expand over this variable's selection.
    pub(crate) repeatable: bool,
    pub(crate) query: Option<QueryVariable>,
    /// Selection saved in the dashboard document; seeds the runtime.
    pub(crate) saved: SavedSelection,
}

/// Lexical scope of section-local variables.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct VariableScope {
    pub(crate) parent: Option<VariableScopeId>,
    pub(crate) variables: Vec<VariableDeclaration>,
}

/// Immutable variable declarations and scope topology of a dashboard.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct VariableDeclarations {
    /// Scope 0 is the dashboard root; section scopes point at their parent.
    pub(crate) scopes: Vec<VariableScope>,
    /// Panel index to the scope declaring its section-local variables.
    pub(crate) panel_scopes: Vec<VariableScopeId>,
    /// Classic (flat) query variables from `templating.list`.
    pub(crate) classic: Vec<QueryVariable>,
}

impl Default for VariableDeclarations {
    fn default() -> Self {
        Self {
            scopes: vec![VariableScope::default()],
            panel_scopes: Vec::new(),
            classic: Vec::new(),
        }
    }
}

impl VariableDeclarations {
    /// The declaration a scope chain lookup finds for `name`.
    #[cfg(test)]
    pub(crate) fn declaration(
        &self,
        mut scope: VariableScopeId,
        name: &str,
    ) -> Option<&VariableDeclaration> {
        loop {
            let current = self.scopes.get(scope)?;
            if let Some(found) = current
                .variables
                .iter()
                .rev()
                .find(|variable| variable.name == name)
            {
                return Some(found);
            }
            scope = current.parent?;
        }
    }

    /// Variable names visible in `scope`: its own and every ancestor's.
    pub(crate) fn names_in_scope(&self, mut scope: VariableScopeId) -> Vec<&str> {
        let mut names = Vec::new();
        while let Some(current) = self.scopes.get(scope) {
            names.extend(
                current
                    .variables
                    .iter()
                    .map(|variable| variable.name.as_str()),
            );
            scope = match current.parent {
                Some(parent) => parent,
                None => break,
            };
        }
        names
    }
}
