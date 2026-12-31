//! Options import tests.

use super::*;

#[test]
fn supported_reduce_options_use_range_queries_for_summary_panels() {
    let classic = parse_grafana_dashboard(
        r#"{"title":"Reduction","panels":[{"type":"gauge","title":"CPU","targets":[{"expr":"up"},{"expr":"up","instant":true}],"options":{"reduceOptions":{"calcs":["mean"]}}}]}"#,
    )
    .unwrap();
    assert_eq!(
        classic.spec.panels[0].query_modes,
        vec![
            crate::dashboard::panel::QueryMode::Range,
            crate::dashboard::panel::QueryMode::Instant
        ]
    );
    assert_eq!(
        classic.spec.panels[0].options,
        crate::dashboard::panel::PanelOptions::Summary(crate::dashboard::panel::SummaryCalc::Mean)
    );
    assert!(classic.diagnostics.is_empty());

    let mut v2 = valid_v2_resource();
    make_v2_panel_importable(&mut v2);
    v2["spec"]["elements"]["panel-1"]["spec"]["vizConfig"]["group"] = serde_json::json!("bargauge");
    v2["spec"]["elements"]["panel-1"]["spec"]["vizConfig"]["spec"]["options"]["reduceOptions"] =
        serde_json::json!({"calcs": ["max"]});
    let imported = parse_grafana_dashboard(&v2.to_string()).unwrap();
    assert_eq!(
        imported.spec.panels[0].query_modes,
        vec![crate::dashboard::panel::QueryMode::Range]
    );
    assert_eq!(
        imported.spec.panels[0].options,
        crate::dashboard::panel::PanelOptions::Summary(crate::dashboard::panel::SummaryCalc::Max)
    );
    assert!(imported.diagnostics.is_empty());
}

#[test]
fn empty_calcs_default_to_last_without_changing_explicit_mode() {
    let dashboard = parse_grafana_dashboard(
        r#"{"title":"Reduction","panels":[{"type":"stat","title":"CPU","targets":[{"expr":"up","instant":false}],"options":{"reduceOptions":{"calcs":[],"values":false,"fields":" ","limit":100}}}]}"#,
    )
    .unwrap();
    // A nonempty fields expression remains unsupported, including whitespace.
    assert_eq!(
        dashboard.spec.panels[0].options,
        crate::dashboard::panel::PanelOptions::None
    );
    assert_eq!(
        dashboard.spec.panels[0].query_modes,
        vec![crate::dashboard::panel::QueryMode::Range]
    );

    let dashboard = parse_grafana_dashboard(
        r#"{"title":"Reduction","panels":[{"type":"stat","title":"CPU","targets":[{"expr":"up","instant":false}],"options":{"reduceOptions":{"calcs":[],"values":false,"fields":"","limit":100}}}]}"#,
    )
    .unwrap();
    assert_eq!(
        dashboard.spec.panels[0].options,
        crate::dashboard::panel::PanelOptions::Summary(crate::dashboard::panel::SummaryCalc::Last)
    );
    assert!(dashboard.diagnostics.is_empty());
}

#[test]
fn unsupported_reduce_options_keep_gauge_defaults_and_report_source_path() {
    for options in [
        serde_json::json!({"values": true, "calcs": ["mean"]}),
        serde_json::json!({"fields": "cpu", "calcs": ["mean"]}),
        serde_json::json!({"calcs": ["mean", "max"]}),
        serde_json::json!({"calcs": ["median"]}),
        serde_json::json!({"calcs": "mean"}),
    ] {
        let source = serde_json::json!({
            "title": "Fallback",
            "panels": [{"type": "gauge", "title": "CPU", "targets": [{"expr": "up"}],
                "options": {"reduceOptions": options}}]
        });
        let dashboard = parse_grafana_dashboard(&source.to_string()).unwrap();
        assert_eq!(
            dashboard.spec.panels[0].query_modes,
            vec![crate::dashboard::panel::QueryMode::Instant]
        );
        assert_eq!(
            dashboard.spec.panels[0].options,
            crate::dashboard::panel::PanelOptions::None
        );
        assert_eq!(dashboard.diagnostics.len(), 1);
        assert_eq!(dashboard.diagnostics[0].code, "ignored_field");
        assert_eq!(
            dashboard.diagnostics[0].path,
            "panels[0].options.reduceOptions"
        );
    }
}

#[test]
fn imports_display_name_defaults_classic_and_v2() {
    let template = concat!("Node ", "$", "{__field.labels.instance}");
    let classic_json = serde_json::json!({
        "title": "Classic display",
        "panels": [{
            "type": "timeseries",
            "title": "Nodes",
            "targets": [{"expr": "up"}],
            "fieldConfig": {"defaults": {"displayName": template}}
        }]
    });
    let classic = parse_grafana_dashboard(&classic_json.to_string()).unwrap();
    assert!(classic.spec.panels[0].display_name_template.is_some());
    assert!(classic.diagnostics.is_empty(), "{:?}", classic.diagnostics);

    let mut v2_json = valid_v2_resource();
    make_v2_panel_importable(&mut v2_json);
    v2_json["spec"]["elements"]["panel-1"]["spec"]["vizConfig"]["spec"]["fieldConfig"]["defaults"]
        ["displayName"] = serde_json::json!(template);
    let v2 = parse_grafana_dashboard(&v2_json.to_string()).unwrap();
    assert!(v2.spec.panels[0].display_name_template.is_some());
    assert!(v2.diagnostics.is_empty(), "{:?}", v2.diagnostics);
}

#[test]
fn invalid_display_name_reports_precise_path_and_falls_back() {
    let unsupported = concat!("$", "{__field.unknown}");
    let classic_json = serde_json::json!({
        "title": "Classic display",
        "panels": [{
            "type": "timeseries",
            "title": "Nodes",
            "targets": [{"expr": "up"}],
            "fieldConfig": {"defaults": {"displayName": unsupported}}
        }]
    });
    let classic = parse_grafana_dashboard(&classic_json.to_string()).unwrap();
    assert!(classic.spec.panels[0].display_name_template.is_none());
    assert_eq!(classic.diagnostics.len(), 1);
    assert_eq!(classic.diagnostics[0].code, "ignored_field");
    assert_eq!(
        classic.diagnostics[0].path,
        "panels[0].fieldConfig.defaults.displayName"
    );

    let mut v2_json = valid_v2_resource();
    make_v2_panel_importable(&mut v2_json);
    v2_json["spec"]["elements"]["panel-1"]["spec"]["vizConfig"]["spec"]["fieldConfig"]["defaults"]
        ["displayName"] = serde_json::json!(unsupported);
    let v2 = parse_grafana_dashboard(&v2_json.to_string()).unwrap();
    assert!(v2.spec.panels[0].display_name_template.is_none());
    assert_eq!(v2.diagnostics.len(), 1);
    assert_eq!(v2.diagnostics[0].code, "ignored_field");
    assert_eq!(
        v2.diagnostics[0].path,
        "spec.elements[\"panel-1\"].spec.vizConfig.spec.fieldConfig.defaults.displayName"
    );
}

#[test]
fn absent_or_null_display_name_is_unchanged() {
    let classic = parse_grafana_dashboard(
        r#"{"title":"Classic","panels":[{"type":"timeseries","title":"Nodes","targets":[{"expr":"up"}]}]}"#,
    )
    .unwrap();
    assert!(classic.spec.panels[0].display_name_template.is_none());
    assert!(classic.diagnostics.is_empty());

    let empty = parse_grafana_dashboard(
        r#"{"title":"Classic","panels":[{"type":"timeseries","title":"Nodes","targets":[{"expr":"up"}],"fieldConfig":{"defaults":{"displayName":""}}}]}"#,
    )
    .unwrap();
    assert!(empty.spec.panels[0].display_name_template.is_none());
    assert!(empty.diagnostics.is_empty());

    let mut v2_json = valid_v2_resource();
    make_v2_panel_importable(&mut v2_json);
    v2_json["spec"]["elements"]["panel-1"]["spec"]["vizConfig"]["spec"]["fieldConfig"]["defaults"] =
        serde_json::Value::Null;
    let v2 = parse_grafana_dashboard(&v2_json.to_string()).unwrap();
    assert!(v2.spec.panels[0].display_name_template.is_none());
    assert!(v2.diagnostics.is_empty(), "{:?}", v2.diagnostics);
}

#[test]
fn exact_numeric_value_mappings_import_for_classic_and_v2_dashboards() {
    let classic = parse_grafana_dashboard(
        r#"{
            "title": "Classic mappings",
            "panels": [{
                "type": "stat",
                "title": "Health",
                "targets": [{"expr": "up"}],
                "fieldConfig": {"defaults": {
                    "unit": "percent",
                    "decimals": 0,
                    "mappings": [{
                        "type": "value",
                        "options": {
                            "0": {"text": "Down", "color": "red", "index": 0},
                            "1": {"text": "Healthy", "color": "green", "index": 1}
                        }
                    }]
                }}
            }]
        }"#,
    )
    .unwrap();

    assert_eq!(
        classic.spec.panels[0].display.format_value(Some(1.0)),
        "Healthy"
    );
    assert_eq!(classic.spec.panels[0].display.format_value(Some(2.0)), "2%");
    assert!(classic.diagnostics.is_empty(), "{:?}", classic.diagnostics);

    let mut v2 = valid_v2_resource();
    make_v2_panel_importable(&mut v2);
    v2["spec"]["elements"]["panel-1"]["spec"]["vizConfig"]["group"] = serde_json::json!("stat");
    v2["spec"]["elements"]["panel-1"]["spec"]["vizConfig"]["spec"]["fieldConfig"]["defaults"] = serde_json::json!({
        "unit": "percent",
        "decimals": 0,
        "mappings": [{
            "type": "value",
            "options": {"1": {"text": "Healthy"}}
        }]
    });

    let v2 = parse_grafana_dashboard(&v2.to_string()).unwrap();

    assert_eq!(v2.spec.panels[0].display.format_value(Some(1.0)), "Healthy");
    assert_eq!(v2.spec.panels[0].display.format_value(Some(2.0)), "2%");
    assert!(v2.diagnostics.is_empty(), "{:?}", v2.diagnostics);
}

#[test]
fn exact_mapping_precedence_and_unsupported_kinds_are_explicit() {
    let dashboard = parse_grafana_dashboard(
        r#"{
            "title": "Partial mappings",
            "panels": [{
                "type": "stat",
                "title": "Health",
                "targets": [{"expr": "up"}],
                "fieldConfig": {"defaults": {"mappings": [
                    {"type": "value", "options": {"1": {"text": "First"}}},
                    {"type": "value", "options": {"1.0": {"text": "Second"}}},
                    {"type": "range", "options": {"from": 11, "to": 10, "result": {"text": "Range"}}}
                ]}}
            }]
        }"#,
    )
    .unwrap();

    assert_eq!(
        dashboard.spec.panels[0].display.format_value(Some(1.0)),
        "First"
    );
    assert_eq!(dashboard.diagnostics.len(), 1);
    assert_eq!(dashboard.diagnostics[0].code, "ignored_field");
    assert_eq!(
        dashboard.diagnostics[0].path,
        "panels[0].fieldConfig.defaults.mappings"
    );
    assert!(
        dashboard.diagnostics[0]
            .message
            .contains("null, nan or null+nan")
    );
}

#[test]
fn ordered_numeric_ranges_in_classic_and_v2() {
    let defaults = serde_json::json!({"noValue":"missing","mappings":[
        {"type":"range","options":{"from":null,"to":-1,"result":{"text":"negative"}}},
        {"type":"value","options":{"0":{"text":"zero"}}},
        {"type":"range","options":{"from":0,"to":1,"result":{"text":"Healthy"}}},
        {"type":"range","options":{"from":1,"result":{"text":"high"}}},
        {"type":"value","options":{"2":{"text":"late"}}}
    ]});
    let classic = serde_json::json!({"title":"Test","panels":[{"type":"stat","title":"Service","targets":[{"expr":"up"}],"fieldConfig":{"defaults":defaults}}]});
    let mut v2 = valid_v2_resource();
    make_v2_panel_importable(&mut v2);
    v2["spec"]["elements"]["panel-1"]["spec"]["vizConfig"]["spec"]["fieldConfig"]["defaults"] =
        defaults;
    for input in [classic, v2] {
        let dashboard = parse_grafana_dashboard(&input.to_string()).unwrap();
        assert!(
            dashboard.diagnostics.is_empty(),
            "{:?}",
            dashboard.diagnostics
        );
        let display = &dashboard.spec.panels[0].display;
        for (value, expected) in [
            (-2., "negative"),
            (-1., "negative"),
            (-0.5, "-0.50"),
            (0., "zero"),
            (0.5, "Healthy"),
            (1., "Healthy"),
            (2., "high"),
        ] {
            assert_eq!(display.format_value(Some(value)), expected);
        }
        assert_eq!(display.format_value(None), "missing");
    }
}

#[test]
fn special_values_preserve_mapping_order_and_fallbacks() {
    use serde_json::json;
    let classic = parse_grafana_dashboard(include_str!(
        "../../../tests/fixtures/grafana/special_values.json"
    ))
    .unwrap();
    assert!(classic.diagnostics.is_empty());
    let display = &classic.spec.panels[0].display;
    assert_eq!(display.format_value(None), "Offline");
    assert_eq!(display.format_value(Some(f64::NAN)), "Invalid");
    assert_eq!(display.format_value(Some(0.0)), "Zero");
    let mut v2 = valid_v2_resource();
    make_v2_panel_importable(&mut v2);
    let defaults = &mut v2["spec"]["elements"]["panel-1"]["spec"]["vizConfig"]["spec"]["fieldConfig"]
        ["defaults"];
    *defaults = json!({"noValue":"missing","mappings":[
        {"type":"special","options":{"match":"null+nan","result":{"text":"Unknown"}}},
        {"type":"special","options":{"match":"nan","result":{"text":"Later"}}}
    ]});
    let imported = parse_grafana_dashboard(&v2.to_string()).unwrap();
    assert!(imported.diagnostics.is_empty());
    let display = &imported.spec.panels[0].display;
    assert_eq!(display.format_value(None), "Unknown");
    assert_eq!(display.format_value(Some(f64::NAN)), "Unknown");
    assert_ne!(display.format_value(Some(f64::INFINITY)), "Unknown");
}

#[test]
fn special_values_ignore_malformed_entries_but_keep_valid_mappings() {
    let imported = parse_grafana_dashboard(
        r#"{"panels":[{"type":"stat","targets":[{"expr":"up"}],
      "fieldConfig":{"defaults":{"noValue":"missing","mappings":[
        {"type":"special","options":{"match":"true","result":{"text":"yes"}}},
        {"type":"special","options":{"match":"null","result":{"color":"red"}}},
        {"type":"special","options":{"match":"nan","result":{"text":"Invalid"}}},
        {"type":"value","options":{"0":{"text":"zero"}}}
      ]}}}]}"#,
    )
    .unwrap();
    assert_eq!(imported.diagnostics.len(), 1);
    assert_eq!(
        imported.diagnostics[0].path,
        "panels[0].fieldConfig.defaults.mappings"
    );
    let display = &imported.spec.panels[0].display;
    assert_eq!(display.format_value(None), "missing");
    assert_eq!(display.format_value(Some(f64::NAN)), "Invalid");
    assert_eq!(display.format_value(Some(0.0)), "zero");
}
