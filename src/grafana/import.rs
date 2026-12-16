use anyhow::Result;

use super::result::ImportedDashboard;
use super::{ImportDiagnostic, model};
use crate::dashboard::{DashboardSpec, PanelSpec, QueryVariable, VariableRefreshPolicy};

pub(super) fn finish(dashboard: model::Dashboard) -> Result<ImportedDashboard> {
    let model::Dashboard {
        title,
        refresh,
        mut variables,
        layout,
        skipped_panels,
        diagnostics,
    } = dashboard;
    let mut spec = DashboardSpec {
        title,
        refresh_rate_ms: refresh.as_deref().and_then(parse_refresh_rate_ms),
        skipped_panels,
        ..DashboardSpec::default()
    };
    for variable in &mut variables {
        if !query_resolves(variable)
            && let Some(retained) = &mut variable.retained
        {
            retained.query = None;
        }
    }
    spec.variables.scopes[0].variables = variables
        .iter()
        .filter_map(|v| v.retained.clone())
        .collect();
    import_variables(&mut spec, variables);
    let mut imported = ImportedDashboard { spec, diagnostics };
    let mut ids = LayoutIds::default();
    let items = import_layout_nodes(layout, &mut imported, &mut ids, 0)?;
    imported.spec.layout = crate::dashboard::DashboardLayout::new(items);
    Ok(imported)
}

fn import_variables(spec: &mut DashboardSpec, variables: Vec<model::Variable>) {
    for variable in variables {
        let value = variable
            .current
            .as_ref()
            .and_then(|current| current.value.as_ref())
            .or(variable
                .current
                .as_ref()
                .and_then(|current| current.text.as_ref()));
        if let Some(value) = value {
            let mut value = match value {
                serde_json::Value::String(value) => value.clone(),
                serde_json::Value::Array(values) => values
                    .iter()
                    .find_map(|value| value.as_str())
                    .unwrap_or("")
                    .to_string(),
                serde_json::Value::Number(value) => value.to_string(),
                _ => String::new(),
            };
            if value == "$__all" {
                value = variable
                    .all_value
                    .clone()
                    .unwrap_or_else(|| ".*".to_string());
            }
            if !value.is_empty() {
                spec.initial_values.insert(variable.name.clone(), value);
            }
        }

        if variable.kind.as_deref() == Some("query")
            && query_resolves(&variable)
            && !current_is_all(variable.current.as_ref())
            && let (Some(query), Some(query_path)) = (variable.query, variable.query_path)
        {
            spec.variables.classic.push(QueryVariable {
                name: variable.name,
                query,
                regex: variable.regex.filter(|regex| !regex.trim().is_empty()),
                query_path,
                refresh: match variable.refresh {
                    Some(model::VariableRefresh::OnTimeRangeChange) => {
                        VariableRefreshPolicy::OnTimeRangeChange
                    }
                    _ => VariableRefreshPolicy::OnLoad,
                },
            });
        }
    }
}

fn query_resolves(variable: &model::Variable) -> bool {
    if variable.refresh != Some(model::VariableRefresh::Never) {
        return true;
    }
    let value = variable
        .current
        .as_ref()
        .and_then(|current| current.value.as_ref().or(current.text.as_ref()));
    match value {
        Some(serde_json::Value::String(value)) => value.is_empty(),
        Some(serde_json::Value::Array(values)) => values
            .iter()
            .all(|value| matches!(value, serde_json::Value::String(value) if value.is_empty())),
        None => true,
        Some(_) => false,
    }
}

fn current_is_all(current: Option<&model::VariableCurrent>) -> bool {
    current.is_some_and(|current| {
        value_is_all(current.value.as_ref()) || value_is_all(current.text.as_ref())
    })
}

fn value_is_all(value: Option<&serde_json::Value>) -> bool {
    match value {
        Some(serde_json::Value::String(value)) => {
            value == "$__all" || value.eq_ignore_ascii_case("all")
        }
        Some(serde_json::Value::Array(values)) => {
            values.iter().any(|value| value_is_all(Some(value)))
        }
        _ => false,
    }
}

fn import_panel(
    panel: model::Panel,
    out: &mut ImportedDashboard,
    scope: usize,
) -> Result<Option<usize>> {
    let panel_type = match panel.kind.as_str() {
        "graph" | "timeseries" => crate::dashboard::panel::PanelType::Graph,
        "stat" => crate::dashboard::panel::PanelType::Stat,
        "gauge" => crate::dashboard::panel::PanelType::Gauge,
        "bargauge" => crate::dashboard::panel::PanelType::BarGauge,
        "table" => crate::dashboard::panel::PanelType::Table,
        "heatmap" => crate::dashboard::panel::PanelType::Heatmap,
        _ => crate::dashboard::panel::PanelType::Unknown,
    };

    if panel_type == crate::dashboard::panel::PanelType::Unknown {
        if !panel.kind.is_empty() && panel.kind != "row" {
            out.spec.skipped_panels += 1;
            out.diagnostics.push(ImportDiagnostic::new(
                "skipped_panel",
                panel.source_path,
                format!(
                    "unsupported panel type `{}` skipped for panel `{}`",
                    panel.kind, panel.title
                ),
            ));
        }
        return Ok(None);
    }

    let summary_calc = panel.reduce_options.as_ref().and_then(|options| {
        if !matches!(
            panel_type,
            crate::dashboard::panel::PanelType::Stat
                | crate::dashboard::panel::PanelType::Gauge
                | crate::dashboard::panel::PanelType::BarGauge
        ) {
            return None;
        }
        parse_summary_calc(&options.value)
    });

    let mut exprs = Vec::new();
    let mut expr_paths = Vec::new();
    let mut legends = Vec::new();
    let mut query_modes = Vec::new();
    let mut target_min_intervals = Vec::new();
    for target in panel.targets {
        if target.hidden {
            continue;
        }
        if let Some(expr) = target.expr {
            exprs.push(expr);
            expr_paths.push(target.expr_path);
            legends.push(target.legend_format);
            query_modes.push(match (target.instant, summary_calc) {
                (None, Some(_)) => crate::dashboard::panel::QueryMode::Range,
                _ => query_mode_for_target(target.instant, panel_type),
            });
            target_min_intervals.push(checked_min_interval(target.min_interval, out));
        }
    }
    let resolution = crate::dashboard::panel::QueryResolution {
        min_interval: checked_min_interval(panel.min_interval, out),
        max_data_points: panel.max_data_points,
        target_min_intervals,
    };

    let mut thresholds = None;
    let mut min = None;
    let mut max = None;
    let mut autogrid = None;
    let mut display = crate::dashboard::panel::DisplayFormat::default();
    let mut display_name_template = None;
    let mut graph_options = crate::dashboard::panel::GraphOptions::default();

    if let Some(path) = panel.transformations_path {
        out.diagnostics.push(ImportDiagnostic::new(
            "ignored_field",
            path,
            "`transformations` are not supported yet; queries will run without Grafana transformations",
        ));
    }

    if let Some(options) = &panel.reduce_options
        && summary_calc.is_none()
    {
        out.diagnostics.push(ImportDiagnostic::new(
            "ignored_field",
            options.path.clone(),
            "`options.reduceOptions` is unsupported for this panel or contains unsupported settings; Grafatui will use default value selection",
        ));
    }

    if let Some(defaults) = panel.field_defaults {
        if let Some(name) = defaults.display_name.filter(|name| !name.is_empty()) {
            match crate::dashboard::DisplayNameTemplate::parse(&name) {
                Ok(template) => display_name_template = Some(template),
                Err(error) => out.diagnostics.push(ImportDiagnostic::new(
                    "ignored_field",
                    defaults.display_name_path.unwrap_or_else(|| {
                        format!("{}.fieldConfig.defaults.displayName", panel.source_path)
                    }),
                    format!(
                        "unsupported display-name template: {error}; using default series names"
                    ),
                )),
            }
        }
        let (value_mappings, mappings_supported) = parse_value_mappings(defaults.mappings.as_ref());
        if !mappings_supported && let Some(path) = defaults.mappings_path {
            out.diagnostics.push(ImportDiagnostic::new(
                "ignored_field",
                path,
                "`fieldConfig.defaults.mappings` contains unsupported entries; expected exact numeric or range mappings with text",
            ));
        }
        graph_options = graph_options_from_custom(defaults.custom.as_ref());
        display = crate::dashboard::panel::DisplayFormat {
            unit: defaults.unit,
            decimals: defaults.decimals,
            no_value: defaults.no_value,
            value_mappings,
        };
        min = defaults.min;
        max = defaults.max;
        autogrid = defaults
            .custom
            .as_ref()
            .and_then(|custom| custom.axis_grid_show);
        thresholds = thresholds_from_model(defaults.thresholds, defaults.custom.as_ref());
    }

    if !exprs.is_empty() {
        let options = match (panel_type, summary_calc) {
            (crate::dashboard::panel::PanelType::Graph, _) => {
                crate::dashboard::panel::PanelOptions::Graph(graph_options)
            }
            (
                crate::dashboard::panel::PanelType::Stat
                | crate::dashboard::panel::PanelType::Gauge
                | crate::dashboard::panel::PanelType::BarGauge,
                Some(calc),
            ) => crate::dashboard::panel::PanelOptions::Summary(calc),
            _ => crate::dashboard::panel::PanelOptions::None,
        };
        let index = out.spec.panels.len();
        out.spec.variables.panel_scopes.push(scope);
        out.spec.panels.push(std::sync::Arc::new(PanelSpec {
            title: panel.title,
            exprs,
            expr_paths,
            legends,
            query_modes,
            grid: panel.grid.map(|grid| crate::dashboard::panel::GridUnit {
                x: grid.x,
                y: grid.y,
                w: grid.w,
                h: grid.h,
            }),
            panel_type,
            thresholds,
            min,
            max,
            autogrid,
            display,
            display_name_template,
            options,
            resolution,
        }));
        Ok(Some(index))
    } else {
        if panel.count_as_skipped_if_empty {
            out.spec.skipped_panels += 1;
        }
        Ok(None)
    }
}

fn import_layout_nodes(
    nodes: Vec<model::LayoutNode>,
    out: &mut ImportedDashboard,
    ids: &mut LayoutIds,
    scope: usize,
) -> Result<Vec<crate::dashboard::DashboardLayoutItem>> {
    let mut items = Vec::new();
    for node in nodes {
        match node {
            model::LayoutNode::AutoGrid(group) => {
                let mut retained_items = Vec::with_capacity(group.items.len());
                for item in group.items {
                    if let Some(index) = import_panel(item.panel, out, scope)? {
                        retained_items.push(crate::dashboard::AutoGridItem {
                            id: crate::dashboard::PanelId::source(index),
                            fit_content: item.fit_content,
                            behavior: item.behavior,
                        });
                    }
                }
                items.push(crate::dashboard::DashboardLayoutItem::AutoGrid(
                    crate::dashboard::DashboardAutoGrid {
                        options: group.options,
                        items: retained_items,
                    },
                ));
            }
            model::LayoutNode::Panel(panel) => {
                if let Some(index) = import_panel(panel, out, scope)? {
                    items.push(crate::dashboard::DashboardLayoutItem::panel(index));
                }
            }
            model::LayoutNode::Row(row) => {
                let id = crate::dashboard::RowId(ids.next_row);
                ids.next_row += 1;
                let child_scope = import_scope(row.variables, scope, out);
                let children = import_layout_nodes(row.children, out, ids, child_scope)?;
                items.push(crate::dashboard::DashboardLayoutItem::Row(
                    crate::dashboard::DashboardRow::new(
                        id,
                        row.title,
                        row.collapsed,
                        row.hidden_header,
                        children,
                    ),
                ));
            }
            model::LayoutNode::Tabs(group) => {
                let id = crate::dashboard::TabGroupId(ids.next_tabs);
                ids.next_tabs += 1;
                let mut tabs = Vec::with_capacity(group.tabs.len());
                for tab in group.tabs {
                    let child_scope = import_scope(tab.variables, scope, out);
                    tabs.push(crate::dashboard::DashboardTab {
                        title: tab.title,
                        children: import_layout_nodes(tab.children, out, ids, child_scope)?,
                    });
                }
                items.push(crate::dashboard::DashboardLayoutItem::Tabs(
                    crate::dashboard::DashboardTabs::new(id, tabs),
                ));
            }
        }
    }
    Ok(items)
}

fn range_mapping(options: &serde_json::Value) -> Option<crate::dashboard::panel::ValueMapping> {
    let bound = |key: &str, fallback| match options.get(key) {
        None | Some(serde_json::Value::Null) => Some(fallback),
        Some(number) => number.as_f64().filter(|n| n.is_finite()),
    };
    let from = bound("from", f64::NEG_INFINITY)?;
    let to = bound("to", f64::INFINITY)?;
    let text = options.get("result")?.get("text")?.as_str()?;
    (from <= to).then(|| crate::dashboard::panel::ValueMapping {
        range: from..=to,
        text: text.to_owned(),
    })
}

fn parse_value_mappings(
    raw: Option<&serde_json::Value>,
) -> (Vec<crate::dashboard::panel::ValueMapping>, bool) {
    let Some(raw) = raw else {
        return (Vec::new(), true);
    };
    let Some(entries) = raw.as_array() else {
        return (Vec::new(), false);
    };

    let mut mappings = Vec::new();
    let mut fully_supported = true;
    for entry in entries {
        let kind = entry.get("type").and_then(serde_json::Value::as_str);
        if kind == Some("range") {
            if let Some(mapping) = entry.get("options").and_then(range_mapping) {
                mappings.push(mapping);
            } else {
                fully_supported = false;
            }
            continue;
        }
        if kind != Some("value") {
            fully_supported = false;
            continue;
        }
        let Some(options) = entry.get("options").and_then(serde_json::Value::as_object) else {
            fully_supported = false;
            continue;
        };
        if options.is_empty() {
            fully_supported = false;
        }
        for (raw_value, result) in options {
            let value = raw_value
                .parse::<f64>()
                .ok()
                .filter(|value| value.is_finite());
            let text = result
                .get("text")
                .and_then(serde_json::Value::as_str)
                .map(str::to_owned);
            match (value, text) {
                (Some(value), Some(text)) => {
                    mappings.push(crate::dashboard::panel::ValueMapping {
                        range: value..=value,
                        text,
                    });
                }
                _ => fully_supported = false,
            }
        }
    }
    (mappings, fully_supported)
}

#[derive(Default)]
struct LayoutIds {
    next_row: usize,
    next_tabs: usize,
}

/// Whether an imported min interval is a non-zero duration such as `30s` or `>1m`.
fn is_min_interval(text: &str) -> bool {
    let text = text.trim();
    let text = text.strip_prefix('>').unwrap_or(text).trim();
    !text.is_empty() && humantime::parse_duration(text).is_ok_and(|interval| !interval.is_zero())
}

/// Keeps a min interval that is a duration or references a variable, which
/// resolves when queries run; anything else is dropped with a diagnostic.
fn checked_min_interval(
    interval: Option<model::MinInterval>,
    out: &mut ImportedDashboard,
) -> Option<String> {
    let interval = interval?;
    if interval.text.contains('$') || is_min_interval(&interval.text) {
        return Some(interval.text);
    }
    out.diagnostics.push(ImportDiagnostic::new(
        "ignored_field",
        interval.path,
        format!(
            "min interval `{}` is not a duration; the default query step is used",
            interval.text
        ),
    ));
    None
}

fn query_mode_for_target(
    instant: Option<bool>,
    panel_type: crate::dashboard::panel::PanelType,
) -> crate::dashboard::panel::QueryMode {
    match instant {
        Some(true) => crate::dashboard::panel::QueryMode::Instant,
        Some(false) => crate::dashboard::panel::QueryMode::Range,
        None => default_query_mode_for_panel(panel_type),
    }
}

fn parse_summary_calc(value: &serde_json::Value) -> Option<crate::dashboard::panel::SummaryCalc> {
    use crate::dashboard::panel::SummaryCalc;
    let options = value.as_object()?;
    if options
        .keys()
        .any(|key| !matches!(key.as_str(), "calcs" | "fields" | "values" | "limit"))
    {
        return None;
    }
    if !matches!(
        options.get("values"),
        None | Some(serde_json::Value::Bool(false))
    ) {
        return None;
    }
    match options.get("fields") {
        None => {}
        Some(serde_json::Value::String(fields)) if fields.is_empty() => {}
        _ => return None,
    }
    let calc = match options.get("calcs") {
        None => "last",
        Some(serde_json::Value::Array(calcs)) if calcs.is_empty() => "last",
        Some(serde_json::Value::Array(calcs)) if calcs.len() == 1 => calcs[0].as_str()?,
        _ => return None,
    };
    match calc {
        "last" => Some(SummaryCalc::Last),
        "lastNotNull" => Some(SummaryCalc::LastNotNull),
        "min" => Some(SummaryCalc::Min),
        "max" => Some(SummaryCalc::Max),
        "mean" => Some(SummaryCalc::Mean),
        "sum" => Some(SummaryCalc::Sum),
        _ => None,
    }
}

fn default_query_mode_for_panel(
    panel_type: crate::dashboard::panel::PanelType,
) -> crate::dashboard::panel::QueryMode {
    match panel_type {
        crate::dashboard::panel::PanelType::Gauge
        | crate::dashboard::panel::PanelType::BarGauge
        | crate::dashboard::panel::PanelType::Table => crate::dashboard::panel::QueryMode::Instant,
        _ => crate::dashboard::panel::QueryMode::Range,
    }
}

fn graph_options_from_custom(
    custom: Option<&model::GraphCustom>,
) -> crate::dashboard::panel::GraphOptions {
    let Some(custom) = custom else {
        return crate::dashboard::panel::GraphOptions::default();
    };
    crate::dashboard::panel::GraphOptions {
        draw_style: parse_graph_draw_style(custom.draw_style.as_deref()),
        show_points: parse_graph_point_mode(custom.show_points.as_deref()),
        fill_opacity: custom.fill_opacity.map(|value| value.min(100) as u8),
        axis_placement: parse_graph_axis_placement(custom.axis_placement.as_deref()),
        line_interpolation: custom
            .line_interpolation
            .as_ref()
            .filter(|value| !value.trim().is_empty())
            .cloned(),
        stacking: parse_graph_stacking_mode(custom.stacking_mode.as_deref()),
    }
}

fn thresholds_from_model(
    thresholds: Option<model::Thresholds>,
    custom: Option<&model::GraphCustom>,
) -> Option<crate::dashboard::panel::Thresholds> {
    let thresholds = thresholds?;
    let mode = match thresholds.mode.as_deref() {
        Some("percentage") => crate::dashboard::panel::ThresholdMode::Percentage,
        _ => crate::dashboard::panel::ThresholdMode::Absolute,
    };
    let mut steps: Vec<_> = thresholds
        .steps
        .into_iter()
        .map(|step| {
            let color = step.color.unwrap_or_else(|| "green".to_string());
            crate::dashboard::panel::ThresholdStep {
                value: step.value,
                color: super::parse_grafana_color(&color),
            }
        })
        .collect();
    steps.sort_by(|a, b| {
        let a_value = a.value.unwrap_or(f64::NEG_INFINITY);
        let b_value = b.value.unwrap_or(f64::NEG_INFINITY);
        a_value
            .partial_cmp(&b_value)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    (!steps.is_empty()).then(|| crate::dashboard::panel::Thresholds {
        mode,
        steps,
        style: Some(
            custom
                .and_then(|custom| custom.thresholds_style_mode.clone())
                .unwrap_or_else(|| "line".to_string()),
        ),
    })
}

fn parse_graph_draw_style(value: Option<&str>) -> crate::dashboard::panel::GraphDrawStyle {
    match value {
        Some("points") => crate::dashboard::panel::GraphDrawStyle::Points,
        Some("bars") => crate::dashboard::panel::GraphDrawStyle::Bars,
        _ => crate::dashboard::panel::GraphDrawStyle::Line,
    }
}

fn parse_graph_point_mode(value: Option<&str>) -> crate::dashboard::panel::GraphPointMode {
    match value {
        Some("always") => crate::dashboard::panel::GraphPointMode::Always,
        Some("never") => crate::dashboard::panel::GraphPointMode::Never,
        _ => crate::dashboard::panel::GraphPointMode::Auto,
    }
}

fn parse_graph_axis_placement(value: Option<&str>) -> crate::dashboard::panel::GraphAxisPlacement {
    match value {
        Some("hidden") => crate::dashboard::panel::GraphAxisPlacement::Hidden,
        _ => crate::dashboard::panel::GraphAxisPlacement::Visible,
    }
}

fn parse_graph_stacking_mode(value: Option<&str>) -> crate::dashboard::panel::GraphStackingMode {
    match value {
        Some("normal") => crate::dashboard::panel::GraphStackingMode::Normal,
        Some("percent") => crate::dashboard::panel::GraphStackingMode::Percent,
        _ => crate::dashboard::panel::GraphStackingMode::Off,
    }
}

fn parse_refresh_rate_ms(refresh: &str) -> Option<u64> {
    let refresh = refresh.trim();
    if refresh.is_empty()
        || refresh.eq_ignore_ascii_case("false")
        || refresh.eq_ignore_ascii_case("off")
    {
        return None;
    }
    let duration = humantime::parse_duration(refresh).ok()?;
    u64::try_from(duration.as_millis()).ok()
}

fn import_scope(
    variables: Vec<model::Variable>,
    parent: usize,
    out: &mut ImportedDashboard,
) -> usize {
    if variables.is_empty() {
        return parent;
    }
    let scope = out.spec.variables.scopes.len();
    out.spec
        .variables
        .scopes
        .push(crate::dashboard::VariableScope {
            parent: Some(parent),
            variables: variables.into_iter().filter_map(|v| v.retained).collect(),
        });
    scope
}
