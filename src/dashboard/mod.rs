//! Normalized dashboard definitions and mutable document visibility.
//!
//! `DashboardSpec` is the normalized meaning imported from a Grafana document:
//! panels, source layout, variable declarations, and dashboard metadata.
//! `DashboardModel` owns the mutable traversal state over that document, so
//! rows, tabs, and AutoGrid groups decide which panel identities are visible
//! without exposing layout internals to callers.

mod autogrid;
mod conditions;
mod layout;
pub(crate) mod panel;
mod units;
mod variables;

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

#[cfg(test)]
pub(crate) use autogrid::test_items;
pub(crate) use autogrid::{AutoGridBehavior, AutoGridItem, AutoGridOptions, DashboardAutoGrid};
pub(crate) use conditions::{Condition, ConditionValue, Conditions, Operator};
pub(crate) use layout::{
    DashboardItemId, DashboardLayout, DashboardLayoutItem, DashboardRow, DashboardTab,
    DashboardTabs, RowId, TabGroupId, VisibleDashboardItem,
};
pub(crate) use units::{LOGICAL_CELL_HEIGHT_PX, LOGICAL_CELL_WIDTH_PX};
pub(crate) use variables::{
    PickerOptions, QueryVariable, SavedSelection, VariableDeclaration, VariableDeclarations,
    VariableOption, VariableRefreshPolicy, VariableScope, VariableScopeId,
};

/// Stable identity of one materialized panel inside a dashboard.
///
/// Base panels are identified by their source panel index. Repeated AutoGrid
/// instances compose that source identity with the repeat value and the
/// per-value occurrence, so duplicate repeated values keep distinct identities
/// while reordering or refreshing.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) enum PanelId {
    /// A panel that appears once, at its source index.
    Source(usize),
    /// A repeated instance of the panel at `source`.
    Repeat {
        source: usize,
        value: Option<String>,
        occurrence: usize,
    },
}

impl PanelId {
    pub(crate) const fn source(index: usize) -> Self {
        Self::Source(index)
    }

    pub(crate) fn repeat(source: usize, value: Option<String>, occurrence: usize) -> Self {
        Self::Repeat {
            source,
            value,
            occurrence,
        }
    }

    /// Source panel index that owns this identity's definition.
    pub(crate) const fn source_index(&self) -> usize {
        match self {
            Self::Source(index) => *index,
            Self::Repeat { source, .. } => *source,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct DisplayNameTemplate {
    parts: Vec<Part>,
}

#[derive(Debug, Clone, PartialEq)]
enum Part {
    Literal(String),
    DefaultName,
    FieldName,
    Labels,
    LabelValues,
    Label(String),
}

impl DisplayNameTemplate {
    pub(crate) fn parse(input: &str) -> Result<Self, String> {
        const OPEN: &str = concat!("$", "{");
        let mut parts = Vec::new();
        let mut remaining = input;

        while let Some(start) = remaining.find(OPEN) {
            if start > 0 {
                parts.push(Part::Literal(remaining[..start].to_string()));
            }
            let expression = &remaining[start + OPEN.len()..];
            let end = expression
                .find('}')
                .ok_or_else(|| "unclosed display-name expression".to_string())?;
            let token = &expression[..end];
            let part = match token {
                "__field.displayName" => Part::DefaultName,
                "__field.name" => Part::FieldName,
                "__field.labels" => Part::Labels,
                "__field.labels.__values" => Part::LabelValues,
                _ => {
                    let key = token
                        .strip_prefix("__field.labels.")
                        .filter(|key| valid_label_key(key))
                        .ok_or_else(|| format!("unsupported display-name expression: {token}"))?;
                    Part::Label(key.to_string())
                }
            };
            parts.push(part);
            remaining = &expression[end + 1..];
        }
        if !remaining.is_empty() {
            parts.push(Part::Literal(remaining.to_string()));
        }
        Ok(Self { parts })
    }

    pub(crate) fn render(
        &self,
        default_name: &str,
        field_name: &str,
        labels: &HashMap<String, String>,
    ) -> String {
        let mut sorted_labels: Vec<_> = labels.iter().collect();
        sorted_labels.sort_by_key(|(key, _)| *key);
        let mut output = String::new();
        for part in &self.parts {
            match part {
                Part::Literal(value) => output.push_str(value),
                Part::DefaultName => output.push_str(default_name),
                Part::FieldName => output.push_str(field_name),
                Part::Labels => {
                    for (index, (key, value)) in sorted_labels.iter().enumerate() {
                        if index > 0 {
                            output.push_str(", ");
                        }
                        output.push_str(key);
                        output.push_str("=\"");
                        output.push_str(value);
                        output.push('"');
                    }
                }
                Part::LabelValues => {
                    for (index, (_, value)) in sorted_labels.iter().enumerate() {
                        if index > 0 {
                            output.push_str(", ");
                        }
                        output.push_str(value);
                    }
                }
                Part::Label(key) => output.push_str(labels.get(key).map_or("", String::as_str)),
            }
        }
        if output.is_empty() {
            default_name.to_string()
        } else {
            output
        }
    }
}

fn valid_label_key(key: &str) -> bool {
    let mut chars = key.chars();
    matches!(chars.next(), Some(first) if first.is_ascii_alphabetic() || first == '_')
        && chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
}

/// Resolves the presentation label for a tab at `index`.
///
/// Control characters become spaces so labels can be rendered directly, and an
/// empty title falls back to its one-based position.
pub(crate) fn tab_title(title: &str, index: usize) -> String {
    let sanitized = title
        .chars()
        .map(|character| {
            if character.is_control() {
                ' '
            } else {
                character
            }
        })
        .collect::<String>();
    if sanitized.trim().is_empty() {
        format!("Tab {}", index + 1)
    } else {
        sanitized
    }
}

/// Query and presentation definition of one dashboard panel.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PanelSpec {
    pub(crate) title: String,
    pub(crate) exprs: Vec<String>,
    /// Source location of each expression. Parallel to exprs.
    pub(crate) expr_paths: Vec<String>,
    pub(crate) legends: Vec<Option<String>>,
    /// Query mode for each expression. Parallel to exprs.
    pub(crate) query_modes: Vec<panel::QueryMode>,
    pub(crate) panel_type: panel::PanelType,
    pub(crate) thresholds: Option<panel::Thresholds>,
    pub(crate) min: Option<f64>,
    pub(crate) max: Option<f64>,
    /// Whether this panel renders automatic grid lines.
    pub(crate) autogrid: Option<bool>,
    pub(crate) display: panel::DisplayFormat,
    pub(crate) display_name_template: Option<DisplayNameTemplate>,
    pub(crate) options: panel::PanelOptions,
    pub(crate) resolution: panel::QueryResolution,
    /// Source grid position, if the document provided one.
    pub(crate) grid: Option<panel::GridUnit>,
}

impl Default for PanelSpec {
    fn default() -> Self {
        Self {
            title: String::new(),
            exprs: Vec::new(),
            expr_paths: Vec::new(),
            legends: Vec::new(),
            query_modes: Vec::new(),
            panel_type: panel::PanelType::Graph,
            thresholds: None,
            min: None,
            max: None,
            autogrid: None,
            display: panel::DisplayFormat::default(),
            display_name_template: None,
            options: panel::PanelOptions::default(),
            resolution: panel::QueryResolution::default(),
            grid: None,
        }
    }
}

/// Normalized dashboard document imported from a Grafana source.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct DashboardSpec {
    pub(crate) title: String,
    pub(crate) panels: Vec<Arc<PanelSpec>>,
    pub(crate) layout: DashboardLayout,
    pub(crate) variables: VariableDeclarations,
    /// Variable values saved in the source document, before runtime overrides.
    pub(crate) initial_values: HashMap<String, String>,
    pub(crate) skipped_panels: usize,
    pub(crate) refresh_rate_ms: Option<u64>,
}

/// Read-only snapshot of the document structure a renderer or exporter needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DashboardModelView {
    pub(crate) title: String,
    pub(crate) items: Vec<VisibleDashboardItem>,
    pub(crate) panels: Vec<PanelId>,
    pub(crate) skipped_panels: usize,
    pub(crate) refresh_rate_ms: Option<u64>,
}

/// Mutable visibility state over a normalized dashboard document.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct DashboardModel {
    spec: DashboardSpec,
}

impl DashboardModel {
    pub(crate) fn from_spec(spec: DashboardSpec) -> Self {
        Self { spec }
    }

    pub(crate) fn view(&self) -> DashboardModelView {
        DashboardModelView {
            title: self.spec.title.clone(),
            items: layout::visible_items(&self.spec.layout),
            panels: self.visible_panel_ids(),
            skipped_panels: self.spec.skipped_panels,
            refresh_rate_ms: self.spec.refresh_rate_ms,
        }
    }

    pub(crate) fn visible_panel_ids(&self) -> Vec<PanelId> {
        layout::visible_panel_ids(&self.spec.layout)
    }

    pub(crate) fn panel_spec(&self, id: &PanelId) -> Option<&PanelSpec> {
        self.spec.panels.get(id.source_index()).map(Arc::as_ref)
    }

    pub(crate) fn set_row_collapsed(&mut self, id: RowId, collapsed: bool) -> Vec<PanelId> {
        layout::set_row_collapsed(&mut self.spec.layout, id, collapsed)
    }

    pub(crate) fn set_active_tab(&mut self, id: TabGroupId, index: usize) -> Vec<PanelId> {
        layout::set_active_tab(&mut self.spec.layout, id, index)
    }

    pub(crate) fn active_variable_scopes(&self) -> HashSet<VariableScopeId> {
        let mut scopes = HashSet::from([0]);
        for id in self.visible_panel_ids() {
            if self.panel_spec(&id).is_none() {
                continue;
            }
            let mut scope = self
                .spec
                .variables
                .panel_scopes
                .get(id.source_index())
                .copied()
                .unwrap_or(0);
            while scopes.insert(scope) {
                match self
                    .spec
                    .variables
                    .scopes
                    .get(scope)
                    .and_then(|scope| scope.parent)
                {
                    Some(parent) => scope = parent,
                    None => break,
                }
            }
        }
        scopes
    }

    pub(crate) fn variable_declarations(&self) -> &VariableDeclarations {
        &self.spec.variables
    }

    pub(crate) fn set_variable_declarations(&mut self, declarations: VariableDeclarations) {
        self.spec.variables = declarations;
    }

    pub(crate) fn layout(&self) -> &DashboardLayout {
        &self.spec.layout
    }

    /// Replaces the layout with a materialized projection. When `visible` is
    /// supplied, hidden panels are removed from every container; row/tab
    /// invariants stay owned by the dashboard module either way.
    pub(crate) fn apply_dynamic_projection(
        &mut self,
        expanded: &DashboardLayout,
        visible: Option<&HashMap<PanelId, bool>>,
    ) {
        fn filter(items: &mut [DashboardLayoutItem], visible: &HashMap<PanelId, bool>) {
            for item in items {
                match item {
                    DashboardLayoutItem::AutoGrid(grid) => grid
                        .items
                        .retain(|item| visible.get(&item.id).copied().unwrap_or(true)),
                    DashboardLayoutItem::Row(row) => filter(&mut row.children, visible),
                    DashboardLayoutItem::Tabs(group) => {
                        for tab in &mut group.tabs {
                            filter(&mut tab.children, visible)
                        }
                    }
                    DashboardLayoutItem::Panel(_) => {}
                }
            }
        }
        self.spec.layout = expanded.clone();
        if let Some(visible) = visible {
            filter(&mut self.spec.layout.items, visible);
        }
    }

    /// Copies interactive container state (collapsed rows, active tabs) from
    /// `source` onto the matching containers of this document.
    pub(crate) fn sync_container_state_from(&mut self, source: &DashboardModel) {
        fn sync(items: &mut [DashboardLayoutItem], source: &DashboardModel) {
            for item in items {
                match item {
                    DashboardLayoutItem::Row(row) => {
                        if let Some(previous) = source.row(row.id) {
                            row.collapsed = previous.collapsed;
                        }
                        sync(&mut row.children, source);
                    }
                    DashboardLayoutItem::Tabs(group) => {
                        if let Some(previous) = source.tabs(group.id) {
                            group.active = previous.active;
                        }
                        for tab in &mut group.tabs {
                            sync(&mut tab.children, source);
                        }
                    }
                    _ => {}
                }
            }
        }
        sync(&mut self.spec.layout.items, source);
    }

    /// Test-only layout access for fixtures in other modules.
    #[cfg(test)]
    pub(crate) fn test_layout_mut(&mut self) -> &mut DashboardLayout {
        &mut self.spec.layout
    }

    pub(crate) fn row(&self, id: RowId) -> Option<&DashboardRow> {
        layout::row(&self.spec.layout, id)
    }

    pub(crate) fn tabs(&self, id: TabGroupId) -> Option<&DashboardTabs> {
        layout::tabs(&self.spec.layout, id)
    }

    pub(crate) fn visible_items(&self) -> Vec<VisibleDashboardItem> {
        layout::visible_items(&self.spec.layout)
    }

    pub(crate) fn first_tab_descendant(&self, id: TabGroupId) -> Option<DashboardItemId> {
        layout::first_tab_descendant(&self.spec.layout, id)
    }

    pub(crate) fn first_visible(&self) -> Option<DashboardItemId> {
        layout::first_visible(&self.spec.layout)
    }

    pub(crate) fn nearest_visible_ancestor(&self, id: DashboardItemId) -> Option<DashboardItemId> {
        layout::nearest_visible_ancestor(&self.spec.layout, id)
    }

    pub(crate) fn auto_grid_settings_for_panel(
        &self,
        id: &PanelId,
    ) -> Option<(AutoGridOptions, Option<bool>)> {
        layout::auto_grid_settings_for_panel(&self.spec.layout, id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalized_definitions_are_domain_owned() {
        use super::panel::{
            DisplayFormat, GraphAxisPlacement, GraphDrawStyle, GraphOptions, GraphPointMode,
            GraphStackingMode, GridUnit, PanelOptions, PanelType, QueryMode, QueryResolution,
            SummaryCalc, ThresholdMode, ThresholdStep, Thresholds, ValueMapping,
        };

        // Display definitions format values on their own, without UI imports.
        let display = DisplayFormat {
            unit: Some("bytes".to_string()),
            decimals: Some(1),
            no_value: Some("n/a".to_string()),
            value_mappings: vec![ValueMapping {
                matcher: crate::dashboard::panel::MappingMatch::Range(0.0..=0.0),
                text: "zero".to_string(),
            }],
        };
        assert_eq!(display.format_number(1_536.0), "1.5KiB");
        assert_eq!(display.format_value(Some(0.0)), "zero");
        assert_eq!(display.format_value(None), "n/a");

        // Panel definitions carry their defaults and variants.
        let PanelOptions::Graph(options) = &PanelOptions::Graph(GraphOptions::default()) else {
            panic!("graph options must stay attached to their panel options");
        };
        assert_eq!(options.draw_style, GraphDrawStyle::Line);
        assert_eq!(options.show_points, GraphPointMode::Auto);
        assert_eq!(options.axis_placement, GraphAxisPlacement::Visible);
        assert_eq!(options.stacking, GraphStackingMode::Off);
        assert_eq!(
            PanelOptions::Summary(SummaryCalc::Mean),
            PanelOptions::Summary(SummaryCalc::Mean)
        );
        assert_ne!(PanelType::Graph, PanelType::Unknown);

        // Query and grid definitions are plain domain data.
        assert_ne!(QueryMode::Range, QueryMode::Instant);
        assert_eq!(
            QueryResolution {
                min_interval: Some("$step".to_string()),
                max_data_points: Some(100),
                target_min_intervals: vec![None],
            }
            .max_data_points,
            Some(100)
        );
        assert_eq!(
            GridUnit {
                x: 1,
                y: 2,
                w: 3,
                h: 4
            }
            .w,
            3
        );

        // Thresholds pair their steps with marker colors.
        let thresholds = Thresholds {
            mode: ThresholdMode::Percentage,
            steps: vec![ThresholdStep {
                value: Some(50.0),
                color: ratatui::style::Color::Red,
            }],
            style: None,
        };
        assert_eq!(thresholds.steps[0].value, Some(50.0));

        // Display-name templates parse and render inside the domain.
        let template = DisplayNameTemplate::parse("${__field.labels.a}").unwrap();
        let labels = std::collections::HashMap::from([("a".to_string(), "1".to_string())]);
        assert_eq!(template.render("alias", "Value", &labels), "1");

        // Logical cell dimensions stay domain-owned for layouts and exports.
        assert_eq!(LOGICAL_CELL_WIDTH_PX, 10);
        assert_eq!(LOGICAL_CELL_HEIGHT_PX, 18);
    }

    mod aggregate {
        use super::*;
        use std::collections::HashSet;

        fn panel(title: &str) -> PanelSpec {
            PanelSpec {
                title: title.to_string(),
                ..PanelSpec::default()
            }
        }

        fn spec(layout: DashboardLayout, panels: Vec<PanelSpec>) -> DashboardSpec {
            DashboardSpec {
                title: "Dashboard".to_string(),
                panels: panels.into_iter().map(Arc::new).collect(),
                layout,
                ..DashboardSpec::default()
            }
        }

        #[test]
        fn empty_dashboards_have_no_visible_panels_and_only_the_root_scope() {
            let model = DashboardModel::from_spec(DashboardSpec::default());

            assert!(model.visible_panel_ids().is_empty());
            assert!(model.view().items.is_empty());
            assert_eq!(model.active_variable_scopes(), HashSet::from([0]));
        }

        #[test]
        fn nested_row_and_tab_visibility_preserve_depth_and_source_order() {
            let layout = DashboardLayout::new(vec![DashboardLayoutItem::Row(DashboardRow::new(
                RowId(0),
                "Section",
                false,
                false,
                vec![DashboardLayoutItem::Tabs(DashboardTabs::new(
                    TabGroupId(0),
                    vec![
                        DashboardTab {
                            title: "First".into(),
                            children: vec![DashboardLayoutItem::panel(1)],
                        },
                        DashboardTab {
                            title: "Second".into(),
                            children: vec![DashboardLayoutItem::panel(0)],
                        },
                    ],
                ))],
            ))]);
            let mut model =
                DashboardModel::from_spec(spec(layout, vec![panel("Second"), panel("First")]));

            assert_eq!(model.visible_panel_ids(), vec![PanelId::source(1)]);
            assert_eq!(
                model.view().items,
                vec![
                    VisibleDashboardItem {
                        id: DashboardItemId::Row(RowId(0)),
                        depth: 0,
                    },
                    VisibleDashboardItem {
                        id: DashboardItemId::Tabs(TabGroupId(0)),
                        depth: 1,
                    },
                    VisibleDashboardItem::panel(1, 2),
                ]
            );

            assert_eq!(
                model.set_active_tab(TabGroupId(0), 1),
                vec![PanelId::source(0)]
            );
            assert_eq!(model.visible_panel_ids(), vec![PanelId::source(0)]);
        }

        #[test]
        fn hidden_header_rows_are_transparent_and_hide_their_header() {
            let layout = DashboardLayout::new(vec![DashboardLayoutItem::Row(DashboardRow::new(
                RowId(0),
                "Hidden",
                true,
                true,
                vec![DashboardLayoutItem::panel(0)],
            ))]);
            let model = DashboardModel::from_spec(spec(layout, vec![panel("Visible")]));

            assert_eq!(model.visible_panel_ids(), vec![PanelId::source(0)]);
            assert_eq!(model.view().items, vec![VisibleDashboardItem::panel(0, 0)]);
        }

        #[test]
        fn collapsing_and_expanding_a_row_returns_only_newly_visible_ids() {
            let layout = DashboardLayout::new(vec![DashboardLayoutItem::Row(DashboardRow::new(
                RowId(0),
                "Collapsed",
                true,
                false,
                vec![DashboardLayoutItem::panel(3), DashboardLayoutItem::panel(1)],
            ))]);
            let mut model = DashboardModel::from_spec(spec(
                layout,
                vec![panel("Zero"), panel("One"), panel("Two"), panel("Three")],
            ));

            assert!(model.set_row_collapsed(RowId(0), true).is_empty());
            assert_eq!(
                model.set_row_collapsed(RowId(0), false),
                vec![PanelId::source(3), PanelId::source(1)]
            );
            assert_eq!(
                model.visible_panel_ids(),
                vec![PanelId::source(3), PanelId::source(1)]
            );
        }

        #[test]
        fn panel_and_scope_references_are_validated_against_the_spec() {
            let layout = DashboardLayout::flat(2);
            let mut variables = VariableDeclarations::default();
            variables.scopes.push(VariableScope {
                parent: Some(0),
                variables: Vec::new(),
            });
            variables.panel_scopes = vec![1, 99];
            let model = DashboardModel::from_spec(DashboardSpec {
                title: "Scopes".to_string(),
                panels: vec![Arc::new(panel("A")), Arc::new(panel("B"))],
                layout,
                variables,
                skipped_panels: 0,
                refresh_rate_ms: None,
                initial_values: HashMap::new(),
            });

            assert!(model.panel_spec(&PanelId::source(0)).is_some());
            assert!(model.panel_spec(&PanelId::source(99)).is_none());
            assert_eq!(model.active_variable_scopes(), HashSet::from([0, 1, 99]));
            assert_eq!(model.variable_declarations().scopes.len(), 2);
        }

        #[test]
        fn unknown_rows_and_tabs_leave_the_document_unchanged() {
            let mut model =
                DashboardModel::from_spec(spec(DashboardLayout::flat(1), vec![panel("Only")]));

            assert!(model.set_row_collapsed(RowId(9), true).is_empty());
            assert!(model.set_active_tab(TabGroupId(9), 0).is_empty());
            assert_eq!(model.visible_panel_ids(), vec![PanelId::source(0)]);
        }
    }

    mod display_name {
        use crate::dashboard::DisplayNameTemplate;
        use std::collections::HashMap;

        fn labels() -> HashMap<String, String> {
            HashMap::from([
                ("b".to_string(), "2".to_string()),
                ("a".to_string(), "1".to_string()),
            ])
        }

        #[test]
        fn parses_all_documented_expressions() {
            for input in [
                "${__field.displayName}",
                "${__field.name}",
                "${__field.labels}",
                "${__field.labels.a}",
                "${__field.labels.__values}",
            ] {
                assert!(DisplayNameTemplate::parse(input).is_ok(), "{input}");
            }
        }

        #[test]
        fn renders_mixed_and_repeated_expressions() {
            let template = DisplayNameTemplate::parse(
                "${__field.displayName} / ${__field.name} / ${__field.labels} / ${__field.labels.__values}",
            )
            .unwrap();
            let rendered_all = template.render("alias", "Value", &labels());
            assert_eq!(rendered_all, "alias / Value / a=\"1\", b=\"2\" / 1, 2");

            let repeated =
                DisplayNameTemplate::parse("${__field.labels.a}-${__field.labels.a}").unwrap();
            assert_eq!(repeated.render("alias", "Value", &labels()), "1-1");
        }

        #[test]
        fn sorts_label_pairs_and_values() {
            let template =
                DisplayNameTemplate::parse("${__field.labels} | ${__field.labels.__values}")
                    .unwrap();
            assert_eq!(
                template.render("alias", "Value", &labels()),
                "a=\"1\", b=\"2\" | 1, 2"
            );
        }

        #[test]
        fn falls_back_when_result_empty() {
            let missing = DisplayNameTemplate::parse("${__field.labels.missing}").unwrap();
            assert_eq!(missing.render("alias", "Value", &labels()), "alias");

            let empty = DisplayNameTemplate::parse("${__field.labels}").unwrap();
            assert_eq!(empty.render("alias", "Value", &HashMap::new()), "alias");

            let literal_spaces = DisplayNameTemplate::parse("  ").unwrap();
            assert_eq!(
                literal_spaces.render("alias", "Value", &HashMap::new()),
                "  "
            );
        }

        #[test]
        fn rejects_unknown_or_unclosed_expression() {
            for input in [
                "${__field.unknown}",
                "prefix ${__field.labels.a",
                "${__field.labels.}",
                "${__field.labels.__values.extra}",
            ] {
                assert!(DisplayNameTemplate::parse(input).is_err(), "{input}");
            }
        }

        #[test]
        fn preserves_special_label_values() {
            let labels = HashMap::from([("a".to_string(), "ü\"\u{5c}${__field.name}".to_string())]);
            let template = DisplayNameTemplate::parse("${__field.labels.a}").unwrap();
            assert_eq!(
                template.render("alias", "Value", &labels),
                "ü\"\u{5c}${__field.name}"
            );
        }
    }
}
