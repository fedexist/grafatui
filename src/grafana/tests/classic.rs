//! Classic import tests.

use super::*;

#[test]
fn classic_rows_group_expanded_siblings_and_collapsed_nested_panels() {
    let dashboard = parse_grafana_dashboard(include_str!(
        "../../../tests/fixtures/grafana/classic_rows.json"
    ))
    .unwrap();

    assert_eq!(dashboard.spec.panels.len(), 2);
    assert_eq!(visible_indices(&dashboard.spec.layout), vec![0]);
    let visible = dashboard_model(&dashboard).visible_items();
    assert_eq!(
        visible[0].id,
        crate::dashboard::DashboardItemId::Row(crate::dashboard::RowId(0))
    );
    assert_eq!(
        visible[2].id,
        crate::dashboard::DashboardItemId::Row(crate::dashboard::RowId(1))
    );
}

#[test]
fn classic_rows_make_child_grid_y_relative_to_each_row() {
    let dashboard = parse_grafana_dashboard(
        r#"{
            "panels": [{
                "type": "row", "title": "Outer", "collapsed": true,
                "gridPos": {"x": 0, "y": 10, "w": 24, "h": 2},
                "panels": [
                    {
                        "type": "timeseries", "title": "Direct child",
                        "gridPos": {"x": 0, "y": 13, "w": 24, "h": 8},
                        "targets": [{"expr": "up"}]
                    },
                    {
                        "type": "row", "title": "Nested", "collapsed": true,
                        "gridPos": {"x": 0, "y": 20, "w": 24, "h": 3},
                        "panels": [{
                            "type": "stat", "title": "Nested child",
                            "gridPos": {"x": 0, "y": 25, "w": 24, "h": 6},
                            "targets": [{"expr": "sum(up)"}]
                        }]
                    }
                ]
            }]
        }"#,
    )
    .unwrap();

    assert_eq!(dashboard.spec.panels[0].grid.unwrap().y, 1);
    assert_eq!(dashboard.spec.panels[1].grid.unwrap().y, 2);
}

#[test]
fn classic_query_variables_import_refresh_modes_and_keep_saved_never_values() {
    let variable = |name: &str, refresh: serde_json::Value, current: &str| {
        serde_json::json!({
            "name": name,
            "type": "query",
            "query": format!("label_values({name})"),
            "refresh": refresh,
            "current": {"text": current, "value": current},
        })
    };
    let json = serde_json::json!({
        "title": "Refresh modes",
        "panels": [],
        "templating": {"list": [
            variable("saved", serde_json::json!(0), "api"),
            variable("cleared", serde_json::json!(0), ""),
            {
                "name": "cleared_array",
                "type": "query",
                "query": "label_values(cleared_array)",
                "refresh": 0,
                "current": {"text": [""], "value": [""]},
            },
            variable("load", serde_json::json!(1), "api"),
            variable("range", serde_json::json!(2), "api"),
            variable("default", serde_json::Value::Null, "api"),
        ]},
    });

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
            ("cleared", crate::dashboard::VariableRefreshPolicy::OnLoad),
            (
                "cleared_array",
                crate::dashboard::VariableRefreshPolicy::OnLoad
            ),
            ("load", crate::dashboard::VariableRefreshPolicy::OnLoad),
            (
                "range",
                crate::dashboard::VariableRefreshPolicy::OnTimeRangeChange
            ),
            ("default", crate::dashboard::VariableRefreshPolicy::OnLoad),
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
}

#[test]
fn classic_import_runs_through_normalized_model_without_semantic_changes() {
    let dashboard = parse_grafana_dashboard(
        r#"{
      "title":"Classic parity",
      "refresh":"15s",
      "templating":{"list":[{
        "name":"job",
        "type":"query",
        "query":"label_values(up, job)",
        "current":{"text":"api","value":"api"},
        "regex":""
      }]},
      "panels":[{
        "type":"timeseries",
        "title":"Requests",
        "gridPos":{"x":1,"y":2,"w":12,"h":8},
        "targets":[
          {"expr":"hidden","hide":true},
          {"expr":"rate(requests_total{job=\"$job\"}[5m])","legendFormat":"{{instance}}","instant":false}
        ],
        "fieldConfig":{"defaults":{"unit":"reqps","decimals":1,"min":0,"max":100}},
        "options":{"reduceOptions":{"calcs":["lastNotNull"]}}
      }]
    }"#,
    )
    .unwrap();

    assert_eq!(dashboard.spec.title, "Classic parity");
    assert_eq!(dashboard.spec.refresh_rate_ms, Some(15_000));
    assert_eq!(
        dashboard.spec.initial_values.get("job").map(String::as_str),
        Some("api")
    );
    assert_eq!(
        dashboard.spec.variables.classic[0].query,
        "label_values(up, job)"
    );
    assert_eq!(dashboard.spec.panels.len(), 1);
    let panel = &dashboard.spec.panels[0];
    assert_eq!(panel.title, "Requests");
    assert_eq!(panel.exprs, ["rate(requests_total{job=\"$job\"}[5m])"]);
    assert_eq!(panel.expr_paths, ["panels[0].targets[1].expr"]);
    assert_eq!(panel.legends, [Some("{{instance}}".to_string())]);
    assert_eq!(
        panel.query_modes,
        [crate::dashboard::panel::QueryMode::Range]
    );
    assert_eq!((panel.grid.unwrap().x, panel.grid.unwrap().y), (1, 2));
    assert_eq!((panel.grid.unwrap().w, panel.grid.unwrap().h), (12, 8));
    assert_eq!(panel.display.unit.as_deref(), Some("reqps"));
    assert_eq!(panel.display.decimals, Some(1));
    assert_eq!((panel.min, panel.max), (Some(0.0), Some(100.0)));
    assert_eq!(dashboard.diagnostics[0].code, "ignored_field");
    assert_eq!(
        dashboard.diagnostics[0].path,
        "panels[0].options.reduceOptions"
    );
}

#[test]
fn test_parse_dashboard_vars() {
    let json = r#"
    {
        "title": "Test Dash",
        "templating": {
            "list": [
                {
                    "name": "job",
                    "current": { "text": "node-exporter", "value": "node-exporter" }
                },
                {
                    "name": "instance",
                    "current": { "text": "All", "value": ["server1", "server2"] }
                }
            ]
        }
    }
    "#;

    let dashboard = parse_grafana_dashboard(json).unwrap();

    assert_eq!(dashboard.spec.title, "Test Dash");
    assert_eq!(
        dashboard.spec.initial_values.get("job"),
        Some(&"node-exporter".to_string())
    );
    assert_eq!(
        dashboard.spec.initial_values.get("instance"),
        Some(&"server1".to_string())
    );
}

#[test]
fn test_parse_query_variables() {
    let json = r#"
    {
        "title": "Query Vars",
        "templating": {
            "list": [
                {
                    "name": "instance",
                    "query": "label_values(up, instance)",
                    "type": "query",
                    "regex": "/(.+)/",
                    "includeAll": false,
                    "current": { "text": "node-1", "value": "node-1" }
                },
                {
                    "name": "model",
                    "query": { "query": "label_values(model_name)" },
                    "type": "query",
                    "current": { "text": "llama", "value": "llama" }
                },
                {
                    "name": "all_instance",
                    "query": "label_values(up, instance)",
                    "type": "query",
                    "allValue": ".*",
                    "current": { "text": "All", "value": "$__all" }
                }
            ]
        }
    }
    "#;
    let path = std::env::temp_dir().join("grafatui-query-vars-test.json");
    std::fs::write(&path, json).unwrap();

    let dashboard = load_grafana_dashboard(&path).unwrap();
    std::fs::remove_file(path).unwrap();

    assert_eq!(dashboard.spec.variables.classic.len(), 2);
    assert_eq!(
        dashboard.spec.variables.classic[0].query,
        "label_values(up, instance)"
    );
    assert_eq!(
        dashboard.spec.variables.classic[0].regex.as_deref(),
        Some("/(.+)/")
    );
    assert_eq!(
        dashboard.spec.variables.classic[1].query,
        "label_values(model_name)"
    );
    assert_eq!(
        dashboard.spec.initial_values.get("all_instance"),
        Some(&".*".to_string())
    );
}

#[test]
fn test_parse_dashboard_refresh_duration() {
    let json = r#"
    {
        "title": "Refresh Dash",
        "refresh": "5s",
        "panels": [
            {
                "type": "timeseries",
                "title": "Up",
                "targets": [{ "expr": "up" }]
            }
        ]
    }
    "#;
    let path = std::env::temp_dir().join("grafatui-refresh-test.json");
    std::fs::write(&path, json).unwrap();

    let dashboard = load_grafana_dashboard(&path).unwrap();
    std::fs::remove_file(path).unwrap();

    assert_eq!(dashboard.spec.refresh_rate_ms, Some(5000));
}

#[test]
fn test_parse_axis_grid_show() {
    let json = r#"
    {
        "title": "Grid Test",
        "panels": [
            {
                "type": "timeseries",
                "title": "Grid Off",
                "targets": [{ "expr": "up" }],
                "fieldConfig": {
                    "defaults": {
                        "custom": {
                            "axisGridShow": false
                        }
                    }
                }
            },
            {
                "type": "timeseries",
                "title": "Grid Default",
                "targets": [{ "expr": "up" }]
            }
        ]
    }
    "#;
    let path = std::env::temp_dir().join("grafatui-axis-grid-test.json");
    std::fs::write(&path, json).unwrap();

    let dashboard = load_grafana_dashboard(&path).unwrap();
    std::fs::remove_file(path).unwrap();

    assert_eq!(dashboard.spec.panels[0].autogrid, Some(false));
    assert_eq!(dashboard.spec.panels[1].autogrid, None);
}

#[test]
fn test_parse_field_display_format() {
    let json = r#"
    {
        "title": "Display Format Test",
        "panels": [
            {
                "type": "stat",
                "title": "Memory",
                "targets": [{ "expr": "process_resident_memory_bytes" }],
                "fieldConfig": {
                    "defaults": {
                        "unit": "bytes",
                        "decimals": 1,
                        "noValue": "n/a"
                    }
                }
            },
            {
                "type": "stat",
                "title": "Default",
                "targets": [{ "expr": "up" }]
            }
        ]
    }
    "#;
    let path = std::env::temp_dir().join("grafatui-display-format-test.json");
    std::fs::write(&path, json).unwrap();

    let dashboard = load_grafana_dashboard(&path).unwrap();
    std::fs::remove_file(path).unwrap();

    assert_eq!(
        dashboard.spec.panels[0].display.unit.as_deref(),
        Some("bytes")
    );
    assert_eq!(dashboard.spec.panels[0].display.decimals, Some(1));
    assert_eq!(
        dashboard.spec.panels[0].display.no_value.as_deref(),
        Some("n/a")
    );
    assert_eq!(dashboard.spec.panels[1].display.unit, None);
    assert_eq!(dashboard.spec.panels[1].display.decimals, None);
    assert_eq!(dashboard.spec.panels[1].display.no_value, None);
}

#[test]
fn test_parse_target_instant_query_modes() {
    let json = r#"
    {
        "title": "Instant Mode Test",
        "panels": [
            {
                "type": "timeseries",
                "title": "Explicit Instant",
                "targets": [
                    { "expr": "up", "instant": true },
                    { "expr": "rate(http_requests_total[5m])", "instant": false }
                ]
            },
            {
                "type": "gauge",
                "title": "Gauge Default",
                "targets": [{ "expr": "up" }]
            },
            {
                "type": "bargauge",
                "title": "Bar Gauge Default",
                "targets": [{ "expr": "up" }]
            },
            {
                "type": "table",
                "title": "Table Default",
                "targets": [{ "expr": "up" }]
            },
            {
                "type": "stat",
                "title": "Stat Default",
                "targets": [{ "expr": "up" }]
            },
            {
                "type": "gauge",
                "title": "Gauge Range Override",
                "targets": [{ "expr": "up", "instant": false }]
            }
        ]
    }
    "#;
    let path = std::env::temp_dir().join("grafatui-instant-mode-test.json");
    std::fs::write(&path, json).unwrap();

    let dashboard = load_grafana_dashboard(&path).unwrap();
    std::fs::remove_file(path).unwrap();

    assert_eq!(
        dashboard.spec.panels[0].query_modes,
        vec![
            crate::dashboard::panel::QueryMode::Instant,
            crate::dashboard::panel::QueryMode::Range
        ]
    );
    assert_eq!(
        dashboard.spec.panels[1].query_modes,
        vec![crate::dashboard::panel::QueryMode::Instant]
    );
    assert_eq!(
        dashboard.spec.panels[2].query_modes,
        vec![crate::dashboard::panel::QueryMode::Instant]
    );
    assert_eq!(
        dashboard.spec.panels[3].query_modes,
        vec![crate::dashboard::panel::QueryMode::Instant]
    );
    assert_eq!(
        dashboard.spec.panels[4].query_modes,
        vec![crate::dashboard::panel::QueryMode::Range]
    );
    assert_eq!(
        dashboard.spec.panels[5].query_modes,
        vec![crate::dashboard::panel::QueryMode::Range]
    );
}

#[test]
fn classic_query_options_set_panel_resolution() {
    let dashboard = parse_grafana_dashboard(
        r#"{
            "title": "Resolution",
            "panels": [
                {
                    "type": "timeseries",
                    "title": "Tuned",
                    "interval": ">1m",
                    "maxDataPoints": 300,
                    "targets": [
                        { "expr": "up", "interval": "30s" },
                        { "expr": "hidden", "hide": true, "interval": "5m" },
                        { "expr": "node_load1", "interval": "" },
                        { "expr": "rate(x[5m])", "interval": "$min_step" }
                    ]
                },
                {
                    "type": "timeseries",
                    "title": "Defaults",
                    "maxDataPoints": "120",
                    "targets": [{ "expr": "up" }]
                }
            ]
        }"#,
    )
    .unwrap();

    let tuned = &dashboard.spec.panels[0].resolution;
    assert_eq!(tuned.min_interval.as_deref(), Some(">1m"));
    assert_eq!(tuned.max_data_points, Some(300));
    // Hidden targets are dropped, so intervals stay parallel to exprs.
    assert_eq!(
        tuned.target_min_intervals,
        [Some("30s".to_string()), None, Some("$min_step".to_string())]
    );
    let defaults = &dashboard.spec.panels[1].resolution;
    assert_eq!(defaults.min_interval, None);
    assert_eq!(defaults.max_data_points, Some(120));
    assert!(
        !dashboard
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.path.ends_with("interval"))
    );
}

#[test]
fn invalid_min_intervals_are_dropped_with_a_diagnostic() {
    let dashboard = parse_grafana_dashboard(
        r#"{
            "title": "Resolution",
            "panels": [{
                "type": "timeseries",
                "title": "Typo",
                "interval": "fast",
                "targets": [{ "expr": "up", "interval": "10q" }]
            }]
        }"#,
    )
    .unwrap();

    let resolution = &dashboard.spec.panels[0].resolution;
    assert_eq!(resolution.min_interval, None);
    assert_eq!(resolution.target_min_intervals, [None]);
    let interval_diagnostics = dashboard
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.path.ends_with("interval"))
        .collect::<Vec<_>>();
    assert_eq!(interval_diagnostics.len(), 2);
    assert!(
        interval_diagnostics
            .iter()
            .all(|diagnostic| diagnostic.code == "ignored_field")
    );
    assert!(interval_diagnostics.iter().any(|diagnostic| {
        diagnostic.path.ends_with("].interval") && diagnostic.message.contains("`fast`")
    }));
    assert!(interval_diagnostics.iter().any(|diagnostic| {
        diagnostic.path.ends_with("targets[0].interval") && diagnostic.message.contains("`10q`")
    }));
}

#[test]
fn test_import_timeseries_graph_options() {
    let json = r#"{
        "title": "Graph options",
        "panels": [{
            "type": "timeseries",
            "title": "Area points",
            "targets": [{ "expr": "up" }],
            "fieldConfig": {
                "defaults": {
                    "custom": {
                        "drawStyle": "line",
                        "showPoints": "always",
                        "fillOpacity": 20,
                        "axisPlacement": "hidden",
                        "lineInterpolation": "smooth",
                        "stacking": { "mode": "normal" }
                    }
                }
            }
        }]
    }"#;

    let out = parse_grafana_dashboard(json).unwrap();

    let options = match &out.spec.panels[0].options {
        crate::dashboard::panel::PanelOptions::Graph(options) => options,
        other => panic!("expected graph options, got {other:?}"),
    };
    assert_eq!(
        options.draw_style,
        crate::dashboard::panel::GraphDrawStyle::Line
    );
    assert_eq!(
        options.show_points,
        crate::dashboard::panel::GraphPointMode::Always
    );
    assert_eq!(options.fill_opacity, Some(20));
    assert_eq!(
        options.axis_placement,
        crate::dashboard::panel::GraphAxisPlacement::Hidden
    );
    assert_eq!(options.line_interpolation.as_deref(), Some("smooth"));
    assert_eq!(
        options.stacking,
        crate::dashboard::panel::GraphStackingMode::Normal
    );
}

#[test]
fn test_import_graph_options_fallbacks_and_non_graph_none() {
    let json = r#"{
        "title": "Fallbacks",
        "panels": [
            {
                "type": "timeseries",
                "title": "Unknown values",
                "targets": [{ "expr": "up" }],
                "fieldConfig": {
                    "defaults": {
                        "custom": {
                            "drawStyle": "candles",
                            "showPoints": "sometimes",
                            "fillOpacity": 999,
                            "axisPlacement": "right",
                            "stacking": { "mode": "percent" }
                        }
                    }
                }
            },
            {
                "type": "stat",
                "title": "Stat",
                "targets": [{ "expr": "up" }]
            }
        ]
    }"#;

    let out = parse_grafana_dashboard(json).unwrap();

    let graph_options = match &out.spec.panels[0].options {
        crate::dashboard::panel::PanelOptions::Graph(options) => options,
        other => panic!("expected graph options, got {other:?}"),
    };
    assert_eq!(
        graph_options.draw_style,
        crate::dashboard::panel::GraphDrawStyle::Line
    );
    assert_eq!(
        graph_options.show_points,
        crate::dashboard::panel::GraphPointMode::Auto
    );
    assert_eq!(graph_options.fill_opacity, Some(100));
    assert_eq!(
        graph_options.axis_placement,
        crate::dashboard::panel::GraphAxisPlacement::Visible
    );
    assert_eq!(
        graph_options.stacking,
        crate::dashboard::panel::GraphStackingMode::Percent
    );
    assert_eq!(
        out.spec.panels[1].options,
        crate::dashboard::panel::PanelOptions::None
    );
}

#[test]
fn saved_query_options_keep_all_first_and_use_sorted_fallback() {
    let dashboard = parse_grafana_dashboard(
        r#"{
        "panels": [], "templating": {"list": [
            {"name":"job","type":"query","sort":2,"includeAll":true,
             "options":[{"value":"$__all","text":"All"},{"value":"web"}]},
            {"name":"host","type":"query","sort":3,
             "options":[{"value":"rack10-node1"},{"value":"rack2-node20"}]}
        ]}
    }"#,
    )
    .unwrap();
    let variables = &dashboard.spec.variables.scopes[0].variables;
    assert!(variables[0].all);
    assert_eq!(variables[1].saved.values, ["rack2-node20"]);
}
