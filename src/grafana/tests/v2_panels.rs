//! V2 panels import tests.

use super::*;

/// Applies a named malformation to `v2_compatibility.json`'s only panel.
fn v2_compatibility_with_panel_case(case: &str) -> serde_json::Value {
    let mut json: serde_json::Value = serde_json::from_str(include_str!(
        "../../../tests/fixtures/grafana/v2_compatibility.json"
    ))
    .unwrap();
    let panel = &mut json["spec"]["elements"]["panel-1"]["spec"];
    match case {
        "missing_title" => {
            panel.as_object_mut().unwrap().remove("title");
        }
        "wrong_title_type" => panel["title"] = serde_json::json!(1),
        "missing_transformations" => {
            panel["data"]["spec"]
                .as_object_mut()
                .unwrap()
                .remove("transformations");
        }
        "wrong_transformations_type" => {
            panel["data"]["spec"]["transformations"] = serde_json::json!({})
        }
        "missing_hidden" => {
            panel["data"]["spec"]["queries"][0]["spec"]
                .as_object_mut()
                .unwrap()
                .remove("hidden");
        }
        "wrong_hidden_type" => {
            panel["data"]["spec"]["queries"][0]["spec"]["hidden"] = serde_json::json!("false")
        }
        "missing_data_query_group" => {
            panel["data"]["spec"]["queries"][0]["spec"]["query"]
                .as_object_mut()
                .unwrap()
                .remove("group");
        }
        "wrong_data_query_group_type" => {
            panel["data"]["spec"]["queries"][0]["spec"]["query"]["group"] = serde_json::json!(1)
        }
        "missing_data_query_spec" => {
            panel["data"]["spec"]["queries"][0]["spec"]["query"]
                .as_object_mut()
                .unwrap()
                .remove("spec");
        }
        "wrong_data_query_spec_type" => {
            panel["data"]["spec"]["queries"][0]["spec"]["query"]["spec"] = serde_json::json!([])
        }
        "missing_viz_group" => {
            panel["vizConfig"].as_object_mut().unwrap().remove("group");
        }
        "wrong_viz_group_type" => panel["vizConfig"]["group"] = serde_json::json!(1),
        "missing_viz_spec" => {
            panel["vizConfig"].as_object_mut().unwrap().remove("spec");
        }
        "wrong_viz_spec_type" => panel["vizConfig"]["spec"] = serde_json::json!([]),
        "missing_field_config" => {
            panel["vizConfig"]["spec"]
                .as_object_mut()
                .unwrap()
                .remove("fieldConfig");
        }
        "wrong_field_config_type" => {
            panel["vizConfig"]["spec"]["fieldConfig"] = serde_json::json!([])
        }
        "missing_defaults" => {
            panel["vizConfig"]["spec"]["fieldConfig"]
                .as_object_mut()
                .unwrap()
                .remove("defaults");
        }
        "wrong_defaults_type" => {
            panel["vizConfig"]["spec"]["fieldConfig"]["defaults"] = serde_json::json!([])
        }
        "missing_options" => {
            panel["vizConfig"]["spec"]
                .as_object_mut()
                .unwrap()
                .remove("options");
        }
        "wrong_options_type" => panel["vizConfig"]["spec"]["options"] = serde_json::json!([]),
        _ => unreachable!(),
    }
    json
}

#[test]
fn rejects_invalid_v2_nested_kinds() {
    let cases = [
        (
            "data",
            "spec.elements[\"panel-1\"].spec.data.kind",
            "NotQueryGroup",
        ),
        (
            "query",
            "spec.elements[\"panel-1\"].spec.data.spec.queries[0].kind",
            "NotPanelQuery",
        ),
        (
            "data_query",
            "spec.elements[\"panel-1\"].spec.data.spec.queries[0].spec.query.kind",
            "NotDataQuery",
        ),
        (
            "viz",
            "spec.elements[\"panel-1\"].spec.vizConfig.kind",
            "NotVizConfig",
        ),
    ];

    for (case, expected_path, replacement) in cases {
        let mut value: serde_json::Value = serde_json::from_str(include_str!(
            "../../../tests/fixtures/grafana/v2_compatibility.json"
        ))
        .unwrap();
        match case {
            "data" => {
                value["spec"]["elements"]["panel-1"]["spec"]["data"]["kind"] = replacement.into()
            }
            "query" => {
                value["spec"]["elements"]["panel-1"]["spec"]["data"]["spec"]["queries"][0]["kind"] =
                    replacement.into()
            }
            "data_query" => {
                value["spec"]["elements"]["panel-1"]["spec"]["data"]["spec"]["queries"][0]["spec"]
                    ["query"]["kind"] = replacement.into()
            }
            "viz" => {
                value["spec"]["elements"]["panel-1"]["spec"]["vizConfig"]["kind"] =
                    replacement.into()
            }
            _ => unreachable!(),
        }
        let error = parse_grafana_dashboard(&value.to_string())
            .unwrap_err()
            .to_string();
        assert!(error.contains(replacement));
        assert!(error.contains(expected_path));
    }
}

#[test]
fn rejects_malformed_required_v2_panel_fields_at_native_paths() {
    let cases = [
        ("wrong_title_type", "spec.elements[\"panel-1\"].spec.title"),
        (
            "wrong_transformations_type",
            "spec.elements[\"panel-1\"].spec.data.spec.transformations",
        ),
        (
            "wrong_hidden_type",
            "spec.elements[\"panel-1\"].spec.data.spec.queries[0].spec.hidden",
        ),
        (
            "missing_data_query_group",
            "spec.elements[\"panel-1\"].spec.data.spec.queries[0].spec.query.group",
        ),
        (
            "wrong_data_query_group_type",
            "spec.elements[\"panel-1\"].spec.data.spec.queries[0].spec.query.group",
        ),
        (
            "wrong_data_query_spec_type",
            "spec.elements[\"panel-1\"].spec.data.spec.queries[0].spec.query.spec",
        ),
        (
            "missing_viz_group",
            "spec.elements[\"panel-1\"].spec.vizConfig.group",
        ),
        (
            "wrong_viz_group_type",
            "spec.elements[\"panel-1\"].spec.vizConfig.group",
        ),
        (
            "wrong_viz_spec_type",
            "spec.elements[\"panel-1\"].spec.vizConfig.spec",
        ),
        (
            "wrong_field_config_type",
            "spec.elements[\"panel-1\"].spec.vizConfig.spec.fieldConfig",
        ),
        (
            "wrong_defaults_type",
            "spec.elements[\"panel-1\"].spec.vizConfig.spec.fieldConfig.defaults",
        ),
        (
            "wrong_options_type",
            "spec.elements[\"panel-1\"].spec.vizConfig.spec.options",
        ),
    ];

    for (case, expected_path) in cases {
        let json = v2_compatibility_with_panel_case(case);
        let error = parse_grafana_dashboard(&json.to_string())
            .expect_err(case)
            .to_string();
        assert!(
            error.contains(expected_path),
            "{case}: expected `{expected_path}` in `{error}`"
        );
    }
}

#[test]
fn v2_panels_default_fields_that_real_exports_omit() {
    for case in [
        "missing_title",
        "missing_transformations",
        "missing_hidden",
        "missing_data_query_spec",
        "missing_viz_spec",
        "missing_field_config",
        "missing_defaults",
        "missing_options",
    ] {
        let json = v2_compatibility_with_panel_case(case);
        let dashboard = parse_grafana_dashboard(&json.to_string())
            .unwrap_or_else(|error| panic!("{case}: {error:#}"));
        assert_eq!(visible_indices(&dashboard.spec.layout).len(), 1, "{case}");
    }
}

#[test]
fn v2_panels_accept_absent_or_null_id_and_links() {
    for (field, value) in [
        ("id", None),
        ("id", Some(serde_json::Value::Null)),
        ("links", None),
        ("links", Some(serde_json::Value::Null)),
    ] {
        let mut json: serde_json::Value = serde_json::from_str(include_str!(
            "../../../tests/fixtures/grafana/v2_compatibility.json"
        ))
        .unwrap();
        let panel = json["spec"]["elements"]["panel-1"]["spec"]
            .as_object_mut()
            .unwrap();
        match value {
            Some(value) => {
                panel.insert(field.to_string(), value);
            }
            None => {
                panel.remove(field);
            }
        }
        parse_grafana_dashboard(&json.to_string())
            .unwrap_or_else(|error| panic!("{field}: {error:#}"));
    }
}

#[test]
fn rejects_malformed_v2_panel_id_and_links_at_native_paths() {
    for (case, expected_path) in [
        ("wrong_id_type", "spec.elements[\"panel-1\"].spec.id"),
        ("wrong_links_type", "spec.elements[\"panel-1\"].spec.links"),
    ] {
        let mut json: serde_json::Value = serde_json::from_str(include_str!(
            "../../../tests/fixtures/grafana/v2_compatibility.json"
        ))
        .unwrap();
        let panel = &mut json["spec"]["elements"]["panel-1"]["spec"];
        match case {
            "wrong_id_type" => panel["id"] = serde_json::json!("1"),
            "wrong_links_type" => panel["links"] = serde_json::json!({}),
            _ => unreachable!(),
        }

        let error = parse_grafana_dashboard(&json.to_string())
            .expect_err(case)
            .to_string();
        assert!(
            error.contains(expected_path),
            "{case}: expected `{expected_path}` in `{error}`"
        );
    }
}

#[test]
fn v2_prometheus_compatible_datasource_groups_import_as_prometheus() {
    for group in [
        "grafana-amazonprometheus-datasource",
        "grafana-azureprometheus-datasource",
    ] {
        let mut json = valid_v2_resource();
        make_v2_panel_importable(&mut json);
        let query = &mut json["spec"]["elements"]["panel-1"]["spec"]["data"]["spec"]["queries"][0];
        query["spec"]["query"]["group"] = group.into();

        let dashboard = parse_grafana_dashboard(&json.to_string()).unwrap();

        assert_eq!(dashboard.spec.panels.len(), 1, "{group}");
        assert!(dashboard.diagnostics.is_empty(), "{group}");
    }
}

/// `v2_grafana13_export.json` is a dashboard authored through Grafana 13.2.3's
/// `dashboard.grafana.app/v2` API and read back unchanged apart from dropping
/// `status`, so it carries the server's real serialization: unset slices are
/// `null`, `vizConfig.version` is empty, and the query-less text panel's query
/// group has an empty `kind`.
#[test]
fn v2_grafana13_export_imports_server_serialized_nulls() {
    let dashboard = parse_grafana_dashboard(include_str!(
        "../../../tests/fixtures/grafana/v2_grafana13_export.json"
    ))
    .unwrap();

    assert_eq!(dashboard.spec.title, "Grafatui native V2");
    assert_eq!(dashboard.spec.refresh_rate_ms, Some(30_000));
    let titles: Vec<_> = dashboard
        .spec
        .panels
        .iter()
        .map(|q| q.title.as_str())
        .collect();
    assert_eq!(titles, ["Scrape duration", "Targets up"]);
    assert_eq!(
        dashboard.spec.panels[1].query_modes,
        [crate::dashboard::panel::QueryMode::Instant]
    );
    assert_eq!(
        dashboard.spec.initial_values.get("job").map(String::as_str),
        Some("prometheus")
    );
    assert_eq!(
        dashboard
            .spec
            .initial_values
            .get("quantile")
            .map(String::as_str),
        Some("0.9")
    );
    assert_eq!(dashboard.spec.variables.classic.len(), 1);
    assert_eq!(dashboard.spec.skipped_panels, 1);
    assert_eq!(dashboard.diagnostics.len(), 1);
    assert_eq!(dashboard.diagnostics[0].code, "skipped_panel");
    assert_eq!(dashboard.diagnostics[0].path, "spec.elements[\"panel-3\"]");
}

/// `v2_grafana13_external_export.json` applies Grafana's "Share dashboard with
/// another instance" rules to the export above: query datasources are replaced
/// by export labels and query variable selections are cleared.
#[test]
fn v2_grafana13_external_export_resolves_variables_dynamically() {
    let dashboard = parse_grafana_dashboard(include_str!(
        "../../../tests/fixtures/grafana/v2_grafana13_external_export.json"
    ))
    .unwrap();

    assert_eq!(dashboard.spec.panels.len(), 2);
    assert!(!dashboard.spec.initial_values.contains_key("job"));
    assert_eq!(
        dashboard
            .spec
            .initial_values
            .get("quantile")
            .map(String::as_str),
        Some("0.9")
    );
    assert_eq!(dashboard.spec.variables.classic.len(), 1);
    assert_eq!(dashboard.spec.variables.classic[0].name, "job");
    assert_eq!(
        dashboard.spec.variables.classic[0].query,
        "label_values(up, job)"
    );
    assert_eq!(dashboard.diagnostics.len(), 1);
}

#[test]
fn v2_query_options_set_panel_resolution() {
    let mut json = valid_v2_resource();
    make_v2_panel_importable(&mut json);
    let data = &mut json["spec"]["elements"]["panel-1"]["spec"]["data"]["spec"];
    data["queryOptions"] = serde_json::json!({"interval": "2m", "maxDataPoints": 500});
    data["queries"][0]["spec"]["query"]["spec"]["interval"] = serde_json::json!("1m");

    let dashboard = parse_grafana_dashboard(&json.to_string()).unwrap();

    let resolution = &dashboard.spec.panels[0].resolution;
    assert_eq!(resolution.min_interval.as_deref(), Some("2m"));
    assert_eq!(resolution.max_data_points, Some(500));
    assert_eq!(resolution.target_min_intervals, [Some("1m".to_string())]);
}

#[test]
fn v2_null_query_options_are_empty() {
    let mut json = valid_v2_resource();
    make_v2_panel_importable(&mut json);
    json["spec"]["elements"]["panel-1"]["spec"]["data"]["spec"]["queryOptions"] =
        serde_json::Value::Null;

    let dashboard = parse_grafana_dashboard(&json.to_string()).unwrap();

    assert_eq!(
        dashboard.spec.panels[0].resolution,
        crate::dashboard::panel::QueryResolution {
            target_min_intervals: vec![None],
            ..Default::default()
        }
    );
}
