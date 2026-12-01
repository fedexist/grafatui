//! Materialize AutoGrid templates without tying instance identity to display order.
//!
//! This module owns dynamic reconciliation. It consumes explicit dashboard,
//! panel, variable, and time inputs and reports its effects as a [`DynamicDelta`]
//! for the composition root to apply. It never reaches into input routing, the
//! UI, or search updates.
use super::query::{QueryIntervals, expand_expr};
use super::variables::VariableRuntime;
use crate::{
    app::{PanelRuntime, query::StepPolicy},
    dashboard::{
        AutoGridBehavior, AutoGridItem, DashboardLayout, DashboardLayoutItem, DashboardModel,
        DashboardRow, DashboardSpec, DashboardTab, DashboardTabs, PanelId, VariableDeclarations,
        VariableOption, VariableScopeId,
    },
};
use std::{
    collections::{HashMap, HashSet},
    time::Duration,
};

#[cfg(test)]
use crate::app::AppState;

/// Effects of one dynamic reconciliation pass.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct DynamicDelta {
    /// Currently always `true`: reconciliation rewrites the visible document,
    /// so derived projections must be rebuilt. It is not a change signal yet.
    pub(crate) document_changed: bool,
    /// Panels that became visible in this pass, by stable identity.
    pub(crate) newly_active_panels: Vec<PanelId>,
    /// The set of visible panel identities changed, so selection may be stale.
    /// Orchestration currently restores selection from the document directly;
    /// this flag is reported for callers that need the finer-grained signal.
    pub(crate) selection_changed: bool,
}

/// Derived document for the dynamic dashboard: the expanded layout and the
/// visibility of each materialized panel for the current variable state.
#[derive(Debug, Clone)]
pub(crate) struct DynamicProjection {
    expanded_layout: DashboardModel,
    visible: HashMap<PanelId, bool>,
}

impl DynamicProjection {
    /// Identities of every materialized panel, including condition-hidden ones.
    pub(crate) fn expanded_panel_ids(&self) -> Vec<PanelId> {
        self.expanded_layout.visible_panel_ids()
    }

    /// Identities currently visible after condition evaluation.
    pub(crate) fn visible_panel_ids(&self) -> Vec<PanelId> {
        self.visible
            .iter()
            .filter(|(_, visible)| **visible)
            .map(|(id, _)| id.clone())
            .collect()
    }

    /// Applies condition visibility to a mutable dashboard document.
    fn apply_visibility(&self, model: &mut DashboardModel) {
        model.apply_dynamic_projection(self.expanded_layout.layout(), Some(&self.visible));
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct InstanceKey {
    template: usize,
    value: Option<String>,
    occurrence: usize,
}
#[derive(Debug, Clone)]
struct Instance {
    id: PanelId,
    key: InstanceKey,
    scope: usize,
    binding: Option<(String, VariableOption)>,
    query_data: Option<bool>,
}
#[derive(Debug, Clone)]
pub(crate) struct DynamicDashboard {
    templates: Vec<PanelRuntime>,
    layout: DashboardModel,
    projection: DynamicProjection,
    behaviors: HashMap<usize, AutoGridBehavior>,
    instances: Vec<Instance>,
    step_policy: StepPolicy,
    scrape_interval: Duration,
}
impl DynamicDashboard {
    /// Builds a dynamic dashboard when the document declares dynamic behavior.
    pub(crate) fn configure(
        model: &DashboardModel,
        panels: &[PanelRuntime],
        step_policy: StepPolicy,
        scrape_interval: Duration,
    ) -> Option<Self> {
        let behaviors = auto_grid_behaviors(&model.layout().items);
        if behaviors.is_empty() {
            return None;
        }
        let layout = DashboardModel::from_spec(DashboardSpec {
            layout: DashboardLayout::new(model.layout().items.to_vec()),
            ..Default::default()
        });
        Some(Self {
            templates: panels.to_vec(),
            layout: layout.clone(),
            projection: DynamicProjection {
                expanded_layout: layout,
                visible: HashMap::new(),
            },
            behaviors,
            instances: Vec::new(),
            step_policy,
            scrape_interval,
        })
    }

    pub(crate) fn mark_query_result(&mut self, index: usize, has_data: bool) {
        if let Some(instance) = self.instances.get_mut(index) {
            instance.query_data = Some(has_data);
        }
    }
    fn visible(&self, index: usize, runtime: &VariableRuntime, range: Duration) -> bool {
        let instance = &self.instances[index];
        let Some(conditions) = self
            .behaviors
            .get(&instance.key.template)
            .and_then(|b| b.conditions.as_ref())
        else {
            return true;
        };
        conditions.visible(
            |name| {
                use crate::dashboard::ConditionValue;
                if let Some((bound, value)) = &instance.binding
                    && bound == name
                {
                    return Some(ConditionValue {
                        values: vec![value.value.clone()],
                        all: false,
                    });
                }
                if let Some(variable) = runtime.lookup(instance.scope, name) {
                    if variable.scope == 0
                        && let Some(value) = runtime.pinned_value(name)
                    {
                        return Some(ConditionValue {
                            values: vec![value.to_string()],
                            all: false,
                        });
                    }
                    return Some(ConditionValue {
                        values: variable.values.to_vec(),
                        all: variable.all,
                    });
                }
                runtime.classic_value(name).map(|value| ConditionValue {
                    values: vec![value.to_string()],
                    all: false,
                })
            },
            instance.query_data,
            range,
        )
    }
    fn eligible(&self, index: usize, runtime: &VariableRuntime, range: Duration) -> bool {
        let instance = &self.instances[index];
        self.behaviors
            .get(&instance.key.template)
            .and_then(|b| b.conditions.as_ref())
            .is_some_and(|c| c.has_data_predicate())
            || self.visible(index, runtime, range)
    }
    pub(crate) fn values_for(
        &self,
        index: usize,
        runtime: &VariableRuntime,
    ) -> HashMap<String, String> {
        let Some(instance) = self.instances.get(index) else {
            return runtime.classic_values().clone();
        };
        let mut locals = HashMap::new();
        if let Some((name, value)) = &instance.binding {
            locals.insert(name.clone(), value.value.clone());
        }
        runtime.values_for_scope(instance.scope, &locals)
    }

    /// Reconciles materialized instances against explicit document, panel,
    /// variable, and time inputs. The caller owns the document and panel state;
    /// this feature only reports what changed.
    pub(crate) fn reconcile(
        &mut self,
        model: &mut DashboardModel,
        panels: &mut Vec<PanelRuntime>,
        variables: &VariableRuntime,
        range: Duration,
        end_ts: i64,
    ) -> DynamicDelta {
        // End time is part of the reconciliation input for time-aware conditions;
        // current conditions depend only on range, so no consumer exists yet.
        let _ = end_ts;
        // Container IDs remain static; copy their interactive state before rebuilding children.
        self.layout.sync_container_state_from(model);
        let previous = self
            .projection
            .expanded_panel_ids()
            .into_iter()
            .filter(|id| self.instances.iter().any(|instance| instance.id == *id))
            .collect::<HashSet<_>>();
        let previous_visible = self
            .projection
            .visible_panel_ids()
            .into_iter()
            .collect::<HashSet<_>>();
        let old_instances = std::mem::take(&mut self.instances);
        let old: HashMap<_, _> = old_instances
            .into_iter()
            .zip(std::mem::take(panels))
            .map(|(instance, panel)| (instance.key, (panel, instance.query_data)))
            .collect();
        let mut layout = self.layout.clone();
        let intervals =
            QueryIntervals::for_policy(range, self.step_policy, self.scrape_interval, None, None);
        let (materialized, items) = {
            let mut builder = InstanceBuilder {
                dynamic: self,
                declarations: model.variable_declarations(),
                runtime: variables,
                range,
                intervals,
                old,
                panels: Vec::new(),
            };
            let items = builder.materialize(layout.layout().items.as_slice());
            (builder.panels, items)
        };
        layout.apply_dynamic_projection(&DashboardLayout::new(items), None);
        *panels = materialized;
        let visible = panels
            .iter()
            .enumerate()
            .map(|(index, panel)| (panel.id.clone(), self.visible(index, variables, range)))
            .collect::<HashMap<_, _>>();
        let newly_active_panels = layout
            .visible_panel_ids()
            .into_iter()
            .filter(|id| !previous.contains(id))
            .collect();
        let current_visible = visible
            .iter()
            .filter(|(_, shown)| **shown)
            .map(|(id, _)| id.clone())
            .collect::<HashSet<_>>();
        let selection_changed = previous_visible != current_visible;
        self.projection = DynamicProjection {
            expanded_layout: layout.clone(),
            visible,
        };
        model.apply_dynamic_projection(layout.layout(), None);
        DynamicDelta {
            document_changed: true,
            newly_active_panels,
            selection_changed,
        }
    }

    /// Re-evaluates conditions after variable data changes. The expanded layout
    /// is unchanged, but visibility and therefore the document may be.
    pub(crate) fn refresh_visibility(
        &mut self,
        model: &mut DashboardModel,
        panels: &[PanelRuntime],
        variables: &VariableRuntime,
        range: Duration,
    ) -> DynamicDelta {
        let previous = self
            .projection
            .visible_panel_ids()
            .into_iter()
            .collect::<HashSet<_>>();
        let visible = panels
            .iter()
            .enumerate()
            .map(|(index, panel)| (panel.id.clone(), self.visible(index, variables, range)))
            .collect::<HashMap<_, _>>();
        self.projection.visible = visible;
        self.projection.apply_visibility(model);
        let current = self
            .projection
            .visible_panel_ids()
            .into_iter()
            .collect::<HashSet<_>>();
        DynamicDelta {
            document_changed: true,
            newly_active_panels: Vec::new(),
            selection_changed: previous != current,
        }
    }

    /// Panel indices eligible for queries under the current projection.
    pub(crate) fn eligible_indices(
        &self,
        panels: &[PanelRuntime],
        variables: &VariableRuntime,
        range: Duration,
    ) -> Vec<usize> {
        self.projection
            .expanded_panel_ids()
            .into_iter()
            .filter_map(|id| panels.iter().position(|panel| panel.id == id))
            .filter(|&index| self.eligible(index, variables, range))
            .collect()
    }

    /// Variable scopes backed by currently visible source panels.
    pub(crate) fn active_variable_scopes(
        &self,
        model: &DashboardModel,
    ) -> HashSet<VariableScopeId> {
        // Conditions hide instances, not their section variables. Use source templates
        // and current container state so an inactive tab cannot issue variable queries.
        let mut layout = self.layout.clone();
        layout.sync_container_state_from(model);
        let declarations = model.variable_declarations();
        let mut scopes = HashSet::from([0]);
        for panel in layout
            .visible_panel_ids()
            .iter()
            .map(PanelId::source_index)
            .collect::<Vec<_>>()
        {
            let mut scope = declarations.panel_scopes.get(panel).copied().unwrap_or(0);
            while scopes.insert(scope) {
                match declarations.scopes.get(scope).and_then(|s| s.parent) {
                    Some(parent) => scope = parent,
                    None => break,
                }
            }
        }
        scopes
    }
}

/// Variable scopes for a document without dynamic behavior.
pub(crate) fn active_variable_scopes(
    dynamic: Option<&DynamicDashboard>,
    model: &DashboardModel,
) -> HashSet<VariableScopeId> {
    match dynamic {
        None => model.active_variable_scopes(),
        Some(dynamic) => dynamic.active_variable_scopes(model),
    }
}

fn auto_grid_behaviors(items: &[DashboardLayoutItem]) -> HashMap<usize, AutoGridBehavior> {
    fn collect(items: &[DashboardLayoutItem], behaviors: &mut HashMap<usize, AutoGridBehavior>) {
        for item in items {
            match item {
                DashboardLayoutItem::AutoGrid(group) => {
                    for item in &group.items {
                        if item.behavior.repeat.is_some() || item.behavior.conditions.is_some() {
                            behaviors.insert(item.id.source_index(), item.behavior.clone());
                        }
                    }
                }
                DashboardLayoutItem::Row(row) => collect(&row.children, behaviors),
                DashboardLayoutItem::Tabs(group) => {
                    for tab in &group.tabs {
                        collect(&tab.children, behaviors);
                    }
                }
                DashboardLayoutItem::Panel(_) => {}
            }
        }
    }
    let mut behaviors = HashMap::new();
    collect(items, &mut behaviors);
    behaviors
}

/// Own one reconciliation pass: consume surviving panel runtimes by identity.
struct InstanceBuilder<'a> {
    dynamic: &'a mut DynamicDashboard,
    declarations: &'a VariableDeclarations,
    runtime: &'a VariableRuntime,
    range: Duration,
    intervals: QueryIntervals,
    old: HashMap<InstanceKey, (PanelRuntime, Option<bool>)>,
    panels: Vec<PanelRuntime>,
}
impl InstanceBuilder<'_> {
    fn add(
        &mut self,
        template: usize,
        binding: Option<(String, VariableOption)>,
        occurrence: usize,
    ) -> PanelId {
        let key = InstanceKey {
            template,
            value: binding.as_ref().map(|(_, v)| v.value.clone()),
            occurrence,
        };
        let id = if key.value.is_some() {
            PanelId::repeat(template, key.value.clone(), occurrence)
        } else {
            PanelId::source(template)
        };
        let mut query_data = None;
        let mut panel = if let Some((panel, data)) = self.old.remove(&key) {
            query_data = data;
            panel
        } else {
            self.dynamic.templates[template].clone()
        };
        panel.id = id.clone();
        let scope = self
            .declarations
            .panel_scopes
            .get(template)
            .copied()
            .unwrap_or(0);
        let mut texts = self.runtime.scope_values(scope);
        for (name, text) in &mut texts {
            if let Some(variable) = self.runtime.lookup(scope, name) {
                if variable.scope == 0 && self.runtime.pinned_value(name).is_some() {
                    continue;
                }
                *text = if variable.all {
                    "All".into()
                } else {
                    variable.texts.join(", ")
                };
            }
        }
        if let Some((name, value)) = &binding {
            texts.insert(name.clone(), value.text.clone());
        }
        let title = expand_expr(
            &self.dynamic.templates[template].spec.title,
            self.range,
            self.intervals,
            &texts,
        );
        panel.spec_mut().title = title;
        self.dynamic.instances.push(Instance {
            id: id.clone(),
            query_data,
            key,
            scope,
            binding,
        });
        self.panels.push(panel);
        id
    }
    fn bindings(&self, template: usize) -> Vec<Option<(String, VariableOption)>> {
        let Some(name) = self
            .dynamic
            .behaviors
            .get(&template)
            .and_then(|b| b.repeat.as_ref())
        else {
            return vec![None];
        };
        let scope = self
            .declarations
            .panel_scopes
            .get(template)
            .copied()
            .unwrap_or(0);
        if self
            .runtime
            .lookup(scope, name)
            .is_some_and(|v| !v.repeatable)
        {
            return vec![None];
        }
        let mut values = self.runtime.repeat_values(scope, name).unwrap_or_else(|| {
            vec![VariableOption {
                value: String::new(),
                text: String::new(),
            }]
        });
        if values.is_empty() {
            values.push(VariableOption {
                value: String::new(),
                text: if self.runtime.lookup(scope, name).is_some_and(|v| v.all) {
                    "All".into()
                } else {
                    "None".into()
                },
            });
        }
        values
            .into_iter()
            .map(|v| Some((name.clone(), v)))
            .collect()
    }
    fn materialize(&mut self, items: &[DashboardLayoutItem]) -> Vec<DashboardLayoutItem> {
        items
            .iter()
            .map(|item| match item {
                DashboardLayoutItem::Panel(id) => {
                    DashboardLayoutItem::Panel(self.add(id.source_index(), None, 0))
                }
                DashboardLayoutItem::AutoGrid(group) => {
                    let mut materialized = group.clone();
                    materialized.items.clear();
                    for template in &group.items {
                        let template_index = template.id.source_index();
                        let mut occurrences = HashMap::new();
                        for binding in self.bindings(template_index) {
                            let value = binding.as_ref().map(|(_, v)| v.value.clone());
                            let occurrence = occurrences.entry(value).or_insert(0);
                            let id = self.add(template_index, binding, *occurrence);
                            *occurrence += 1;
                            materialized.items.push(AutoGridItem {
                                id,
                                fit_content: template.fit_content,
                                behavior: template.behavior.clone(),
                            });
                        }
                    }
                    DashboardLayoutItem::AutoGrid(materialized)
                }
                DashboardLayoutItem::Row(row) => DashboardLayoutItem::Row(DashboardRow {
                    id: row.id,
                    title: row.title.clone(),
                    collapsed: row.collapsed,
                    hidden_header: row.hidden_header,
                    children: self.materialize(&row.children),
                }),
                DashboardLayoutItem::Tabs(group) => DashboardLayoutItem::Tabs(DashboardTabs {
                    id: group.id,
                    tabs: group
                        .tabs
                        .iter()
                        .map(|tab| DashboardTab {
                            title: tab.title.clone(),
                            children: self.materialize(&tab.children),
                        })
                        .collect(),
                    active: group.active,
                }),
            })
            .collect()
    }
}

/// Test-only accessors for the cross-layer suites in `runtime::tests`. They
/// keep `DynamicDashboard` internals private in production code while letting
/// controller-owned tests build the same fixtures the in-module tests use.
#[cfg(test)]
impl DynamicDashboard {
    pub(crate) fn test_behaviors_mut(&mut self) -> &mut HashMap<usize, AutoGridBehavior> {
        &mut self.behaviors
    }

    pub(crate) fn test_behaviors_insert(&mut self, index: usize, behavior: AutoGridBehavior) {
        self.behaviors.insert(index, behavior);
    }

    pub(crate) fn test_instances_debug(&self) -> String {
        format!("{:?}", self.instances)
    }

    pub(crate) fn test_layout_mut(&mut self) -> &mut DashboardModel {
        &mut self.layout
    }

    /// Reinstalls a fixture layout, resets materialized instances and returns
    /// the template panels so the caller can rebuild the app's panel list.
    pub(crate) fn test_reinstall_layout(&mut self, layout: DashboardModel) -> Vec<PanelRuntime> {
        self.layout = layout.clone();
        self.projection.expanded_layout = layout;
        self.instances.clear();
        self.templates.clone()
    }
}

#[cfg(test)]
mod tests;
