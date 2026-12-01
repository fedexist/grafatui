//! Grafana importer tests, grouped by document, adapter, and behavior.

use crate::dashboard::{DashboardLayout, DashboardModel, DashboardSpec};
use crate::grafana::document::{
    DocumentFormat, import_document, load_grafana_dashboard, parse_document,
    parse_grafana_dashboard,
};
use crate::grafana::model;
use crate::grafana::{ImportedDashboard, variable_diagnostics};

mod autogrid;
mod classic;
mod compatibility;
mod diagnostics;
mod document;
mod options;
mod v2_layout;
mod v2_panels;
mod v2_variables;

/// Visible panel source indices for import assertions.
fn visible_indices(layout: &DashboardLayout) -> Vec<usize> {
    let spec = DashboardSpec {
        layout: layout.clone(),
        ..DashboardSpec::default()
    };
    DashboardModel::from_spec(spec)
        .visible_panel_ids()
        .iter()
        .map(|id| id.source_index())
        .collect()
}

/// Traverses an imported layout through the document model.
fn dashboard_model(imported: &ImportedDashboard) -> DashboardModel {
    DashboardModel::from_spec(DashboardSpec {
        layout: imported.spec.layout.clone(),
        ..DashboardSpec::default()
    })
}

fn test_model_panel(kind: &str, expr: Option<&str>) -> model::LayoutNode {
    model::LayoutNode::Panel(model::Panel {
        kind: kind.into(),
        title: kind.into(),
        source_path: format!("layout.{kind}"),
        targets: expr
            .into_iter()
            .map(|expr| model::Target {
                expr: Some(expr.into()),
                expr_path: format!("layout.{kind}.expr"),
                legend_format: None,
                instant: None,
                hidden: false,
                min_interval: None,
            })
            .collect(),
        count_as_skipped_if_empty: false,
        grid: None,
        field_defaults: None,
        reduce_options: None,
        transformations_path: None,
        min_interval: None,
        max_data_points: None,
    })
}

fn minimal_v2_with_layout(layout: serde_json::Value) -> serde_json::Value {
    serde_json::json!({
        "apiVersion": "dashboard.grafana.app/v2",
        "kind": "Dashboard",
        "metadata": {"name": "test"},
        "spec": {
            "title": "Test",
            "elements": {},
            "layout": layout,
            "variables": [],
            "timeSettings": {"from": "now-6h", "to": "now", "autoRefresh": ""}
        },
        "status": {}
    })
}

fn valid_v2_resource() -> serde_json::Value {
    serde_json::json!({
        "apiVersion": "dashboard.grafana.app/v2",
        "kind": "Dashboard",
        "spec": {
            "title": "Test",
            "elements": {
                "panel-1": {
                    "kind": "Panel",
                    "spec": {
                        "id": 1,
                        "title": "Panel",
                        "links": [],
                        "data": {"kind": "QueryGroup", "spec": {"queries": [], "transformations": [], "queryOptions": {}}},
                        "vizConfig": {"kind": "VizConfig", "group": "timeseries", "version": "v0", "spec": {"fieldConfig": {"defaults": {}}, "options": {}}}
                    }
                }
            },
            "layout": {"kind": "GridLayout", "spec": {"items": [{
                "kind": "GridLayoutItem",
                "spec": {"x": 0, "y": 0, "width": 1, "height": 1, "element": {"kind": "ElementReference", "name": "panel-1"}}
            }]}},
            "variables": [],
            "timeSettings": {"from": "now-6h", "to": "now", "autoRefresh": ""}
        }
    })
}

fn v2_row_resource_with_field(field: &str, value: serde_json::Value) -> serde_json::Value {
    let mut json = valid_v2_resource();
    let mut row_spec = serde_json::json!({
        "title": "Row",
        "layout": {"kind": "GridLayout", "spec": {"items": []}}
    });
    row_spec
        .as_object_mut()
        .unwrap()
        .insert(field.into(), value);
    json["spec"]["layout"] = serde_json::json!({
        "kind": "RowsLayout",
        "spec": {
            "rows": [{"kind": "RowsLayoutRow", "spec": row_spec}]
        }
    });
    json
}

fn make_v2_panel_importable(json: &mut serde_json::Value) {
    json["spec"]["elements"]["panel-1"]["spec"]["data"]["spec"]["queries"] = serde_json::json!([{
        "kind": "PanelQuery",
        "spec": {
            "hidden": false,
            "refId": "A",
            "query": {
                "kind": "DataQuery",
                "group": "prometheus",
                "spec": {"expr": "up"}
            }
        }
    }]);
}

/// The importer boundary exposes dashboard-domain definitions only: callers
/// can read every imported value through `DashboardSpec` and the diagnostic
/// DTO, with no app, UI, export, or runtime transfer objects alongside it.
#[test]
fn import_returns_domain_spec() {
    let imported = parse_grafana_dashboard(
        r#"{"title":"Boundary","panels":[{"type":"timeseries","title":"CPU","targets":[{"expr":"up"}]}]}"#,
    )
    .unwrap();

    let crate::grafana::ImportedDashboard { spec, diagnostics } = imported;
    let spec: crate::dashboard::DashboardSpec = spec;
    let _: &crate::dashboard::DashboardLayout = &spec.layout;
    let _: &crate::dashboard::VariableDeclarations = &spec.variables;
    let _: &Vec<std::sync::Arc<crate::dashboard::PanelSpec>> = &spec.panels;
    let _: &Vec<crate::grafana::ImportDiagnostic> = &diagnostics;

    assert_eq!(spec.title, "Boundary");
    assert_eq!(spec.panels.len(), 1);
    assert_eq!(spec.panels[0].expr_paths, ["panels[0].targets[0].expr"]);
    assert!(diagnostics.is_empty());
}
