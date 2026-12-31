//! Resolved variable state: selections, options, errors, and classic values.
//!
//! The dashboard owns immutable variable declarations
//! (`crate::dashboard::VariableDeclarations`); this module owns
//! everything resolved from them at runtime. Startup overrides are applied
//! once, into this runtime, and never stored in — or as — duplicate mutable
//! declaration state.

mod picker;
mod service;
pub(crate) use picker::{Picker, PickerAction};

use crate::app::query::{QueryIntervals, template::regex_literal};
use crate::dashboard::{VariableOption, VariableScopeId};
use std::collections::{BTreeMap, HashMap};
use std::time::Duration;

/// Why query variables are being resolved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum VariableUpdate {
    Load,
    TimeRangeChange,
    Tick,
}

/// The time/query context one variable refresh runs with.
#[derive(Debug, Clone, Copy)]
pub(crate) struct VariableRefreshContext {
    pub(crate) update: VariableUpdate,
    pub(crate) range: Duration,
    pub(crate) intervals: QueryIntervals,
    pub(crate) end_ts: i64,
}

/// Variables queried in a pass and failures that retained their old values.
#[derive(Debug, Default)]
pub(crate) struct VariableReport {
    pub(crate) queried: Vec<String>,
    pub(crate) errors: Vec<(String, String)>,
}

/// One scoped variable's resolved state.
#[derive(Debug, Clone)]
struct ScopedVariable {
    picker: Option<crate::dashboard::PickerOptions>,
    name: String,
    all: bool,
    all_value: Option<String>,
    repeatable: bool,
    values: Vec<String>,
    texts: Vec<String>,
    options: Vec<VariableOption>,
    resolved: bool,
    last_error: Option<String>,
}

/// The options a repeat expands over one selection.
fn repeat_options(
    all: bool,
    values: &[String],
    texts: &[String],
    options: &[VariableOption],
) -> Vec<VariableOption> {
    if all {
        return options
            .iter()
            .filter(|o| o.value != "$__all")
            .cloned()
            .collect();
    }
    values
        .iter()
        .enumerate()
        .map(|(i, value)| VariableOption {
            value: value.clone(),
            text: texts.get(i).cloned().unwrap_or_else(|| value.clone()),
        })
        .collect()
}

fn clear_modifiers(values: &mut HashMap<String, String>, name: &str) {
    for modifier in ["csv", "pipe", "regex"] {
        values.remove(&format!("{name}:{modifier}"));
    }
}

impl ScopedVariable {
    /// The value substituted into queries for this variable.
    fn query_value(&self) -> String {
        if self.all
            && let Some(value) = &self.all_value
            && !value.is_empty()
        {
            return value.clone();
        }
        let values = self.query_parts();
        match values.as_slice() {
            [] if self.all => ".*".to_string(),
            [] => String::new(),
            [one] if !self.all && !self.picker.is_some_and(|p| p.multi || p.include_all) => {
                one.to_string()
            }
            [one] => regex_literal(one),
            _ => format!(
                "({})",
                values
                    .iter()
                    .map(|v| regex_literal(v))
                    .collect::<Vec<_>>()
                    .join("|")
            ),
        }
    }

    fn query_parts(&self) -> Vec<&str> {
        if self.all {
            self.options
                .iter()
                .map(|o| o.value.as_str())
                .filter(|v| *v != "$__all")
                .collect()
        } else {
            self.values.iter().map(String::as_str).collect()
        }
    }

    /// Keep the original values for modifiers. Splitting a regex would lose
    /// embedded pipes, punctuation and custom All expressions.
    fn bind(&self, values: &mut HashMap<String, String>, pinned: Option<&String>) {
        let name = &self.name;
        if let Some(value) = pinned {
            values.insert(name.clone(), value.clone());
            return;
        }
        let value = self.query_value();
        if self.all
            || self.values.len() > 1
            || self.picker.is_some_and(|p| p.multi || p.include_all)
        {
            let parts = self.query_parts();
            let custom = self.all
                && (parts.is_empty() || self.all_value.as_ref().is_some_and(|v| !v.is_empty()));
            for (modifier, separator) in [("pipe", "|"), ("csv", ",")] {
                values.insert(
                    format!("{name}:{modifier}"),
                    if custom {
                        value.clone()
                    } else {
                        parts.join(separator)
                    },
                );
            }
            values.insert(format!("{name}:regex"), value.clone());
        }
        values.insert(name.clone(), value);
    }

    /// Replaces resolved options, keeping any selection that still exists.
    fn update_options(&mut self, options: Vec<VariableOption>) {
        self.options = options;
        if !self.all {
            let selected: Vec<_> = self
                .values
                .iter()
                .filter_map(|value| self.options.iter().find(|o| &o.value == value).cloned())
                .collect();
            let selected = if selected.is_empty() {
                self.options.first().cloned().into_iter().collect()
            } else {
                selected
            };
            self.values = selected.iter().map(|o| o.value.clone()).collect();
            self.texts = selected.into_iter().map(|o| o.text).collect();
        }
        self.last_error = None;
    }
}

/// A variable resolved from a scope chain, with the scope that declared it.
#[derive(Debug)]
pub(crate) struct ResolvedVariable<'a> {
    pub(crate) scope: VariableScopeId,
    pub(crate) values: &'a [String],
    pub(crate) texts: &'a [String],
    pub(crate) options: &'a [VariableOption],
    pub(crate) all: bool,
    pub(crate) repeatable: bool,
}

impl ResolvedVariable<'_> {
    /// The options a repeat expands over this variable's selection.
    pub(crate) fn repeat_values(&self) -> Vec<VariableOption> {
        repeat_options(self.all, self.values, self.texts, self.options)
    }
}

#[derive(Debug, Clone, Default)]
struct RuntimeScope {
    parent: Option<VariableScopeId>,
    variables: Vec<ScopedVariable>,
}

/// Resolved variable state for one dashboard: scoped selections and options,
/// classic values, failures, and whether the initial load has run.
#[derive(Debug, Clone)]
pub(crate) struct VariableRuntime {
    /// Mirrors `VariableDeclarations::scopes`; one resolved entry per
    /// declaration, in the same order.
    scopes: Vec<RuntimeScope>,
    /// Panel index to its declaring scope, copied from the declarations.
    panel_scopes: Vec<VariableScopeId>,
    /// Values of classic (non-scoped) variables, seeded at startup and
    /// extended by query resolution.
    classic: HashMap<String, String>,
    /// Startup overrides for root variables, frozen at construction.
    pinned: HashMap<String, String>,
    /// Classic failures that retained their old values, stored warning-ready.
    errors: BTreeMap<String, String>,
    loaded: bool,
    changed: std::collections::HashSet<String>,
}

impl Default for VariableRuntime {
    fn default() -> Self {
        Self {
            scopes: vec![RuntimeScope::default()],
            panel_scopes: Vec::new(),
            classic: HashMap::new(),
            pinned: HashMap::new(),
            errors: BTreeMap::new(),
            loaded: false,
            changed: Default::default(),
        }
    }
}

/// The first line of `error` as a warning the footer can render directly.
fn warning_line(name: &str, error: &str) -> String {
    let first = error.lines().next().unwrap_or(error);
    format!("Variable {name} failed: {first}")
}

impl VariableRuntime {
    /// Builds the runtime for `declarations`: each declared variable starts
    /// from its saved selection, `initial_values` seed the classic values, and
    /// `overrides` are frozen here and applied when root values resolve.
    pub(crate) fn from_declarations(
        declarations: &crate::dashboard::VariableDeclarations,
        initial_values: HashMap<String, String>,
        overrides: HashMap<String, String>,
    ) -> Self {
        Self {
            scopes: declarations
                .scopes
                .iter()
                .map(|scope| RuntimeScope {
                    parent: scope.parent,
                    variables: scope
                        .variables
                        .iter()
                        .map(|declaration| ScopedVariable {
                            picker: declaration.picker,
                            name: declaration.name.clone(),
                            all: declaration.all,
                            all_value: declaration.all_value.clone(),
                            repeatable: declaration.repeatable,
                            values: declaration.saved.values.clone(),
                            texts: declaration.saved.texts.clone(),
                            options: declaration.saved.options.clone(),
                            resolved: false,
                            last_error: None,
                        })
                        .collect(),
                })
                .collect(),
            panel_scopes: declarations.panel_scopes.clone(),
            classic: initial_values,
            pinned: overrides,
            errors: BTreeMap::new(),
            loaded: false,
            changed: Default::default(),
        }
    }

    /// Whether any scoped variable is declared here.
    pub(crate) fn has_variables(&self) -> bool {
        self.scopes.iter().any(|scope| !scope.variables.is_empty())
    }

    /// Whether the initial variable load has run.
    pub(crate) fn is_loaded(&self) -> bool {
        self.loaded
    }

    /// Marks the initial variable load as run.
    pub(crate) fn mark_loaded(&mut self) {
        self.loaded = true;
    }

    /// Values a panel's queries run with: its scope chain over classic values,
    /// with `locals` (dynamic instance bindings) shadowing scope values.
    pub(crate) fn values_for_panel(
        &self,
        panel: usize,
        locals: &HashMap<String, String>,
    ) -> HashMap<String, String> {
        let scope = self.panel_scopes.get(panel).copied().unwrap_or(0);
        self.values_for_scope(scope, locals)
    }

    /// Values visible in one scope, with `locals` shadowing them.
    pub(crate) fn values_for_scope(
        &self,
        scope: VariableScopeId,
        locals: &HashMap<String, String>,
    ) -> HashMap<String, String> {
        let mut values = self.scope_values(scope);
        for (name, value) in locals {
            clear_modifiers(&mut values, name);
            values.insert(name.clone(), value.clone());
        }
        values
    }

    /// Values visible in one scope: the parent chain's over classic values.
    pub(crate) fn scope_values(&self, scope: VariableScopeId) -> HashMap<String, String> {
        let mut values = match self.scopes.get(scope).and_then(|scope| scope.parent) {
            Some(parent) => self.scope_values(parent),
            None => self.classic.clone(),
        };
        if let Some(current) = self.scopes.get(scope) {
            for variable in &current.variables {
                if scope != 0 {
                    clear_modifiers(&mut values, &variable.name);
                }
                let pinned = if scope == 0 {
                    self.pinned.get(&variable.name)
                } else {
                    None
                };
                variable.bind(&mut values, pinned);
            }
        }
        values
    }

    /// The variable a scope chain lookup finds for `name`.
    pub(crate) fn lookup(
        &self,
        mut scope: VariableScopeId,
        name: &str,
    ) -> Option<ResolvedVariable<'_>> {
        loop {
            let current = self.scopes.get(scope)?;
            if let Some(variable) = current.variables.iter().rev().find(|v| v.name == name) {
                return Some(ResolvedVariable {
                    scope,
                    values: &variable.values,
                    texts: &variable.texts,
                    options: &variable.options,
                    all: variable.all,
                    repeatable: variable.repeatable,
                });
            }
            scope = current.parent?;
        }
    }

    /// The startup override applied to a root variable, if any.
    pub(crate) fn pinned_value(&self, name: &str) -> Option<&str> {
        self.pinned.get(name).map(String::as_str)
    }

    /// The options a repeat expands over for `name` in `scope`.
    pub(crate) fn repeat_values(
        &self,
        scope: VariableScopeId,
        name: &str,
    ) -> Option<Vec<VariableOption>> {
        let variable = self.lookup(scope, name)?;
        if !variable.repeatable {
            return None;
        }
        // Startup overrides select the root variable, without rewriting
        // section bindings.
        if variable.scope == 0
            && let Some(value) = self.pinned.get(name)
        {
            return Some(vec![VariableOption {
                value: value.clone(),
                text: value.clone(),
            }]);
        }
        Some(variable.repeat_values())
    }

    /// The value of a classic (non-scoped) variable.
    pub(crate) fn classic_value(&self, name: &str) -> Option<&str> {
        self.classic.get(name).map(String::as_str)
    }

    /// All classic (non-scoped) variable values.
    pub(crate) fn classic_values(&self) -> &HashMap<String, String> {
        &self.classic
    }

    /// Records a refresh report: queried names clear their old failures and
    /// new failures are stored warning-ready.
    pub(crate) fn apply_report(&mut self, report: VariableReport) {
        for name in report.queried {
            self.errors.remove(&name);
        }
        for (name, error) in report.errors {
            let line = warning_line(&name, &error);
            self.errors.insert(name, line);
        }
    }

    /// The first variable failure, stored warning-ready.
    pub(crate) fn warning(&self) -> Option<&str> {
        let classic = self.errors.values().map(String::as_str);
        let scoped = self.scopes.iter().flat_map(|scope| {
            scope
                .variables
                .iter()
                .filter_map(|v| v.last_error.as_deref())
        });
        classic.chain(scoped).next()
    }
}

#[cfg(test)]
impl VariableRuntime {
    /// The stored failure for a classic variable, if any.
    pub(crate) fn classic_error(&self, name: &str) -> Option<&str> {
        self.errors.get(name).map(String::as_str)
    }

    /// Replaces a scoped variable's selection, as a user pick would.
    pub(crate) fn select(
        &mut self,
        scope: VariableScopeId,
        name: &str,
        values: Vec<String>,
        texts: Vec<String>,
    ) {
        if let Some(variable) = self.scoped_variable_mut(scope, name) {
            variable.values = values;
            variable.texts = texts;
        }
    }

    /// Drops a scoped variable's resolved options.
    pub(crate) fn clear_options(&mut self, scope: VariableScopeId, name: &str) {
        if let Some(variable) = self.scoped_variable_mut(scope, name) {
            variable.options.clear();
        }
    }

    /// Drops every scoped variable resolved in `scope`.
    pub(crate) fn clear_scope_variables(&mut self, scope: VariableScopeId) {
        if let Some(current) = self.scopes.get_mut(scope) {
            current.variables.clear();
        }
    }

    /// Sets a classic (non-scoped) variable's value.
    pub(crate) fn set_classic_value(&mut self, name: &str, value: &str) {
        self.classic.insert(name.to_string(), value.to_string());
    }

    fn scoped_variable_mut(
        &mut self,
        mut scope: VariableScopeId,
        name: &str,
    ) -> Option<&mut ScopedVariable> {
        let (scope, index) = loop {
            let current = self.scopes.get(scope)?;
            if let Some(index) = current.variables.iter().rposition(|v| v.name == name) {
                break (scope, index);
            }
            scope = current.parent?;
        };
        Some(&mut self.scopes.get_mut(scope)?.variables[index])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dashboard::{
        QueryVariable, SavedSelection, VariableDeclaration, VariableDeclarations,
        VariableRefreshPolicy, VariableScope,
    };
    use std::collections::HashMap;

    /// Declarations for the ownership contract: a repeatable root query
    /// variable, a root custom variable with a saved selection, and a child
    /// scope that reuses the root name so root pins cannot reach it.
    mod variable_ownership {
        use super::*;

        fn job_query(refresh: VariableRefreshPolicy) -> QueryVariable {
            QueryVariable {
                name: "job".to_string(),
                query: "label_values(job)".to_string(),
                regex: None,
                sort: Default::default(),
                query_path: "spec.variables[job].query".to_string(),
                refresh,
            }
        }

        fn declarations() -> VariableDeclarations {
            let job = VariableDeclaration {
                picker: None,
                name: "job".to_string(),
                all: false,
                all_value: None,
                repeatable: true,
                query: Some(job_query(VariableRefreshPolicy::OnTimeRangeChange)),
                saved: SavedSelection {
                    values: vec!["api".to_string()],
                    texts: vec!["api".to_string()],
                    options: vec![],
                },
            };
            let region = VariableDeclaration {
                picker: None,
                name: "region".to_string(),
                all: false,
                all_value: None,
                repeatable: false,
                query: None,
                saved: SavedSelection {
                    values: vec!["west".to_string()],
                    texts: vec!["West".to_string()],
                    options: vec![],
                },
            };
            let local_job = VariableDeclaration {
                picker: None,
                name: "job".to_string(),
                all: false,
                all_value: None,
                repeatable: false,
                query: None,
                saved: SavedSelection {
                    values: vec!["section-job".to_string()],
                    texts: vec!["Section job".to_string()],
                    options: vec![],
                },
            };
            VariableDeclarations {
                scopes: vec![
                    VariableScope {
                        parent: None,
                        variables: vec![job, region],
                    },
                    VariableScope {
                        parent: Some(0),
                        variables: vec![local_job],
                    },
                ],
                panel_scopes: vec![0, 1],
                classic: vec![],
            }
        }

        #[tokio::test]
        async fn variable_ownership_declarations_stay_immutable_while_the_runtime_resolves() {
            use crate::app::query::QueryIntervals;
            use crate::app::variables::{VariableRefreshContext, VariableReport, VariableUpdate};
            use std::time::Duration;

            let declarations = declarations();
            let before = declarations.clone();
            let mut runtime = VariableRuntime::from_declarations(
                &declarations,
                HashMap::from([("legacy".to_string(), "kept".to_string())]),
                HashMap::new(),
            );
            assert!(runtime.has_variables());
            assert_eq!(
                runtime.values_for_panel(1, &HashMap::new())["legacy"],
                "kept",
                "classic startup values resolve through the runtime"
            );

            runtime.select(0, "job", vec!["web".to_string()], vec!["Web".to_string()]);
            runtime.apply_report(VariableReport {
                queried: vec!["job".to_string()],
                errors: vec![("job".to_string(), "label lookup failed".to_string())],
            });
            assert_eq!(
                runtime.values_for_panel(0, &HashMap::new())["job"],
                "web",
                "runtime selections replace the saved defaults"
            );
            assert!(runtime.warning().is_some());

            // A refresh that cannot reach Prometheus still resolves through
            // the runtime only.
            let report = runtime
                .refresh(
                    &crate::prom::PromClient::new("http://127.0.0.1:1".to_string()),
                    &declarations,
                    &std::collections::HashSet::from([0]),
                    VariableRefreshContext {
                        update: VariableUpdate::Load,
                        range: Duration::from_secs(300),
                        intervals: QueryIntervals::new(
                            Duration::from_secs(300),
                            Duration::from_secs(15),
                            Duration::from_secs(15),
                            None,
                        ),
                        end_ts: 1000,
                    },
                )
                .await;
            assert!(report.queried.is_empty());
            assert_eq!(
                declarations, before,
                "constructing, mutating, and refreshing the runtime must never rewrite declarations"
            );
        }

        #[test]
        fn variable_ownership_resolved_options_and_errors_live_in_the_runtime() {
            use crate::app::variables::VariableReport;

            let declarations = declarations();
            let before = declarations.clone();
            let mut runtime =
                VariableRuntime::from_declarations(&declarations, HashMap::new(), HashMap::new());
            assert_eq!(
                runtime.warning(),
                None,
                "a fresh runtime resolves saved defaults without failures"
            );

            // Saved defaults seed the runtime's resolved state, not a second
            // copy of the declarations.
            let saved = runtime.lookup(0, "job").expect("root job resolves");
            assert_eq!(saved.values, ["api"]);
            assert_eq!(saved.texts, ["api"]);

            runtime.select(0, "job", vec!["web".to_string()], vec!["Web".to_string()]);
            runtime.apply_report(VariableReport {
                queried: vec![],
                errors: vec![("job".to_string(), "label lookup failed".to_string())],
            });

            let resolved = runtime.lookup(0, "job").expect("root job resolves");
            assert_eq!(resolved.values, ["web"]);
            assert_eq!(resolved.texts, ["Web"]);
            assert_eq!(
                runtime.warning(),
                Some("Variable job failed: label lookup failed"),
                "errors are stored warning-ready in the runtime"
            );
            assert_eq!(
                declarations, before,
                "selections and errors belong to the runtime alone"
            );
        }

        #[test]
        fn variable_ownership_root_overrides_pin_the_root_without_touching_declarations() {
            use crate::dashboard::VariableOption;

            let declarations = declarations();
            let before = declarations.clone();
            let runtime = VariableRuntime::from_declarations(
                &declarations,
                HashMap::new(),
                HashMap::from([("job".to_string(), "pinned".to_string())]),
            );

            // The override selects the root variable without rewriting it.
            assert_eq!(
                runtime.values_for_panel(0, &HashMap::new())["job"],
                "pinned"
            );
            assert_eq!(
                runtime.repeat_values(0, "job"),
                Some(vec![VariableOption {
                    value: "pinned".to_string(),
                    text: "pinned".to_string(),
                }]),
                "a pinned root variable repeats as exactly one instance"
            );

            // The child scope reuses the name; the root pin must not reach it.
            assert_eq!(
                runtime.values_for_panel(1, &HashMap::new())["job"],
                "section-job",
                "section-local variables keep their own saved resolution"
            );
            assert_eq!(
                runtime.values_for_panel(1, &HashMap::new())["region"],
                "west",
                "the parent chain still resolves through the runtime"
            );
            assert_eq!(
                declarations, before,
                "startup overrides are applied into the runtime, never the declarations"
            );
        }

        #[test]
        fn saved_all_selection_expands_over_concrete_options_and_all_value() {
            let node = VariableDeclaration {
                picker: None,
                name: "node".into(),
                all: true,
                all_value: Some(".*custom".into()),
                repeatable: true,
                query: None,
                saved: SavedSelection {
                    values: vec!["$__all".into()],
                    texts: vec!["All".into()],
                    options: vec![
                        VariableOption {
                            value: "node-1".into(),
                            text: "One".into(),
                        },
                        VariableOption {
                            value: "node-2".into(),
                            text: "Two".into(),
                        },
                        VariableOption {
                            value: "node-3".into(),
                            text: "East, West".into(),
                        },
                    ],
                },
            };
            let declarations = VariableDeclarations {
                scopes: vec![VariableScope {
                    parent: None,
                    variables: vec![node],
                }],
                panel_scopes: vec![0],
                classic: vec![],
            };
            let runtime =
                VariableRuntime::from_declarations(&declarations, HashMap::new(), HashMap::new());

            assert_eq!(
                runtime
                    .repeat_values(0, "node")
                    .unwrap()
                    .iter()
                    .map(|o| (o.value.as_str(), o.text.as_str()))
                    .collect::<Vec<_>>(),
                vec![
                    ("node-1", "One"),
                    ("node-2", "Two"),
                    ("node-3", "East, West")
                ]
            );
            assert_eq!(
                runtime.values_for_panel(0, &HashMap::new())["node"],
                ".*custom"
            );
        }
    }
}
