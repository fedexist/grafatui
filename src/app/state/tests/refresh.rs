//! refresh behavior tests for `AppState`.

use super::*;

#[test]
fn search_projection_rebuilds_after_refresh_document_change() {
    let mut app = create_test_app();
    app.panels = vec![
        test_panel("CPU", PanelType::Graph),
        test_panel("Memory", PanelType::Graph),
    ];
    app.reindex_panels_for_test();
    app.apply_layout(DashboardLayout::flat(2));
    app.search.open();
    for character in "Memory".chars() {
        app.search.edit(character);
    }
    assert_eq!(app.search_results(), vec![DashboardItemId::panel(1)]);
    let _ = app.take_document_change();

    let mut completion = explicit_refresh_data(&app);
    completion.panels.truncate(1);
    completion.layout = DashboardModel::from_spec(DashboardSpec {
        title: "Test".to_string(),
        panels: vec![app.panels[0].spec.clone()],
        layout: DashboardLayout::flat(1),
        ..DashboardSpec::default()
    });
    app.apply_refresh_completion(completion);

    assert!(app.take_document_change().is_some());
    assert_eq!(app.search.query(), "Memory");
    assert!(app.search_results().is_empty());
}

/// Explicit completion data merges by stable panel identity and leaves
/// interaction state owned by the live dashboard.
#[test]
fn explicit_refresh_completion_merges_query_data_and_preserves_interaction_state() {
    let mut app = create_test_app();
    app.panels = vec![
        test_panel("CPU", PanelType::Graph),
        test_panel("Memory", PanelType::Graph),
    ];
    app.reindex_panels_for_test();
    app.apply_layout(DashboardLayout::flat(2));
    app.navigation
        .set_selected_item(Some(DashboardItemId::panel(1)));
    app.mode = AppMode::Inspect;
    app.view_options.set_debug_bar(true);
    app.search.open();
    for character in "Memory".chars() {
        app.search.edit(character);
    }
    app.variables.set_classic_value("cluster", "live");

    let completion = explicit_refresh_data(&app);
    let injected = completion.panels[0].data.series[0].clone();
    let delta = app.apply_refresh_completion(completion);

    assert_eq!(app.panels[0].data.series[0].name, injected.name);
    assert_eq!(app.panels[0].data.series[0].value, injected.value);
    assert!(delta.annotation_targets_changed);
    assert_eq!(
        app.navigation.selected_item(),
        Some(DashboardItemId::panel(1))
    );
    assert_eq!(app.mode, AppMode::Inspect);
    assert!(app.view_options.debug_bar());
    assert_eq!(app.search.query(), "Memory");
    assert_eq!(app.variables.classic_value("cluster"), Some("live"));
}

#[tokio::test]
async fn summary_options_reduce_raw_series_values() {
    let (url, _) = mock_prometheus(reduction_matrix).await;
    let mut app = create_test_app();
    app.prometheus = prom::PromClient::new(url);
    let mut panel = test_panel("Summary", PanelType::Gauge);
    panel.spec_mut().exprs = vec!["up".to_string()];
    panel.spec_mut().legends = vec![None];
    panel.spec_mut().query_modes = vec![QueryMode::Range];
    panel.spec_mut().options = PanelOptions::Summary(SummaryCalc::Mean);
    app.panels = vec![panel];
    app.reindex_panels_for_test();
    app.apply_layout(DashboardLayout::flat(1));

    app.panels[0].spec_mut().options = PanelOptions::Summary(SummaryCalc::Last);
    app.refresh().await.unwrap();
    let series = &app.panels[0].data.series[0];
    assert!(series.value.is_some_and(f64::is_nan));
    assert_eq!(series.points.len(), 2);

    for (calc, expected) in [
        (SummaryCalc::LastNotNull, Some(4.0)),
        (SummaryCalc::Min, Some(2.0)),
        (SummaryCalc::Max, Some(4.0)),
        (SummaryCalc::Mean, Some(3.0)),
        (SummaryCalc::Sum, Some(6.0)),
    ] {
        app.panels[0].spec_mut().options = PanelOptions::Summary(calc);
        app.refresh().await.unwrap();
        assert_eq!(app.panels[0].data.series[0].value, expected, "{calc:?}");
        assert_eq!(app.panels[0].data.series[0].points.len(), 2);
    }
}

#[tokio::test]
async fn app_refreshes_variables_for_initial_manual_and_periodic_triggers() {
    let (url, requests) = mock_prometheus(variable_values).await;
    let mut app = create_test_app();
    app.prometheus = prom::PromClient::new(url);
    install_classic_variables(
        &mut app,
        vec![
            crate::dashboard::QueryVariable {
                name: "load".into(),
                query: "label_values(load)".into(),
                regex: None,
                query_path: "fixture.load".into(),
                refresh: crate::dashboard::VariableRefreshPolicy::OnLoad,
            },
            crate::dashboard::QueryVariable {
                name: "range".into(),
                query: "label_values(range)".into(),
                regex: None,
                query_path: "fixture.time.range()".into(),
                refresh: crate::dashboard::VariableRefreshPolicy::OnTimeRangeChange,
            },
        ],
    );

    app.refresh_initial().await.unwrap();
    app.refresh_periodic().await.unwrap();
    app.refresh().await.unwrap();

    let requests = requests.lock().unwrap();
    assert_eq!(
        requests
            .iter()
            .filter(|request| request.starts_with("/api/v1/label/load/"))
            .count(),
        1
    );
    assert_eq!(
        requests
            .iter()
            .filter(|request| request.starts_with("/api/v1/label/range/"))
            .count(),
        2
    );
}

#[tokio::test]
async fn manual_refresh_retries_failed_load_variable_and_clears_warning() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let mut app = create_test_app();
    app.prometheus = prom::PromClient::new(format!("http://{}", listener.local_addr().unwrap()));
    install_variables(
        &mut app,
        crate::dashboard::VariableDeclarations {
            classic: vec![crate::dashboard::QueryVariable {
                name: "instance".into(),
                query: "label_values(instance)".into(),
                regex: None,
                query_path: "fixture.instance".into(),
                refresh: crate::dashboard::VariableRefreshPolicy::OnLoad,
            }],
            ..Default::default()
        },
        HashMap::from([("instance".to_string(), "node-a".to_string())]),
    );
    let server = tokio::spawn(async move {
        for body in [
            r#"{"status":"error","data":[],"errorType":"timeout","error":"request timed out"}"#,
            r#"{"status":"success","data":["node-b"]}"#,
        ] {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut request = [0_u8; 4096];
            let _ = socket.read(&mut request).await.unwrap();
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            socket.write_all(response.as_bytes()).await.unwrap();
        }
    });

    app.refresh_initial().await.unwrap();
    assert_eq!(app.variables.classic_value("instance"), Some("node-a"));
    assert!(
        app.variable_warning()
            .is_some_and(|warning| warning.starts_with("Variable instance failed:"))
    );

    app.refresh_periodic().await.unwrap();
    assert_eq!(app.variables.classic_value("instance"), Some("node-a"));
    assert!(app.variable_warning().is_some());

    app.refresh().await.unwrap();
    assert_eq!(app.variables.classic_value("instance"), Some("node-b"));
    assert!(app.variable_warning().is_none());
    server.await.unwrap();
}

#[test]
fn variable_report_clears_only_errors_for_variables_queried_again() {
    let mut app = create_test_app();
    app.variables
        .apply_report(crate::app::variables::VariableReport {
            queried: vec![],
            errors: vec![
                ("cluster".into(), "old cluster failure".into()),
                ("instance".into(), "old instance failure".into()),
            ],
        });

    app.variables
        .apply_report(crate::app::variables::VariableReport {
            queried: vec!["instance".into(), "job".into()],
            errors: vec![("job".into(), "new job failure".into())],
        });

    assert_eq!(
        app.variables.classic_error("cluster"),
        Some("Variable cluster failed: old cluster failure")
    );
    assert_eq!(app.variables.classic_error("instance"), None);
    assert_eq!(
        app.variables.classic_error("job"),
        Some("Variable job failed: new job failure")
    );
}

#[tokio::test]
async fn fetched_series_keeps_identity_and_renders_display_name() {
    let (url, _) = mock_prometheus(two_display_series).await;
    let mut app = create_test_app();
    app.prometheus = prom::PromClient::new(url);
    let mut panel = range_panel("Requests", &["up"]);
    panel.spec_mut().legends = vec![Some("{{instance}}".to_string())];
    panel.spec_mut().display_name_template =
        Some(crate::dashboard::DisplayNameTemplate::parse("same").unwrap());
    app.panels = vec![panel];
    app.reindex_panels_for_test();
    app.apply_layout(DashboardLayout::flat(1));

    app.refresh().await.unwrap();

    let series = &app.panels[0].data.series;
    assert_eq!(series.len(), 2);
    assert_eq!(series[0].name, "a");
    assert_eq!(series[1].name, "b");
    assert_eq!(series[0].label(), "same");
    assert_eq!(series[1].label(), "same");
}

#[tokio::test]
async fn duplicate_display_labels_do_not_merge_visibility() {
    let (url, _) = mock_prometheus(two_display_series).await;
    let mut app = create_test_app();
    app.prometheus = prom::PromClient::new(url);
    let mut panel = range_panel("Requests", &["up"]);
    panel.spec_mut().legends = vec![Some("{{instance}}".to_string())];
    panel.spec_mut().display_name_template =
        Some(crate::dashboard::DisplayNameTemplate::parse("same").unwrap());
    app.panels = vec![panel];
    app.reindex_panels_for_test();
    app.apply_layout(DashboardLayout::flat(1));

    app.refresh().await.unwrap();
    app.panels[0].set_series_visible(0, false);
    app.refresh().await.unwrap();

    let series = &app.panels[0].data.series;
    assert_ne!(series[0].name, series[1].name);
    assert_eq!(series[0].label(), series[1].label());
    assert!(!app.panels[0].series_visible_at(0));
    assert!(app.panels[0].series_visible_at(1));
}

#[tokio::test]
async fn stale_series_keeps_rendered_label() {
    let (url, _) = mock_prometheus(two_display_series).await;
    let mut app = create_test_app();
    app.prometheus = prom::PromClient::new(url);
    let mut panel = range_panel("Requests", &["up"]);
    panel.spec_mut().legends = vec![Some("{{instance}}".to_string())];
    panel.spec_mut().display_name_template =
        Some(crate::dashboard::DisplayNameTemplate::parse("same").unwrap());
    app.panels = vec![panel];
    app.reindex_panels_for_test();
    app.apply_layout(DashboardLayout::flat(1));

    app.refresh().await.unwrap();
    let old_label = app.panels[0].data.series[0].label().to_string();
    assert_eq!(old_label, "same");
    let (failure_url, _) = mock_prometheus(rejected_query).await;
    app.prometheus = prom::PromClient::new(failure_url);
    app.refresh().await.unwrap();

    assert_eq!(app.panels[0].data.series[0].label(), old_label);
    assert_eq!(app.panels[0].data.notices.stale_queries, 1);
}

#[tokio::test]
async fn failed_refresh_keeps_the_last_successful_series() {
    let (success_url, _) = mock_prometheus(successful_matrix).await;
    let mut app = create_test_app();
    app.prometheus = prom::PromClient::new(success_url);
    let mut panel = test_panel("Requests", PanelType::Graph);
    panel.spec_mut().exprs = vec!["up".to_string()];
    panel.spec_mut().legends = vec![None];
    panel.spec_mut().query_modes = vec![QueryMode::Range];
    app.panels = vec![panel];
    app.reindex_panels_for_test();
    app.apply_layout(DashboardLayout::flat(1));

    app.refresh().await.unwrap();
    assert_eq!(app.panels[0].data.series.len(), 1);
    let expected_name = app.panels[0].data.series[0].name.clone();
    let expected_value = app.panels[0].data.series[0].value;
    let expected_points = app.panels[0].data.series[0].points.clone();
    assert_eq!(app.panels[0].data.last_samples, 2);

    let (failure_url, _) = mock_prometheus(rejected_query).await;
    app.prometheus = prom::PromClient::new(failure_url);
    app.refresh().await.unwrap();

    assert_eq!(app.panels[0].data.series.len(), 1);
    assert_eq!(app.panels[0].data.series[0].name, expected_name);
    assert_eq!(app.panels[0].data.series[0].value, expected_value);
    assert_eq!(app.panels[0].data.series[0].points, expected_points);
    assert_eq!(app.panels[0].data.last_samples, 2);
    assert_eq!(app.panels[0].data.notices.stale_queries, 1);
    assert!(
        app.panels[0]
            .data
            .last_error
            .as_deref()
            .is_some_and(|error| error.contains("bad expression"))
    );
}

#[tokio::test]
async fn partial_refresh_replaces_successful_query_and_keeps_failed_query_series() {
    let (initial_url, _) = mock_prometheus(initial_two_query_results).await;
    let mut app = create_test_app();
    app.prometheus = prom::PromClient::new(initial_url);
    let mut panel = test_panel("Requests", PanelType::Graph);
    panel.spec_mut().exprs = vec!["first".to_string(), "second".to_string()];
    panel.spec_mut().legends = vec![Some("first".to_string()), Some("second".to_string())];
    panel.spec_mut().query_modes = vec![QueryMode::Range, QueryMode::Range];
    app.panels = vec![panel];
    app.reindex_panels_for_test();
    app.apply_layout(DashboardLayout::flat(1));

    app.refresh().await.unwrap();
    assert_eq!(
        app.panels[0]
            .data
            .series
            .iter()
            .map(|series| (series.name.as_str(), series.value))
            .collect::<Vec<_>>(),
        [("first", Some(1.0)), ("second", Some(2.0))]
    );

    let (partial_url, _) = mock_prometheus(partial_two_query_results).await;
    app.prometheus = prom::PromClient::new(partial_url);
    app.refresh().await.unwrap();

    assert_eq!(
        app.panels[0]
            .data
            .series
            .iter()
            .map(|series| (series.name.as_str(), series.value))
            .collect::<Vec<_>>(),
        [("first", Some(10.0)), ("second", Some(2.0))]
    );
    assert_eq!(app.panels[0].data.notices.stale_queries, 1);
    assert!(
        app.panels[0]
            .data
            .last_error
            .as_deref()
            .is_some_and(|error| error.contains("second") && error.contains("bad expression"))
    );
}

#[tokio::test]
async fn prometheus_warnings_follow_their_result_and_clear_on_clean_success() {
    let (warning_url, _) = mock_prometheus(warning_matrix).await;
    let mut app = create_test_app();
    app.prometheus = prom::PromClient::new(warning_url);
    let mut panel = test_panel("Requests", PanelType::Graph);
    panel.spec_mut().exprs = vec!["up".to_string()];
    panel.spec_mut().legends = vec![None];
    panel.spec_mut().query_modes = vec![QueryMode::Range];
    app.panels = vec![panel];
    app.reindex_panels_for_test();
    app.apply_layout(DashboardLayout::flat(1));

    app.refresh().await.unwrap();
    assert_eq!(app.panels[0].data.notices.warnings, ["partial response"]);
    assert_eq!(app.panels[0].data.notices.stale_queries, 0);

    let (clean_url, _) = mock_prometheus(clean_matrix).await;
    app.prometheus = prom::PromClient::new(clean_url);
    app.refresh().await.unwrap();

    assert!(app.panels[0].data.notices.warnings.is_empty());
    assert_eq!(app.panels[0].data.notices.stale_queries, 0);
    assert!(app.panels[0].data.last_error.is_none());
}

#[tokio::test]
async fn failed_refresh_reports_every_failed_query() {
    let (failure_url, _) = mock_prometheus(rejected_query).await;
    let mut app = create_test_app();
    app.prometheus = prom::PromClient::new(failure_url);
    let mut panel = test_panel("Requests", PanelType::Graph);
    panel.spec_mut().exprs = vec!["first".to_string(), "second".to_string()];
    panel.spec_mut().legends = vec![None, None];
    panel.spec_mut().query_modes = vec![QueryMode::Range, QueryMode::Range];
    app.panels = vec![panel];
    app.reindex_panels_for_test();
    app.apply_layout(DashboardLayout::flat(1));

    app.refresh().await.unwrap();

    let error = app.panels[0].data.last_error.as_deref().unwrap();
    assert!(error.contains("`first`"), "{error}");
    assert!(error.contains("`second`"), "{error}");
    assert_eq!(error.lines().count(), 2, "{error}");
}

#[tokio::test]
async fn refresh_drops_series_for_queries_removed_from_the_panel() {
    let (initial_url, _) = mock_prometheus(initial_two_query_results).await;
    let mut app = create_test_app();
    app.prometheus = prom::PromClient::new(initial_url);
    let mut panel = test_panel("Requests", PanelType::Graph);
    panel.spec_mut().exprs = vec!["first".to_string(), "second".to_string()];
    panel.spec_mut().legends = vec![Some("first".to_string()), Some("second".to_string())];
    panel.spec_mut().query_modes = vec![QueryMode::Range, QueryMode::Range];
    app.panels = vec![panel];
    app.reindex_panels_for_test();
    app.apply_layout(DashboardLayout::flat(1));

    app.refresh().await.unwrap();
    app.panels[0].spec_mut().exprs.truncate(1);
    app.panels[0].spec_mut().legends.truncate(1);
    app.panels[0].spec_mut().query_modes.truncate(1);

    let (refresh_url, _) = mock_prometheus(initial_two_query_results).await;
    app.prometheus = prom::PromClient::new(refresh_url);
    app.refresh().await.unwrap();

    assert_eq!(
        app.panels[0]
            .data
            .series
            .iter()
            .map(|series| series.name.as_str())
            .collect::<Vec<_>>(),
        ["first"]
    );
    assert_eq!(app.panels[0].data.notices.stale_queries, 0);
}

#[derive(Debug)]
struct RecordingProvider {
    captured: Arc<Mutex<Option<AnnotationRefreshContext>>>,
}

impl AnnotationProvider for RecordingProvider {
    fn refresh<'a>(&'a mut self, context: &'a AnnotationRefreshContext) -> ProviderFuture<'a> {
        let captured = Arc::clone(&self.captured);
        let context = context.clone();
        Box::pin(async move {
            *captured.lock().unwrap() = Some(context);
            ProviderPoll::Loaded(AnnotationSnapshot::new(Vec::new()))
        })
    }
}

#[derive(Debug)]
struct HandshakeProvider {
    provider_started: Arc<Notify>,
    metrics_started: Arc<Notify>,
}

impl AnnotationProvider for HandshakeProvider {
    fn refresh<'a>(&'a mut self, _context: &'a AnnotationRefreshContext) -> ProviderFuture<'a> {
        let provider_started = Arc::clone(&self.provider_started);
        let metrics_started = Arc::clone(&self.metrics_started);
        Box::pin(async move {
            provider_started.notify_one();
            metrics_started.notified().await;
            ProviderPoll::Loaded(AnnotationSnapshot::new(Vec::new()))
        })
    }
}

#[tokio::test]
async fn test_empty_panels() {
    let mut app = create_test_app();

    assert!(app.refresh().await.is_ok());

    app.scroll_to_selected_panel();
    assert_eq!(app.selected_panel_index(), None);

    app.move_cursor(1);
}

#[tokio::test]
async fn refresh_reloads_annotations_without_panels() {
    let path = temp_annotation_path("app-refresh");
    std::fs::write(
        &path,
        "{\"time\":\"2026-07-23T14:30:00Z\",\"text\":\"deploy\"}\n",
    )
    .unwrap();
    let mut app = create_test_app();
    app.annotations = crate::annotations::AnnotationState::from_path(Some(path.clone()));

    app.refresh().await.unwrap();

    assert_eq!(app.annotations.snapshot().unwrap().len(), 1);
    std::fs::remove_file(path).unwrap();
}

#[tokio::test]
async fn refresh_uses_same_window_for_annotations_and_rendered_data() {
    let captured = Arc::new(Mutex::new(None));
    let mut app = create_test_app();
    app.annotations =
        crate::annotations::AnnotationState::from_provider(Some(Box::new(RecordingProvider {
            captured: Arc::clone(&captured),
        })));

    app.refresh().await.unwrap();

    let captured = captured.lock().unwrap().clone().unwrap();
    assert_eq!(captured.to.timestamp(), app.time.view_end_ts());
    assert_eq!(captured.from, captured.to - chrono::TimeDelta::hours(1));
}

#[tokio::test]
async fn refresh_starts_annotation_and_prometheus_work_concurrently() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let provider_started = Arc::new(Notify::new());
    let metrics_started = Arc::new(Notify::new());
    let http_provider_started = Arc::clone(&provider_started);
    let http_metrics_started = Arc::clone(&metrics_started);
    let http_task = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut request = Vec::new();
        let mut chunk = [0_u8; 1024];
        while !request.windows(4).any(|window| window == b"\r\n\r\n") {
            let read = socket.read(&mut chunk).await.unwrap();
            assert!(read > 0, "connection closed before request headers");
            request.extend_from_slice(&chunk[..read]);
        }
        http_metrics_started.notify_one();
        http_provider_started.notified().await;

        let body = r#"{"status":"success","data":{"resultType":"matrix","result":[]}}"#;
        let response = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            body.len(),
            body,
        );
        socket.write_all(response.as_bytes()).await.unwrap();
    });

    let mut app = create_test_app();
    app.prometheus = prom::PromClient::new(format!("http://{address}"));
    let mut panel = test_panel("Up", PanelType::Graph);
    panel.spec_mut().exprs = vec!["up".to_string()];
    panel.spec_mut().legends = vec![None];
    panel.spec_mut().query_modes = vec![QueryMode::Range];
    app.panels = vec![panel];
    app.reindex_panels_for_test();
    app.apply_layout(DashboardLayout::flat(app.panels.len()));
    app.annotations =
        crate::annotations::AnnotationState::from_provider(Some(Box::new(HandshakeProvider {
            provider_started,
            metrics_started,
        })));

    tokio::time::timeout(Duration::from_secs(2), app.refresh())
        .await
        .expect("annotation and Prometheus refresh did not start concurrently")
        .unwrap();
    http_task.await.unwrap();
    assert!(app.panels[0].data.last_error.is_none());
}

#[test]
fn test_time_bounds_use_refreshed_window() {
    let mut app = create_test_app();
    app.time.set_view_end_ts(1_700_000_000);

    assert_eq!(app.time_bounds(), (1_699_996_400.0, 1_700_000_000.0));

    app.time.set_time_offset(Duration::from_secs(300));
    assert_eq!(app.time_bounds(), (1_699_996_400.0, 1_700_000_000.0));
}

#[test]
fn test_center_and_move_cursor_use_refreshed_window() {
    let mut app = create_test_app();
    app.time.set_view_end_ts(1_700_000_000);

    app.center_cursor();
    assert_eq!(app.time.cursor_x(), Some(1_699_998_200.0));

    app.time.set_cursor(1_700_000_000.0);
    app.move_cursor(1);
    assert_eq!(app.time.cursor_x(), Some(1_700_000_000.0));

    app.time.set_cursor(1_699_996_400.0);
    app.move_cursor(-1);
    assert_eq!(app.time.cursor_x(), Some(1_699_996_400.0));
}

#[test]
fn target_min_interval_overrides_panel_minimum_in_automatic_mode() {
    let mut panel = range_panel("Resolution", &["a", "b", "c"]);
    panel.spec_mut().resolution = QueryResolution {
        min_interval: Some(">2m".to_string()),
        max_data_points: None,
        target_min_intervals: vec![Some("30s".to_string()), None, Some("$step".to_string())],
    };
    let vars = HashMap::from([("step".to_string(), "10m".to_string())]);
    let range = Duration::from_secs(3600);
    let step_policy = super::StepPolicy::Automatic {
        min_step: Duration::from_secs(5),
    };
    let scrape = Duration::from_secs(15);
    let intervals = |index| panel.query_intervals(index, range, step_policy, scrape, &vars);

    // The target's 30s also stands in for the scrape interval.
    assert_eq!(intervals(0).step, Duration::from_secs(30));
    assert_eq!(intervals(0).rate_interval, Duration::from_secs(120));
    assert_eq!(intervals(1).step, Duration::from_secs(120));
    assert_eq!(intervals(2).step, Duration::from_secs(600));

    // An unresolved variable falls back to the panel minimum.
    let intervals = panel.query_intervals(2, range, step_policy, scrape, &HashMap::new());
    assert_eq!(intervals.step, Duration::from_secs(120));
}

#[test]
fn explicit_step_overrides_imported_minimums() {
    let mut panel = range_panel("Resolution", &["a"]);
    panel.spec_mut().resolution = QueryResolution {
        min_interval: Some("2m".to_string()),
        max_data_points: Some(10),
        target_min_intervals: vec![Some("30s".to_string())],
    };

    let intervals = panel.query_intervals(
        0,
        Duration::from_secs(24 * 3600),
        super::StepPolicy::Explicit(Duration::from_secs(7)),
        Duration::from_secs(15),
        &HashMap::new(),
    );

    assert_eq!(intervals.step, Duration::from_secs(7));
}

#[tokio::test]
async fn refresh_requests_steps_scaled_to_the_range() {
    let (url, requests) =
        mock_prometheus(|_| r#"{"status":"success","data":{"resultType":"matrix","result":[]}}"#)
            .await;
    let mut sparse = range_panel("Sparse", &["sparse"]);
    sparse.spec_mut().resolution.max_data_points = Some(60);
    let mut tuned = range_panel("Tuned", &["rate(tuned[$__rate_interval])"]);
    tuned.spec_mut().resolution.target_min_intervals = vec![Some("10m".to_string())];
    let mut app = AppState::new_test(
        prom::PromClient::new(url),
        Duration::from_secs(24 * 3600),
        super::StepPolicy::Automatic {
            min_step: Duration::from_secs(5),
        },
        Duration::from_millis(1000),
        "Test".to_string(),
        vec![range_panel("Default", &["default"]), sparse, tuned],
        0,
        Theme::default(),
        "dashed".to_string(),
    );

    app.refresh().await.unwrap();

    let requests = requests.lock().unwrap().clone();
    let step_for = |metric: &str| {
        let request = requests
            .iter()
            .map(|request| urlencoding::decode(request).unwrap().into_owned())
            .find(|request| request.contains(&format!("query={metric}")))
            .unwrap_or_else(|| panic!("no request for {metric} in {requests:?}"));
        let step = request.split("step=").nth(1).unwrap().to_string();
        (request, step)
    };
    // 24h / 1000 points = 86.4s, rounded to 1m.
    assert_eq!(step_for("default").1, "60s");
    // 24h / 60 points = 24m, rounded to 20m.
    assert_eq!(step_for("sparse").1, "1200s");
    // The 10m min interval sets the step and max(10m + 10m, 4 * 10m).
    let (request, step) = step_for("rate(tuned");
    assert_eq!(step, "600s");
    assert!(request.contains("rate(tuned[2400s])"), "{request}");
    assert_eq!(app.default_intervals().step, Duration::from_secs(60));
}
