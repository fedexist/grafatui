use anyhow::{Context, Result};
use serde::Deserialize;
use serde_json::Value;

use super::model;

#[derive(Debug, Deserialize)]
struct RawDashboard {
    title: Option<String>,
    refresh: Option<Value>,
    panels: Option<Vec<RawPanel>>,
    templating: Option<RawTemplating>,
}

#[derive(Debug, Deserialize)]
struct RawTemplating {
    list: Option<Vec<RawVar>>,
}

#[derive(Debug, Deserialize)]
struct RawVar {
    name: String,
    #[serde(rename = "type")]
    var_type: Option<String>,
    query: Option<RawVarQuery>,
    definition: Option<String>,
    regex: Option<String>,
    sort: Option<Value>,
    current: Option<RawVarCurrent>,
    #[serde(rename = "allValue")]
    all_value: Option<String>,
    multi: Option<bool>,
    #[serde(rename = "includeAll")]
    include_all: Option<bool>,
    hide: Option<Value>,
    options: Option<Value>,
    refresh: Option<Value>,
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum RawVarQuery {
    String(String),
    Object { query: Option<String> },
}

#[derive(Debug, Deserialize)]
struct RawVarCurrent {
    text: Option<Value>,
    value: Option<Value>,
}

#[derive(Debug, Deserialize)]
struct RawPanel {
    #[serde(rename = "type")]
    panel_type: String,
    title: Option<String>,
    collapsed: Option<bool>,
    targets: Option<Vec<RawTarget>>,
    #[serde(rename = "gridPos")]
    grid_pos: Option<RawGridPos>,
    panels: Option<Vec<RawPanel>>,
    #[serde(rename = "fieldConfig")]
    field_config: Option<RawFieldConfig>,
    options: Option<RawPanelOptions>,
    interval: Option<String>,
    #[serde(rename = "maxDataPoints")]
    max_data_points: Option<Value>,
}

#[derive(Debug, Deserialize)]
struct RawPanelOptions {
    #[serde(rename = "reduceOptions")]
    reduce_options: Option<Value>,
}

#[derive(Debug, Deserialize)]
struct RawFieldConfig {
    defaults: Option<RawFieldConfigDefaults>,
}

#[derive(Debug, Deserialize)]
struct RawFieldConfigDefaults {
    unit: Option<String>,
    decimals: Option<usize>,
    #[serde(rename = "noValue")]
    no_value: Option<String>,
    #[serde(rename = "displayName")]
    display_name: Option<String>,
    min: Option<f64>,
    max: Option<f64>,
    thresholds: Option<RawThresholds>,
    custom: Option<RawCustom>,
    mappings: Option<Value>,
}

#[derive(Debug, Deserialize)]
struct RawCustom {
    #[serde(rename = "drawStyle")]
    draw_style: Option<String>,
    #[serde(rename = "showPoints")]
    show_points: Option<String>,
    #[serde(rename = "fillOpacity")]
    fill_opacity: Option<u16>,
    #[serde(rename = "axisPlacement")]
    axis_placement: Option<String>,
    #[serde(rename = "lineInterpolation")]
    line_interpolation: Option<String>,
    stacking: Option<RawStacking>,
    #[serde(rename = "axisGridShow")]
    axis_grid_show: Option<bool>,
    #[serde(rename = "thresholdsStyle")]
    thresholds_style: Option<RawThresholdsStyle>,
}

#[derive(Debug, Deserialize)]
struct RawThresholdsStyle {
    mode: Option<String>,
}

#[derive(Debug, Deserialize)]
struct RawStacking {
    mode: Option<String>,
}

#[derive(Debug, Deserialize)]
struct RawThresholds {
    mode: Option<String>,
    steps: Option<Vec<RawThresholdStep>>,
}

#[derive(Debug, Deserialize)]
struct RawThresholdStep {
    value: Option<f64>,
    color: Option<String>,
}

#[derive(Debug, Deserialize)]
struct RawTarget {
    expr: Option<String>,
    #[serde(rename = "legendFormat")]
    legend_format: Option<String>,
    instant: Option<bool>,
    hide: Option<bool>,
    interval: Option<String>,
}

#[derive(Debug, Deserialize)]
struct RawGridPos {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}

pub(super) fn adapt(value: Value) -> Result<model::Dashboard> {
    let raw: RawDashboard =
        serde_json::from_value(value).context("parsing Grafana Classic dashboard JSON")?;
    let mut dashboard = model::Dashboard {
        title: raw.title.unwrap_or_default(),
        refresh: raw
            .refresh
            .and_then(|value| value.as_str().map(str::to_owned)),
        ..model::Dashboard::default()
    };
    dashboard.variables = raw
        .templating
        .and_then(|templating| templating.list)
        .unwrap_or_default()
        .into_iter()
        .enumerate()
        .map(|(index, variable)| variable.normalize(index, &mut dashboard.diagnostics))
        .collect();
    dashboard.layout = normalize_layout(raw.panels.unwrap_or_default(), "panels");
    Ok(dashboard)
}

impl RawVar {
    fn query_string(&self) -> Option<String> {
        let query = self
            .query
            .as_ref()
            .and_then(|query| match query {
                RawVarQuery::String(query) => Some(query.as_str()),
                RawVarQuery::Object { query } => query.as_deref(),
            })
            .or(self.definition.as_deref())?;
        let query = query.trim();
        (!query.is_empty()).then(|| query.to_string())
    }

    fn declaration(
        &self,
        query: Option<&str>,
        sort: crate::dashboard::VariableSort,
    ) -> Option<crate::dashboard::VariableDeclaration> {
        use crate::dashboard::{
            PickerOptions, SavedSelection, VariableDeclaration, VariableOption,
        };
        let kind = self.var_type.as_deref()?;
        if !matches!(kind, "query" | "custom") {
            return None;
        }
        let current = self
            .current
            .as_ref()
            .and_then(|v| v.value.as_ref().or(v.text.as_ref()));
        let mut values: Vec<String> = match current {
            Some(Value::Array(items)) => items
                .iter()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect(),
            Some(Value::String(s)) => vec![s.clone()],
            Some(Value::Number(n)) => vec![n.to_string()],
            _ => Vec::new(),
        };
        let mut options: Vec<_> = self
            .options
            .as_ref()
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|o| {
                let value = o.get("value")?.as_str()?;
                Some(VariableOption {
                    value: value.into(),
                    text: o
                        .get("text")
                        .and_then(Value::as_str)
                        .unwrap_or(value)
                        .into(),
                })
            })
            .collect();
        if kind == "query" {
            sort.apply(&mut options);
        } else if options.is_empty() {
            options = model::custom_options(query.unwrap_or_default());
        }
        if values.is_empty()
            && let Some(first) = options.first()
        {
            values.push(first.value.clone());
        }
        let all = values.iter().any(|v| v == "$__all");
        Some(VariableDeclaration {
            name: self.name.clone(),
            all,
            all_value: self.all_value.clone(),
            repeatable: false,
            query: None,
            picker: (self.hide.as_ref().and_then(Value::as_u64) != Some(2)).then_some(
                PickerOptions {
                    multi: self.multi.unwrap_or(false),
                    include_all: self.include_all.unwrap_or(false) || all,
                },
            ),
            saved: SavedSelection {
                values,
                options,
                ..Default::default()
            },
        })
    }

    fn normalize(
        self,
        index: usize,
        diagnostics: &mut Vec<super::ImportDiagnostic>,
    ) -> model::Variable {
        let query = self.query_string();
        let sort = model::variable_sort(
            self.sort
                .as_ref()
                .filter(|_| self.var_type.as_deref() == Some("query")),
            &format!("templating.list[{index}].sort"),
            diagnostics,
        );
        model::Variable {
            sort,
            retained: self.declaration(query.as_deref(), sort),
            name: self.name,
            kind: self.var_type,
            current: self.current.map(|current| model::VariableCurrent {
                text: current.text,
                value: current.value,
            }),
            query_path: query
                .is_some()
                .then(|| format!("templating.list[{index}].query")),
            query,
            regex: self.regex,
            all_value: self.all_value,
            source_path: format!("templating.list[{index}]"),
            refresh: match self.refresh {
                Some(Value::Number(refresh)) => match refresh.as_u64() {
                    Some(0) => Some(model::VariableRefresh::Never),
                    Some(2) => Some(model::VariableRefresh::OnTimeRangeChange),
                    _ => Some(model::VariableRefresh::OnDashboardLoad),
                },
                Some(Value::Bool(false)) => Some(model::VariableRefresh::Never),
                _ => None,
            },
        }
    }
}

fn normalize_layout(panels: Vec<RawPanel>, path: &str) -> Vec<model::LayoutNode> {
    let mut output = Vec::new();
    let mut expanded_row = None;

    for (index, panel) in panels.into_iter().enumerate() {
        let source_path = format!("{path}[{index}]");
        if panel.panel_type == "row" {
            if let Some((row, _)) = expanded_row.take() {
                output.push(model::LayoutNode::Row(row));
            }

            let collapsed = panel.collapsed.unwrap_or(false);
            let (row, row_base_y) = normalize_classic_row(panel, source_path, collapsed);
            if collapsed {
                output.push(model::LayoutNode::Row(row));
            } else {
                expanded_row = Some((row, row_base_y));
            }
        } else if let Some((row, row_base_y)) = expanded_row.as_mut() {
            row.children.push(normalize_classic_panel(
                panel,
                source_path,
                Some(*row_base_y),
            ));
        } else {
            output.push(normalize_classic_panel(panel, source_path, None));
        }
    }

    if let Some((row, _)) = expanded_row {
        output.push(model::LayoutNode::Row(row));
    }

    output
}

fn normalize_classic_row(
    panel: RawPanel,
    source_path: String,
    collapsed: bool,
) -> (model::Row, i32) {
    let row_base_y = panel
        .grid_pos
        .as_ref()
        .map_or(0, |grid| grid.y.saturating_add(grid.h));
    let children = normalize_layout(
        panel.panels.unwrap_or_default(),
        &format!("{source_path}.panels"),
    )
    .into_iter()
    .map(|node| normalize_child_y(node, row_base_y))
    .collect();

    (
        model::Row {
            variables: Vec::new(),
            title: panel.title.unwrap_or_default(),
            collapsed,
            hidden_header: false,
            source_path,
            children,
        },
        row_base_y,
    )
}

fn normalize_child_y(node: model::LayoutNode, row_base_y: i32) -> model::LayoutNode {
    match node {
        model::LayoutNode::Panel(mut panel) => {
            if let Some(grid) = panel.grid.as_mut() {
                grid.y = grid.y.saturating_sub(row_base_y).max(0);
            }
            model::LayoutNode::Panel(panel)
        }
        model::LayoutNode::Row(row) => model::LayoutNode::Row(row),
        model::LayoutNode::Tabs(tabs) => model::LayoutNode::Tabs(tabs),
        model::LayoutNode::AutoGrid(group) => model::LayoutNode::AutoGrid(group),
    }
}

fn normalize_classic_panel(
    panel: RawPanel,
    source_path: String,
    row_base_y: Option<i32>,
) -> model::LayoutNode {
    let field_defaults = panel.field_config.and_then(|config| {
        config.defaults.map(|defaults| model::FieldDefaults {
            unit: defaults.unit,
            decimals: defaults.decimals,
            no_value: defaults.no_value,
            display_name_path: defaults
                .display_name
                .as_ref()
                .filter(|name| !name.is_empty())
                .map(|_| format!("{source_path}.fieldConfig.defaults.displayName")),
            display_name: defaults.display_name,
            min: defaults.min,
            max: defaults.max,
            thresholds: defaults.thresholds.map(|thresholds| model::Thresholds {
                mode: thresholds.mode,
                steps: thresholds
                    .steps
                    .unwrap_or_default()
                    .into_iter()
                    .map(|step| model::ThresholdStep {
                        value: step.value,
                        color: step.color,
                    })
                    .collect(),
            }),
            custom: defaults.custom.map(|custom| model::GraphCustom {
                draw_style: custom.draw_style,
                show_points: custom.show_points,
                fill_opacity: custom.fill_opacity,
                axis_placement: custom.axis_placement,
                line_interpolation: custom.line_interpolation,
                stacking_mode: custom.stacking.and_then(|stacking| stacking.mode),
                axis_grid_show: custom.axis_grid_show,
                thresholds_style_mode: custom.thresholds_style.and_then(|style| style.mode),
            }),
            mappings_path: defaults
                .mappings
                .as_ref()
                .is_some_and(non_empty_json_value)
                .then(|| format!("{source_path}.fieldConfig.defaults.mappings")),
            mappings: defaults.mappings,
        })
    });
    model::LayoutNode::Panel(model::Panel {
        kind: panel.panel_type,
        title: panel.title.unwrap_or_default(),
        source_path: source_path.clone(),
        targets: panel
            .targets
            .unwrap_or_default()
            .into_iter()
            .enumerate()
            .map(|(index, target)| model::Target {
                expr: target.expr,
                expr_path: format!("{source_path}.targets[{index}].expr"),
                legend_format: target.legend_format,
                instant: target.instant,
                hidden: target.hide == Some(true),
                min_interval: model::MinInterval::new(
                    target.interval,
                    format!("{source_path}.targets[{index}].interval"),
                ),
            })
            .collect(),
        count_as_skipped_if_empty: false,
        grid: panel.grid_pos.map(|grid| model::GridPos {
            x: grid.x,
            y: row_base_y
                .map(|base| grid.y.saturating_sub(base).max(0))
                .unwrap_or(grid.y),
            w: grid.w,
            h: grid.h,
        }),
        field_defaults,
        reduce_options: panel
            .options
            .and_then(|options| options.reduce_options)
            .map(|value| model::ReduceOptions {
                value,
                path: format!("{source_path}.options.reduceOptions"),
            }),
        transformations_path: None,
        min_interval: model::MinInterval::new(panel.interval, format!("{source_path}.interval")),
        max_data_points: model::max_data_points(panel.max_data_points.as_ref()),
    })
}

fn non_empty_json_value(value: &Value) -> bool {
    match value {
        Value::Array(values) => !values.is_empty(),
        Value::Object(values) => !values.is_empty(),
        Value::String(value) => !value.trim().is_empty(),
        Value::Null => false,
        Value::Bool(_) | Value::Number(_) => true,
    }
}
