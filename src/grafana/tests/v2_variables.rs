//! V2 variables import tests.

use super::*;

#[test]
fn v2_query_variable_falls_back_to_definition_with_its_native_path() {
    let mut json = valid_v2_resource();
    json["spec"]["variables"] = serde_json::json!([{
        "kind": "QueryVariable",
        "spec": {
            "name": "instance",
            "current": {"text": "node-1", "value": "node-1"},
            "query": {"kind": "DataQuery", "group": "prometheus", "version": "v0", "spec": {"query": "  "}},
            "definition": "  label_values(up, instance)  "
        }
    }]);

    let dashboard = parse_grafana_dashboard(&json.to_string()).unwrap();

    assert_eq!(
        dashboard
            .spec
            .initial_values
            .get("instance")
            .map(String::as_str),
        Some("node-1")
    );
    assert_eq!(dashboard.spec.variables.classic.len(), 1);
    assert_eq!(
        dashboard.spec.variables.classic[0].query,
        "label_values(up, instance)"
    );
    assert_eq!(
        dashboard.spec.variables.classic[0].query_path,
        "spec.variables[0].spec.definition"
    );
}

#[test]
fn v2_query_variables_import_refresh_modes() {
    let mut json = valid_v2_resource();
    let variable = |name: &str, refresh: &str| {
        serde_json::json!({
            "kind": "QueryVariable",
            "spec": {
                "name": name,
                "current": {"text": "api", "value": "api"},
                "refresh": refresh,
                "query": {
                    "kind": "DataQuery",
                    "group": "prometheus",
                    "version": "v0",
                    "spec": {"query": format!("label_values({name})")}
                }
            }
        })
    };
    json["spec"]["variables"] = serde_json::json!([
        variable("saved", "never"),
        variable("load", "onDashboardLoad"),
        variable("range", "onTimeRangeChanged"),
    ]);

    let dashboard = parse_grafana_dashboard(&json.to_string()).unwrap();
    let refreshes = dashboard
        .spec
        .variables
        .classic
        .iter()
        .map(|variable| (variable.name.as_str(), variable.refresh))
        .collect::<Vec<_>>();

    assert_eq!(
        refreshes,
        [
            ("load", crate::dashboard::VariableRefreshPolicy::OnLoad),
            (
                "range",
                crate::dashboard::VariableRefreshPolicy::OnTimeRangeChange
            ),
        ]
    );
    assert_eq!(
        dashboard
            .spec
            .initial_values
            .get("saved")
            .map(String::as_str),
        Some("api")
    );
    let saved = dashboard.spec.variables.declaration(0, "saved").unwrap();
    assert!(saved.query.is_none());
}

#[test]
fn rejects_malformed_v2_query_variable_wrappers_at_native_paths() {
    for (case, expected_path) in [
        ("missing_query", "spec.variables[0].spec.query"),
        ("wrong_query_type", "spec.variables[0].spec.query"),
        ("missing_kind", "spec.variables[0].spec.query.kind"),
        ("wrong_kind", "spec.variables[0].spec.query.kind"),
        ("wrong_kind_type", "spec.variables[0].spec.query.kind"),
        ("missing_group", "spec.variables[0].spec.query.group"),
        ("wrong_group_type", "spec.variables[0].spec.query.group"),
    ] {
        let mut json = valid_v2_resource();
        json["spec"]["variables"] = serde_json::json!([{
            "kind": "QueryVariable",
            "spec": {
                "name": "instance",
                "current": {"text": "node-1", "value": "node-1"},
                "query": {
                    "kind": "DataQuery",
                    "group": "prometheus",
                    "spec": {"query": "label_values(up, instance)"}
                },
                "definition": "label_values(up, instance)"
            }
        }]);

        let variable_spec = json["spec"]["variables"][0]["spec"]
            .as_object_mut()
            .unwrap();
        match case {
            "missing_query" => {
                variable_spec.remove("query");
            }
            "wrong_query_type" => {
                variable_spec.insert("query".into(), serde_json::json!([]));
            }
            "missing_kind" => {
                variable_spec["query"]
                    .as_object_mut()
                    .unwrap()
                    .remove("kind");
            }
            "wrong_kind" => variable_spec["query"]["kind"] = serde_json::json!("FutureQuery"),
            "wrong_kind_type" => variable_spec["query"]["kind"] = serde_json::json!(1),
            "missing_group" => {
                variable_spec["query"]
                    .as_object_mut()
                    .unwrap()
                    .remove("group");
            }
            "wrong_group_type" => variable_spec["query"]["group"] = serde_json::json!(1),
            _ => unreachable!(),
        };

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
fn rejects_missing_or_non_object_v2_query_variable_data_query_spec() {
    for case in ["missing_spec", "wrong_spec_type"] {
        let mut json = valid_v2_resource();
        json["spec"]["variables"] = serde_json::json!([{
            "kind": "QueryVariable",
            "spec": {
                "name": "instance",
                "current": {"text": "node-1", "value": "node-1"},
                "query": {
                    "kind": "DataQuery",
                    "group": "prometheus",
                    "spec": {"query": "label_values(up, instance)"}
                },
                "definition": "label_values(up, instance)"
            }
        }]);
        let query = json["spec"]["variables"][0]["spec"]["query"]
            .as_object_mut()
            .unwrap();
        match case {
            "missing_spec" => {
                query.remove("spec");
            }
            "wrong_spec_type" => {
                query.insert("spec".into(), serde_json::json!([]));
            }
            _ => unreachable!(),
        }

        let error = parse_grafana_dashboard(&json.to_string())
            .expect_err(case)
            .to_string();
        assert!(
            error.contains("spec.variables[0].spec.query.spec"),
            "{case}: expected native DataQuery.spec path in `{error}`"
        );
    }
}

#[test]
fn v2_supported_option_variables_import_object_current_values() {
    let mut json = valid_v2_resource();
    json["spec"]["variables"] = serde_json::json!([
        {"kind": "TextVariable", "spec": {"name": "text", "current": {"text": "one", "value": "one"}}},
        {"kind": "ConstantVariable", "spec": {"name": "constant", "current": {"text": "two", "value": "two"}}},
        {"kind": "DatasourceVariable", "spec": {"name": "datasource", "current": {"text": "three", "value": "three"}}},
        {"kind": "IntervalVariable", "spec": {"name": "interval", "current": {"text": "four", "value": "four"}}},
        {"kind": "CustomVariable", "spec": {"name": "custom", "current": {"text": "five", "value": "five"}}},
        {"kind": "GroupByVariable", "spec": {"name": "group_by", "current": {"text": "six", "value": "six"}}}
    ]);

    let dashboard = parse_grafana_dashboard(&json.to_string()).unwrap();

    for (name, value) in [
        ("text", "one"),
        ("constant", "two"),
        ("datasource", "three"),
        ("interval", "four"),
        ("custom", "five"),
        ("group_by", "six"),
    ] {
        assert_eq!(
            dashboard.spec.initial_values.get(name).map(String::as_str),
            Some(value)
        );
    }
}

#[test]
fn v2_switch_variable_imports_direct_current_value() {
    let mut json = valid_v2_resource();
    json["spec"]["variables"] = serde_json::json!([{
        "kind": "SwitchVariable",
        "spec": {"name": "show_total", "current": "true"}
    }]);

    let dashboard = parse_grafana_dashboard(&json.to_string()).unwrap();

    assert_eq!(
        dashboard
            .spec
            .initial_values
            .get("show_total")
            .map(String::as_str),
        Some("true")
    );
}

#[test]
fn v2_query_variable_uses_its_all_value_for_all_current_selection() {
    let mut json = valid_v2_resource();
    json["spec"]["variables"] = serde_json::json!([{
        "kind": "QueryVariable",
        "spec": {
            "name": "job",
            "current": {"text": "All", "value": "$__all"},
            "query": {"kind": "DataQuery", "group": "prometheus", "version": "v0", "spec": {"query": "label_values(up, job)"}},
            "allValue": "api|worker"
        }
    }]);

    let dashboard = parse_grafana_dashboard(&json.to_string()).unwrap();

    assert_eq!(
        dashboard.spec.initial_values.get("job").map(String::as_str),
        Some("api|worker")
    );
    assert!(dashboard.spec.variables.classic.is_empty());
}

#[test]
fn v2_custom_variable_all_selection_matches_classic_all_value_behavior() {
    let classic = parse_grafana_dashboard(
        r#"{
            "title": "Classic",
            "templating": {"list": [{
                "name": "region",
                "type": "custom",
                "current": {"text": "All", "value": "$__all"},
                "allValue": "eu-west-1|us-east-1"
            }]}
        }"#,
    )
    .unwrap();
    let mut json = valid_v2_resource();
    json["spec"]["variables"] = serde_json::json!([{
        "kind": "CustomVariable",
        "spec": {
            "name": "region",
            "current": {"text": "All", "value": "$__all"},
            "allValue": "eu-west-1|us-east-1"
        }
    }]);

    let v2 = parse_grafana_dashboard(&json.to_string()).unwrap();

    assert_eq!(
        v2.spec.initial_values.get("region").map(String::as_str),
        Some("eu-west-1|us-east-1")
    );
    assert_eq!(
        v2.spec.initial_values.get("region"),
        classic.spec.initial_values.get("region")
    );
}

#[test]
fn classic_and_v2_picker_options_preserve_labels_and_multi_selection() {
    let custom = serde_json::json!({"name":"host","type":"custom","sort":2,"multi":true,"includeAll":true,"query":"Alpha : a,Beta : b","current":{"value":["a","b"],"text":["Alpha","Beta"]}});
    let classic = serde_json::json!({"title":"Test","templating":{"list":[custom]},"panels":[]});
    let mut v2 = valid_v2_resource();
    v2["spec"]["variables"] = serde_json::json!([{"kind":"CustomVariable","spec":custom}]);
    for input in [classic, v2] {
        let dashboard = parse_grafana_dashboard(&input.to_string()).unwrap();
        let host = &dashboard.spec.variables.scopes[0].variables[0];
        let picker = host.picker.unwrap();
        assert!(picker.multi && picker.include_all);
        assert_eq!(host.saved.values, ["a", "b"]);
        assert_eq!(host.saved.options[1].text, "Beta");
        assert_eq!(host.saved.options[1].value, "b");
    }
}

#[test]
fn classic_and_v2_query_options_sort_by_label_after_deduplicating_values() {
    use serde_json::json;
    let options = json!([
        {"text":"gpu-10","value":"a"},
        {"text":"CPU-20","value":"b"},
        {"text":"gpu-2","value":"c"},
        {"text":"api","value":"d"},
        {"text":"ignored","value":"a"},
        {"text":"gpu-2","value":"e"}
    ]);
    for (code, name, order) in [
        (0, "disabled", "abcde"),
        (1, "alphabeticalAsc", "bdace"),
        (2, "alphabeticalDesc", "ecadb"),
        (3, "numericalAsc", "dceab"),
        (4, "numericalDesc", "baecd"),
        (5, "alphabeticalCaseInsensitiveAsc", "dbace"),
        (6, "alphabeticalCaseInsensitiveDesc", "ecabd"),
        (7, "naturalAsc", "dbcea"),
        (8, "naturalDesc", "aecbd"),
        (99, "unknown", "abcde"),
    ] {
        let classic = json!({"panels":[],"templating":{"list":[{
            "name":"host","type":"query","query":"label_values(host)",
            "sort":code,"options":options,"current":{"value":"c"}
        }]}});
        let mut v2 = valid_v2_resource();
        v2["spec"]["variables"] = json!([{"kind":"QueryVariable","spec":{
            "name":"host","sort":name,"options":options,"current":{"value":"c"},
            "query":{"kind":"DataQuery","group":"prometheus","spec":{"query":"label_values(host)"}}
        }}]);
        for (input, path) in [
            (classic, "templating.list[0].sort"),
            (v2, "spec.variables[0].spec.sort"),
        ] {
            let dashboard = parse_grafana_dashboard(&input.to_string()).unwrap();
            let host = &dashboard.spec.variables.scopes[0].variables[0];
            assert_eq!(host.saved.values, ["c"]);
            let values: String = host
                .saved
                .options
                .iter()
                .map(|o| o.value.as_str())
                .collect();
            assert_eq!(values, order, "{name} at {path}");
            assert_eq!(
                host.query.as_ref().unwrap().sort,
                dashboard.spec.variables.classic[0].sort
            );
            if name == "unknown" {
                assert!(
                    dashboard
                        .diagnostics
                        .iter()
                        .any(|d| d.code == "unsupported_variable_sort" && d.path == path),
                    "{:?}",
                    dashboard.diagnostics
                );
            } else {
                assert!(
                    dashboard.diagnostics.is_empty(),
                    "{:?}",
                    dashboard.diagnostics
                );
            }
        }
    }
}
