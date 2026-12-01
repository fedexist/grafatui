//! panel behavior tests for `AppState`.

use super::*;

#[test]
fn imported_layout_replaces_the_initial_flat_layout() {
    let mut state = create_test_app();
    let layout = DashboardLayout::new(vec![DashboardLayoutItem::Row(DashboardRow::new(
        RowId(0),
        "Collapsed",
        true,
        false,
        vec![DashboardLayoutItem::panel(0)],
    ))]);

    state.apply_layout(layout);

    assert_eq!(state.visible_panel_indices(), Vec::<usize>::new());
}

#[test]
fn test_panel_query_mode_defaults_to_range_when_missing() {
    let mut panel = crate::app::test_runtime("Modes");
    panel.spec_mut().exprs = vec!["up".to_string(), "rate(up[5m])".to_string()];
    panel.spec_mut().legends = vec![None, None];
    panel.spec_mut().query_modes = vec![QueryMode::Instant];

    assert_eq!(panel.query_mode(0), QueryMode::Instant);
    assert_eq!(panel.query_mode(1), QueryMode::Range);
}

#[test]
fn test_default_graph_options_match_current_line_rendering() {
    let options = GraphOptions::default();

    assert_eq!(options.draw_style, GraphDrawStyle::Line);
    assert_eq!(options.show_points, GraphPointMode::Auto);
    assert_eq!(options.fill_opacity, None);
    assert_eq!(options.axis_placement, GraphAxisPlacement::Visible);
    assert_eq!(options.line_interpolation, None);
    assert_eq!(options.stacking, GraphStackingMode::Off);
}

#[test]
fn test_panel_graph_options_fall_back_to_defaults() {
    let mut panel = crate::app::test_runtime("not graph");
    panel.spec_mut().panel_type = PanelType::Stat;

    assert_eq!(panel.graph_options(), GraphOptions::default());
}

/// Startup composes state from one config record, a normalized spec, and
/// the annotation owner; consumers only receive a read-only view.
#[test]
fn app_state_boundary_constructs_from_config_and_exposes_read_only_view() {
    let panels = [test_panel("CPU", PanelType::Graph)];
    let spec = DashboardSpec {
        title: "Boundary".into(),
        panels: panels.iter().map(|panel| panel.spec.clone()).collect(),
        layout: DashboardLayout::flat(panels.len()),
        ..DashboardSpec::default()
    };
    let config = super::RuntimeConfig {
        prometheus: prom::PromClient::new("http://localhost:9090".into()),
        range: Duration::from_secs(600),
        step_policy: Duration::from_secs(60).into(),
        refresh_every: Duration::from_secs(1),
        theme: Theme::default(),
        threshold_marker: "dashed".into(),
        autogrid_enabled: true,
        autogrid_color: ratatui::style::Color::DarkGray,
        scrape_interval: DEFAULT_SCRAPE_INTERVAL,
        variable_declarations: VariableDeclarations::default(),
        initial_values: HashMap::new(),
        variable_overrides: HashMap::new(),
    };
    let state = AppState::new(
        config,
        spec,
        crate::annotations::AnnotationState::from_path(None),
    );

    let view: super::DashboardView<'_> = state.view();
    assert_eq!(view.title, "Boundary");
    assert_eq!(view.mode, AppMode::Normal);
    assert_eq!(
        view.panels.len(),
        1,
        "spec panels are materialized at construction"
    );

    let mut state = state;
    let delta: super::AppDelta = state.dispatch(super::AppCommand::ToggleDebugBar);
    assert!(matches!(delta, super::AppDelta::None));
}
