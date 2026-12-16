//! Diagnostics import tests.

use super::*;

#[test]
fn v2_diagnostics_non_prometheus_query_variable_is_not_dynamic() {
    let mut json = valid_v2_resource();
    json["spec"]["variables"] = serde_json::json!([{
        "kind": "QueryVariable",
        "spec": {
            "name": "service",
            "current": {"text": "api", "value": "api"},
            "query": {"kind": "DataQuery", "group": "loki", "version": "v0", "spec": {"query": "label_values(service)"}}
        }
    }]);

    let dashboard = parse_grafana_dashboard(&json.to_string()).unwrap();

    assert_eq!(
        dashboard
            .spec
            .initial_values
            .get("service")
            .map(String::as_str),
        Some("api")
    );
    assert!(dashboard.spec.variables.classic.is_empty());
    assert_eq!(dashboard.diagnostics.len(), 1);
    assert_eq!(dashboard.diagnostics[0].code, "unsupported_datasource");
    assert_eq!(
        dashboard.diagnostics[0].path,
        "spec.variables[0].spec.query"
    );
}

#[test]
fn v2_diagnostics_unsupported_variable_kinds_are_skipped_with_native_paths() {
    let mut json = valid_v2_resource();
    json["spec"]["variables"] = serde_json::json!([
        {"kind": "AdhocVariable", "spec": {"name": "adhoc"}},
        {"kind": "FutureVariable", "spec": {"name": "future"}}
    ]);

    let dashboard = parse_grafana_dashboard(&json.to_string()).unwrap();

    assert!(dashboard.spec.initial_values.is_empty());
    assert!(dashboard.spec.variables.classic.is_empty());
    assert_eq!(dashboard.diagnostics.len(), 2);
    assert_eq!(dashboard.diagnostics[0].code, "unsupported_variable");
    assert_eq!(dashboard.diagnostics[0].path, "spec.variables[0]");
    assert_eq!(dashboard.diagnostics[1].code, "unsupported_variable");
    assert_eq!(dashboard.diagnostics[1].path, "spec.variables[1]");
}

#[test]
fn v2_diagnostics_unsupported_elements_are_skipped_before_deserialization() {
    for (kind, name) in [("LibraryPanel", "library-1"), ("FutureElement", "future-1")] {
        let mut json = valid_v2_resource();
        json["spec"]["elements"] = serde_json::json!({
            name: {"kind": kind, "spec": {"name": "not-a-panel"}}
        });
        json["spec"]["layout"]["spec"]["items"][0]["spec"]["element"]["name"] = name.into();

        let dashboard = parse_grafana_dashboard(&json.to_string()).unwrap();

        assert!(dashboard.spec.panels.is_empty());
        assert_eq!(dashboard.spec.skipped_panels, 1);
        assert_eq!(dashboard.diagnostics.len(), 1);
        assert_eq!(dashboard.diagnostics[0].code, "unsupported_element");
        assert_eq!(
            dashboard.diagnostics[0].path,
            format!("spec.elements[{name:?}]")
        );
        assert_eq!(
            dashboard.diagnostics[0]
                .message
                .contains("Share dashboard with another instance"),
            kind == "LibraryPanel",
            "{kind}: {}",
            dashboard.diagnostics[0].message
        );
    }
}

#[test]
fn v2_diagnostics_mixed_datasources_retain_prometheus_expressions() {
    let mut json = valid_v2_resource();
    json["spec"]["elements"]["panel-1"]["spec"]["data"]["spec"]["queries"] = serde_json::json!([
        {
            "kind": "PanelQuery",
            "spec": {
                "hidden": false,
                "refId": "A",
                "query": {"kind": "DataQuery", "group": "loki", "spec": {"expr": "{app=\"api\"}"}}
            }
        },
        {
            "kind": "PanelQuery",
            "spec": {
                "hidden": false,
                "refId": "B",
                "query": {"kind": "DataQuery", "group": "prometheus", "spec": {"expr": "up"}}
            }
        }
    ]);

    let dashboard = parse_grafana_dashboard(&json.to_string()).unwrap();

    assert_eq!(dashboard.spec.panels.len(), 1);
    assert_eq!(dashboard.spec.panels[0].exprs, ["up"]);
    assert_eq!(dashboard.diagnostics.len(), 1);
    assert_eq!(dashboard.diagnostics[0].code, "unsupported_datasource");
    assert_eq!(
        dashboard.diagnostics[0].path,
        "spec.elements[\"panel-1\"].spec.data.spec.queries[0].spec.query"
    );
}

#[test]
fn v2_all_unsupported_datasource_targets_increment_skipped_panels_once() {
    let mut json = valid_v2_resource();
    json["spec"]["elements"]["panel-1"]["spec"]["data"]["spec"]["queries"] = serde_json::json!([{
        "kind": "PanelQuery",
        "spec": {
            "hidden": false,
            "refId": "A",
            "query": {
                "kind": "DataQuery",
                "group": "loki",
                "spec": {"expr": "{app=\"api\"}"}
            }
        }
    }]);

    let dashboard = parse_grafana_dashboard(&json.to_string()).unwrap();

    assert!(dashboard.spec.panels.is_empty());
    assert_eq!(dashboard.spec.skipped_panels, 1);
    assert_eq!(dashboard.diagnostics.len(), 1);
    assert_eq!(dashboard.diagnostics[0].code, "unsupported_datasource");
    assert_eq!(
        dashboard.diagnostics[0].path,
        "spec.elements[\"panel-1\"].spec.data.spec.queries[0].spec.query"
    );
}

#[test]
fn v2_diagnostics_missing_visible_prometheus_expression() {
    let mut json = valid_v2_resource();
    json["spec"]["elements"]["panel-1"]["spec"]["data"]["spec"]["queries"] = serde_json::json!([{
        "kind": "PanelQuery",
        "spec": {
            "hidden": false,
            "refId": "A",
            "query": {"kind": "DataQuery", "group": "prometheus", "spec": {"expr": "  "}}
        }
    }]);

    let dashboard = parse_grafana_dashboard(&json.to_string()).unwrap();

    assert!(dashboard.spec.panels.is_empty());
    assert_eq!(dashboard.diagnostics.len(), 1);
    assert_eq!(dashboard.diagnostics[0].code, "missing_query_expression");
    assert_eq!(
        dashboard.diagnostics[0].path,
        "spec.elements[\"panel-1\"].spec.data.spec.queries[0].spec.query.spec.expr"
    );
}

#[test]
fn v2_diagnostics_transformations_use_the_native_path() {
    let mut json = valid_v2_resource();
    json["spec"]["elements"]["panel-1"]["spec"]["data"]["spec"]["transformations"] =
        serde_json::json!([{"kind": "reduce"}]);

    let dashboard = parse_grafana_dashboard(&json.to_string()).unwrap();

    assert_eq!(dashboard.diagnostics.len(), 1);
    assert_eq!(dashboard.diagnostics[0].code, "ignored_field");
    assert_eq!(
        dashboard.diagnostics[0].path,
        "spec.elements[\"panel-1\"].spec.data.spec.transformations"
    );
}

#[test]
fn v2_diagnostics_unsupported_viz_groups_increment_skipped_panels() {
    let mut json = valid_v2_resource();
    json["spec"]["elements"]["panel-1"]["spec"]["vizConfig"]["group"] =
        serde_json::json!("piechart");

    let dashboard = parse_grafana_dashboard(&json.to_string()).unwrap();

    assert!(dashboard.spec.panels.is_empty());
    assert_eq!(dashboard.spec.skipped_panels, 1);
    assert_eq!(dashboard.diagnostics.len(), 1);
    assert_eq!(dashboard.diagnostics[0].code, "skipped_panel");
    assert_eq!(dashboard.diagnostics[0].path, "spec.elements[\"panel-1\"]");
}

#[test]
fn v2_diagnostics_mappings_and_reduce_options_reuse_classic_messages() {
    let classic = parse_grafana_dashboard(
        r#"{
            "title": "Classic",
            "panels": [{
                "type": "timeseries",
                "title": "Panel",
                "targets": [{"expr": "up"}],
                "fieldConfig": {"defaults": {"mappings": [{"type": "value"}]}},
                "options": {"reduceOptions": {"calcs": ["lastNotNull"]}}
            }]
        }"#,
    )
    .unwrap();
    let mut json = valid_v2_resource();
    json["spec"]["elements"]["panel-1"]["spec"]["vizConfig"]["spec"]["fieldConfig"]["defaults"]["mappings"] =
        serde_json::json!([{"type": "value"}]);
    json["spec"]["elements"]["panel-1"]["spec"]["vizConfig"]["spec"]["options"]["reduceOptions"] =
        serde_json::json!({"calcs": ["lastNotNull"]});

    let dashboard = parse_grafana_dashboard(&json.to_string()).unwrap();

    assert_eq!(dashboard.diagnostics.len(), 2);
    assert_eq!(dashboard.diagnostics[0].code, "ignored_field");
    assert_eq!(
        dashboard.diagnostics[0].path,
        "spec.elements[\"panel-1\"].spec.vizConfig.spec.options.reduceOptions"
    );
    assert_eq!(
        dashboard.diagnostics[0].message,
        classic.diagnostics[0].message
    );
    assert_eq!(dashboard.diagnostics[1].code, "ignored_field");
    assert_eq!(
        dashboard.diagnostics[1].path,
        "spec.elements[\"panel-1\"].spec.vizConfig.spec.fieldConfig.defaults.mappings"
    );
    assert_eq!(
        dashboard.diagnostics[1].message,
        classic.diagnostics[1].message
    );
}

#[test]
fn v2_diagnostics_variable_analysis_uses_v2_expression_paths() {
    let mut json = valid_v2_resource();
    json["spec"]["variables"] = serde_json::json!([{
        "kind": "CustomVariable",
        "spec": {"name": "job", "current": {"text": "api", "value": "api"}}
    }]);
    json["spec"]["elements"]["panel-1"]["spec"]["data"]["spec"]["queries"] = serde_json::json!([{
        "kind": "PanelQuery",
        "spec": {
            "hidden": false,
            "refId": "A",
            "query": {
                "kind": "DataQuery",
                "group": "prometheus",
                "spec": {"expr": "up{job=~\"${job:regex}\", cluster=\"$cluster\"}"}
            }
        }
    }]);

    let dashboard = parse_grafana_dashboard(&json.to_string()).unwrap();
    let diagnostics = variable_diagnostics(&dashboard);

    assert_eq!(diagnostics.len(), 2);
    assert!(diagnostics.iter().all(|diagnostic| {
        diagnostic.path
            == "spec.elements[\"panel-1\"].spec.data.spec.queries[0].spec.query.spec.expr"
    }));
    assert!(
        diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code == "unsupported_variable_modifier")
    );
    assert!(
        diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code == "unresolved_variable")
    );
}

#[test]
fn test_import_diagnostics_report_skipped_panel_type() {
    let json = r#"{
        "title": "Skipped",
        "panels": [
            { "type": "text", "title": "Notes" }
        ]
    }"#;
    let path = std::env::temp_dir().join("grafatui-skipped-panel-diagnostics.json");
    std::fs::write(&path, json).unwrap();

    let dashboard = load_grafana_dashboard(&path).unwrap();
    std::fs::remove_file(path).unwrap();

    assert_eq!(dashboard.spec.skipped_panels, 1);
    assert_eq!(dashboard.diagnostics.len(), 1);
    assert_eq!(dashboard.diagnostics[0].code, "skipped_panel");
    assert_eq!(dashboard.diagnostics[0].path, "panels[0]");
    assert!(
        dashboard.diagnostics[0]
            .message
            .contains("unsupported panel type `text`")
    );
    assert!(dashboard.diagnostics[0].message.contains("Notes"));
}

#[test]
fn test_import_diagnostics_report_unsupported_mapping_and_reduce_options() {
    let json = r#"{
        "title": "Ignored Fields",
        "panels": [
            {
                "type": "stat",
                "title": "CPU",
                "targets": [
                    { "expr": "up" }
                ],
                "fieldConfig": {
                    "defaults": {
                        "mappings": [
                            { "type": "range", "options": { "from": "invalid", "to": 1, "result": { "text": "Down" } } }
                        ]
                    }
                },
                "options": {
                    "reduceOptions": {
                        "calcs": ["median"]
                    }
                }
            }
        ]
    }"#;
    let path = std::env::temp_dir().join("grafatui-ignored-fields-diagnostics.json");
    std::fs::write(&path, json).unwrap();

    let dashboard = load_grafana_dashboard(&path).unwrap();
    std::fs::remove_file(path).unwrap();

    let diagnostics: Vec<_> = dashboard
        .diagnostics
        .iter()
        .map(|diagnostic| (diagnostic.code.as_str(), diagnostic.path.as_str()))
        .collect();

    assert!(diagnostics.contains(&("ignored_field", "panels[0].fieldConfig.defaults.mappings")));
    assert!(diagnostics.contains(&("ignored_field", "panels[0].options.reduceOptions")));
}

#[test]
fn test_hidden_targets_are_not_imported_or_warned() {
    let json = r#"{
        "title": "Hidden Targets",
        "panels": [
            {
                "type": "timeseries",
                "title": "CPU",
                "targets": [
                    { "expr": "helper_query", "hide": true },
                    { "expr": "visible_query" }
                ]
            }
        ]
    }"#;
    let path = std::env::temp_dir().join("grafatui-hidden-targets-test.json");
    std::fs::write(&path, json).unwrap();

    let dashboard = load_grafana_dashboard(&path).unwrap();
    std::fs::remove_file(path).unwrap();

    assert_eq!(dashboard.spec.panels.len(), 1);
    assert_eq!(dashboard.spec.panels[0].exprs, vec!["visible_query"]);
    assert_eq!(
        dashboard.spec.panels[0].expr_paths,
        vec!["panels[0].targets[1].expr"]
    );
    assert!(
        dashboard
            .diagnostics
            .iter()
            .all(|diagnostic| diagnostic.path != "panels[0].targets[0].hide")
    );
}

#[test]
fn test_import_diagnostics_preserve_nested_row_paths() {
    let json = r#"{
        "title": "Rows",
        "panels": [
            {
                "type": "row",
                "title": "Group",
                "panels": [
                    { "type": "piechart", "title": "Pie" }
                ]
            }
        ]
    }"#;
    let path = std::env::temp_dir().join("grafatui-nested-row-diagnostics.json");
    std::fs::write(&path, json).unwrap();

    let dashboard = load_grafana_dashboard(&path).unwrap();
    std::fs::remove_file(path).unwrap();

    assert_eq!(dashboard.diagnostics[0].code, "skipped_panel");
    assert_eq!(dashboard.diagnostics[0].path, "panels[0].panels[0]");
}

#[test]
fn test_variable_diagnostics_report_modifiers_and_unresolved_variables() {
    let json = r#"{
        "title": "Variables",
        "templating": {
            "list": [
                { "name": "job", "current": { "text": "node", "value": "node" } },
                { "name": "instance", "current": { "text": "server", "value": "server" } },
                {
                    "name": "query_var",
                    "type": "query",
                    "query": "label_values(up{job=\"$job\"}, instance)",
                    "current": { "text": "server", "value": "server" }
                }
            ]
        },
        "panels": [
            {
                "type": "timeseries",
                "title": "CPU",
                "targets": [
                    { "expr": "up{job=\"$job\", instance=\"${instance}\"}" },
                    { "expr": "up{job=~\"${job:regex}\", cluster=\"$cluster\", interval=\"$__interval\", range=\"$__range_s\"}" }
                ]
            }
        ]
    }"#;
    let path = std::env::temp_dir().join("grafatui-variable-diagnostics.json");
    std::fs::write(&path, json).unwrap();

    let dashboard = load_grafana_dashboard(&path).unwrap();
    std::fs::remove_file(path).unwrap();

    let diagnostics = variable_diagnostics(&dashboard);
    assert_eq!(diagnostics.len(), 2);
    assert!(diagnostics.iter().any(|diagnostic| {
        diagnostic.code == "unsupported_variable_modifier"
            && diagnostic.path == "panels[0].targets[1].expr"
            && diagnostic.message.contains("${job:regex}")
    }));
    assert!(diagnostics.iter().any(|diagnostic| {
        diagnostic.code == "unresolved_variable"
            && diagnostic.path == "panels[0].targets[1].expr"
            && diagnostic.message.contains("$cluster")
    }));
}
