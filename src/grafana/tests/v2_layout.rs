//! V2 layout import tests.

use super::*;

#[test]
fn v2_fixed_grid_panel_matches_classic_semantics() {
    let classic = parse_grafana_dashboard(include_str!(
        "../../../tests/fixtures/grafana/classic_compatibility.json"
    ))
    .unwrap();
    let v2 = parse_grafana_dashboard(include_str!(
        "../../../tests/fixtures/grafana/v2_compatibility.json"
    ))
    .unwrap();

    assert_eq!(v2.spec.title, classic.spec.title);
    assert_eq!(v2.spec.refresh_rate_ms, classic.spec.refresh_rate_ms);
    assert_eq!(v2.spec.initial_values, classic.spec.initial_values);
    assert_eq!(v2.spec.variables.classic.len(), 1);
    assert_eq!(
        v2.spec.variables.classic[0].name,
        classic.spec.variables.classic[0].name
    );
    assert_eq!(
        v2.spec.variables.classic[0].query,
        classic.spec.variables.classic[0].query
    );
    assert_eq!(
        v2.spec.variables.classic[0].regex,
        classic.spec.variables.classic[0].regex
    );
    assert_eq!(
        v2.spec.variables.classic[0].query_path,
        "spec.variables[0].spec.query.spec.query"
    );
    assert_eq!(v2.spec.panels.len(), 1);
    let (actual, expected) = (&v2.spec.panels[0], &classic.spec.panels[0]);
    assert_eq!(actual.title, expected.title);
    assert_eq!(actual.exprs, expected.exprs);
    assert_eq!(actual.legends, expected.legends);
    assert_eq!(actual.query_modes, expected.query_modes);
    assert_eq!(actual.panel_type, expected.panel_type);
    assert_eq!(actual.display, expected.display);
    assert_eq!(actual.options, expected.options);
    let (actual_thresholds, expected_thresholds) = (
        actual.thresholds.as_ref().unwrap(),
        expected.thresholds.as_ref().unwrap(),
    );
    assert_eq!(actual_thresholds.mode, expected_thresholds.mode);
    assert_eq!(actual_thresholds.style, expected_thresholds.style);
    assert_eq!(
        actual_thresholds.steps.len(),
        expected_thresholds.steps.len()
    );
    for (actual_step, expected_step) in actual_thresholds
        .steps
        .iter()
        .zip(&expected_thresholds.steps)
    {
        assert_eq!(actual_step.value, expected_step.value);
        assert_eq!(actual_step.color, expected_step.color);
    }
    assert_eq!((actual.min, actual.max), (expected.min, expected.max));
    assert_eq!(actual.autogrid, expected.autogrid);
    assert_eq!(
        actual.grid.map(|grid| (grid.x, grid.y, grid.w, grid.h)),
        expected.grid.map(|grid| (grid.x, grid.y, grid.w, grid.h))
    );
    assert_eq!(
        actual.expr_paths,
        ["spec.elements[\"panel-1\"].spec.data.spec.queries[1].spec.query.spec.expr"]
    );
}

#[test]
fn v2_tabs_preserves_empty_tab_and_first_selection() {
    let value = minimal_v2_with_layout(serde_json::json!({
        "kind": "TabsLayout",
        "spec": {"tabs": [{
            "kind": "TabsLayoutTab",
            "spec": {
                "title": "Empty",
                "layout": {"kind": "GridLayout", "spec": {"items": []}}
            }
        }]}
    }));

    let imported = parse_grafana_dashboard(&value.to_string()).unwrap();
    let model = dashboard_model(&imported);
    let group = model.tabs(crate::dashboard::TabGroupId(0)).unwrap();
    assert_eq!(group.active, Some(0));
    assert_eq!(group.tabs[0].title, "Empty");
    assert!(group.tabs[0].children.is_empty());
}

#[test]
fn v2_tabs_fixture_imports_inactive_and_nested_panels() {
    let dashboard = parse_grafana_dashboard(include_str!(
        "../../../tests/fixtures/grafana/v2_tabs_layout.json"
    ))
    .unwrap();

    assert_eq!(dashboard.spec.panels.len(), 2);
    assert_eq!(visible_indices(&dashboard.spec.layout), vec![0]);
    let mut model = dashboard_model(&dashboard);
    model.set_active_tab(crate::dashboard::TabGroupId(0), 1);
    assert_eq!(visible_indices(model.layout()), vec![1]);
    assert!(model.tabs(crate::dashboard::TabGroupId(1)).is_some());
}

#[test]
fn v2_tabs_reject_deferred_semantics_at_native_paths() {
    for (field, value) in [
        ("repeat", serde_json::json!({"value": "job"})),
        (
            "conditionalRendering",
            serde_json::json!({"kind": "ConditionalRenderingGroup"}),
        ),
        ("variables", serde_json::json!([{"kind": "TextVariable"}])),
    ] {
        let mut spec = serde_json::json!({
            "title": "Tab",
            "layout": {"kind": "GridLayout", "spec": {"items": []}}
        });
        spec[field] = value;
        let dashboard = minimal_v2_with_layout(serde_json::json!({
            "kind": "TabsLayout",
            "spec": {"tabs": [{"kind": "TabsLayoutTab", "spec": spec}]}
        }));
        let error = parse_grafana_dashboard(&dashboard.to_string())
            .unwrap_err()
            .to_string();
        assert!(
            error.contains(&format!("spec.layout.spec.tabs[0].spec.{field}")),
            "unexpected error for {field}: {error}"
        );
    }
}

#[test]
fn v2_rows_import_expanded_collapsed_and_nested_content() {
    let dashboard = parse_grafana_dashboard(include_str!(
        "../../../tests/fixtures/grafana/v2_rows_layout.json"
    ))
    .unwrap();

    assert_eq!(dashboard.spec.panels.len(), 3);
    assert_eq!(visible_indices(&dashboard.spec.layout), vec![0]);
}

#[test]
fn v2_rows_hidden_header_is_transparent_even_when_collapsed() {
    let mut json = valid_v2_resource();
    make_v2_panel_importable(&mut json);
    let grid = json["spec"]["layout"].clone();
    json["spec"]["layout"] = serde_json::json!({
        "kind": "RowsLayout",
        "spec": {"rows": [{
            "kind": "RowsLayoutRow",
            "spec": {
                "title": "Hidden",
                "collapse": true,
                "hideHeader": true,
                "layout": grid
            }
        }]}
    });

    let dashboard = parse_grafana_dashboard(&json.to_string()).unwrap();

    assert_eq!(dashboard.spec.panels.len(), 1);
    assert_eq!(visible_indices(&dashboard.spec.layout), vec![0]);
    assert_eq!(dashboard_model(&dashboard).visible_items().len(), 1);
}

#[test]
fn v2_rows_reject_deferred_semantics_at_native_paths() {
    for (field, value) in [
        (
            "repeat",
            serde_json::json!({"mode": "variable", "value": "job"}),
        ),
        (
            "conditionalRendering",
            serde_json::json!({"kind": "ConditionalRenderingGroup", "spec": {}}),
        ),
    ] {
        let error = parse_grafana_dashboard(&v2_row_resource_with_field(field, value).to_string())
            .unwrap_err()
            .to_string();
        assert!(
            error.contains(&format!("spec.layout.spec.rows[0].spec.{field}")),
            "unexpected error for {field}: {error}"
        );
    }
}

#[test]
fn v2_rows_default_absent_title_to_empty_string() {
    let mut json = valid_v2_resource();
    let grid = json["spec"]["layout"].clone();
    json["spec"]["layout"] = serde_json::json!({
        "kind": "RowsLayout",
        "spec": {"rows": [{
            "kind": "RowsLayoutRow",
            "spec": {"layout": grid}
        }]}
    });

    let dashboard = parse_grafana_dashboard(&json.to_string()).unwrap();

    assert_eq!(
        dashboard_model(&dashboard)
            .row(crate::dashboard::RowId(0))
            .unwrap()
            .title,
        ""
    );
}

#[test]
fn v2_rows_default_absent_collapse_and_hide_header_to_false() {
    let mut json = valid_v2_resource();
    make_v2_panel_importable(&mut json);
    let grid = json["spec"]["layout"].clone();
    json["spec"]["layout"] = serde_json::json!({
        "kind": "RowsLayout",
        "spec": {"rows": [{
            "kind": "RowsLayoutRow",
            "spec": {"title": "Defaults", "layout": grid}
        }]}
    });

    let dashboard = parse_grafana_dashboard(&json.to_string()).unwrap();
    let model = dashboard_model(&dashboard);
    let row = model.row(crate::dashboard::RowId(0)).unwrap();

    assert!(!row.collapsed);
    assert!(!row.hidden_header);
    assert_eq!(visible_indices(&dashboard.spec.layout), vec![0]);
    assert_eq!(
        model
            .visible_items()
            .into_iter()
            .map(|item| item.id)
            .collect::<Vec<_>>(),
        vec![
            crate::dashboard::DashboardItemId::Row(crate::dashboard::RowId(0)),
            crate::dashboard::DashboardItemId::panel(0),
        ]
    );
}

#[test]
fn v2_rows_accept_empty_deferred_fields() {
    for (field, value) in [
        ("variables", serde_json::json!([])),
        ("variables", serde_json::Value::Null),
        ("fillScreen", serde_json::json!(false)),
        ("fillScreen", serde_json::json!(true)),
        ("title", serde_json::Value::Null),
    ] {
        let dashboard =
            parse_grafana_dashboard(&v2_row_resource_with_field(field, value).to_string()).unwrap();
        assert!(visible_indices(&dashboard.spec.layout).is_empty());
    }
}

#[test]
fn v2_rows_reject_malformed_rows_at_native_paths() {
    let cases = [
        (
            serde_json::json!({"kind": "RowsLayout", "spec": {"rows": {}}}),
            "spec.layout.spec.rows",
        ),
        (
            serde_json::json!({"kind": "RowsLayout", "spec": {"rows": [null]}}),
            "spec.layout.spec.rows[0]",
        ),
        (
            serde_json::json!({"kind": "RowsLayout", "spec": {"rows": [{"kind": "GridLayoutItem", "spec": {}}]}}),
            "spec.layout.spec.rows[0].kind",
        ),
        (
            serde_json::json!({"kind": "RowsLayout", "spec": {"rows": [{"kind": "RowsLayoutRow", "spec": []}]}}),
            "spec.layout.spec.rows[0].spec",
        ),
        (
            serde_json::json!({"kind": "RowsLayout", "spec": {"rows": [{"kind": "RowsLayoutRow", "spec": {"title": 7, "layout": {"kind": "GridLayout", "spec": {"items": []}}}}]}}),
            "spec.layout.spec.rows[0].spec.title",
        ),
        (
            serde_json::json!({"kind": "RowsLayout", "spec": {"rows": [{"kind": "RowsLayoutRow", "spec": {"title": "Row", "layout": []}}]}}),
            "spec.layout.spec.rows[0].spec.layout",
        ),
    ];

    for (layout, expected_path) in cases {
        let json = minimal_v2_with_layout(layout);
        let error = parse_grafana_dashboard(&json.to_string())
            .unwrap_err()
            .to_string();
        assert!(
            error.contains(expected_path),
            "expected {expected_path}, got {error}"
        );
    }
}

#[test]
fn v2_layout_structural_containers_remain_required() {
    let mut cases = Vec::new();

    for value in [None, Some(serde_json::Value::Null)] {
        let mut json = valid_v2_resource();
        match value {
            Some(value) => json["spec"]["elements"] = value,
            None => {
                json["spec"].as_object_mut().unwrap().remove("elements");
            }
        }
        cases.push((json, "spec.elements"));
    }

    for (kind, field, path) in [
        ("GridLayout", "items", "spec.layout.spec.items"),
        ("RowsLayout", "rows", "spec.layout.spec.rows"),
        ("TabsLayout", "tabs", "spec.layout.spec.tabs"),
    ] {
        for value in [None, Some(serde_json::Value::Null)] {
            let mut spec = serde_json::Map::new();
            if let Some(value) = value {
                spec.insert(field.to_string(), value);
            }
            cases.push((
                minimal_v2_with_layout(serde_json::json!({
                    "kind": kind,
                    "spec": spec,
                })),
                path,
            ));
        }
    }

    for (json, expected_path) in cases {
        let error = parse_grafana_dashboard(&json.to_string())
            .expect_err(expected_path)
            .to_string();
        assert!(
            error.contains(expected_path),
            "expected {expected_path}, got {error}"
        );
    }
}

#[test]
fn v2_rows_reject_non_boolean_options_at_native_paths() {
    for field in ["collapse", "hideHeader", "fillScreen"] {
        let error = parse_grafana_dashboard(
            &v2_row_resource_with_field(field, serde_json::json!("false")).to_string(),
        )
        .unwrap_err()
        .to_string();
        assert!(
            error.contains(&format!("spec.layout.spec.rows[0].spec.{field}")),
            "unexpected error for {field}: {error}"
        );
    }
}

#[test]
fn v2_rows_reject_nested_unsupported_layouts_at_native_paths() {
    let json = v2_row_resource_with_field(
        "layout",
        serde_json::json!({"kind": "FutureLayout", "spec": {}}),
    );
    let error = parse_grafana_dashboard(&json.to_string())
        .unwrap_err()
        .to_string();
    assert!(error.contains("FutureLayout"));
    assert!(
        error.contains("spec.layout.spec.rows[0].spec.layout.kind"),
        "unexpected error: {error}"
    );
}

#[test]
fn rejects_v2_grid_item_repeat_presence() {
    let mut json = valid_v2_resource();
    json["spec"]["layout"]["spec"]["items"][0]["spec"]["repeat"] = serde_json::Value::Null;
    assert!(
        parse_grafana_dashboard(&json.to_string())
            .unwrap_err()
            .to_string()
            .contains("spec.layout.spec.items[0].spec.repeat")
    );
}

#[test]
fn rejects_wrong_v2_grid_item_kind() {
    let mut json = valid_v2_resource();
    json["spec"]["layout"]["spec"]["items"][0]["kind"] = serde_json::json!("RowsLayoutItem");
    assert!(
        parse_grafana_dashboard(&json.to_string())
            .unwrap_err()
            .to_string()
            .contains("spec.layout.spec.items[0].kind")
    );
}

#[test]
fn rejects_wrong_v2_element_reference_kind() {
    let mut json = valid_v2_resource();
    json["spec"]["layout"]["spec"]["items"][0]["spec"]["element"]["kind"] =
        serde_json::json!("Panel");
    assert!(
        parse_grafana_dashboard(&json.to_string())
            .unwrap_err()
            .to_string()
            .contains("spec.layout.spec.items[0].spec.element.kind")
    );
}

#[test]
fn rejects_invalid_v2_grid_coordinate() {
    for value in [
        None,
        Some(serde_json::json!("0")),
        Some(serde_json::json!(2147483648_u64)),
    ] {
        let mut json = valid_v2_resource();
        if let Some(value) = value {
            json["spec"]["layout"]["spec"]["items"][0]["spec"]["x"] = value;
        } else {
            json["spec"]["layout"]["spec"]["items"][0]["spec"]
                .as_object_mut()
                .unwrap()
                .remove("x");
        }
        assert!(
            parse_grafana_dashboard(&json.to_string())
                .unwrap_err()
                .to_string()
                .contains("spec.layout.spec.items[0].spec.x")
        );
    }
}

#[test]
fn rejects_missing_v2_element_name() {
    let mut json = valid_v2_resource();
    json["spec"]["layout"]["spec"]["items"][0]["spec"]["element"]
        .as_object_mut()
        .unwrap()
        .remove("name");
    assert!(
        parse_grafana_dashboard(&json.to_string())
            .unwrap_err()
            .to_string()
            .contains("spec.layout.spec.items[0].spec.element.name")
    );
}

#[test]
fn rejects_unresolved_v2_element_name() {
    let mut json = valid_v2_resource();
    json["spec"]["layout"]["spec"]["items"][0]["spec"]["element"]["name"] =
        serde_json::json!("absent");
    assert!(
        parse_grafana_dashboard(&json.to_string())
            .unwrap_err()
            .to_string()
            .contains("spec.layout.spec.items[0].spec.element.name")
    );
}
