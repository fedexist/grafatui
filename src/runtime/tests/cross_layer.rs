/*
 * Copyright 2026 Federico D'Ambrosio
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *     http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */

//! Rendering and dynamic-dashboard tests that cross the UI/export/Grafana
//! boundaries. They live in the controller layer so the lower layers never
//! need a test-only import of a module above them.

use crate::app::Theme;
use crate::app::{AppState, PanelRuntime, SeriesView, WorkspaceView};
use crate::dashboard::PanelSpec;
use crate::dashboard::panel::{GridUnit, PanelType};
use crate::prom::PromClient;
use crate::runtime::DashboardWorkspace;
use ratatui::layout::Rect;
use ratatui::{Terminal, backend::TestBackend};

fn test_app() -> AppState {
    AppState::new_test(
        PromClient::new("http://localhost:9090".to_string()),
        std::time::Duration::from_secs(300),
        std::time::Duration::from_secs(5),
        std::time::Duration::from_secs(1),
        "Test".to_string(),
        vec![],
        0,
        Theme::default(),
        "dashed-line".to_string(),
    )
}

fn graph_panel(title: &str) -> PanelRuntime {
    crate::app::test_runtime(title)
}

fn terminal_text(terminal: &Terminal<TestBackend>) -> String {
    let buffer = terminal.backend().buffer();
    let area = buffer.area;
    (area.y..area.bottom())
        .map(|y| {
            (area.x..area.right())
                .map(|x| buffer.cell((x, y)).unwrap().symbol())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn draw_contract_capture(app: &AppState, width: u16, height: u16, name: &str) -> String {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal
        .draw(|frame| {
            let _ = crate::ui::draw_ui(frame, &app.view());
        })
        .unwrap();
    if let Ok(root) = std::env::var("GRAFATUI_TABS_CAPTURE_DIR") {
        let directory = std::path::PathBuf::from(root).join(name);
        std::fs::create_dir_all(&directory).unwrap();
        crate::ui::capture_buffer(
            &terminal,
            &directory.join(format!("{name}-{width}x{height}.json")),
        );
    }
    terminal_text(&terminal)
}

fn v2_compatibility_app() -> AppState {
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("examples")
        .join("dashboards")
        .join("grafana_v2_compatibility.json");
    let dashboard = crate::grafana::load_grafana_dashboard(&path).unwrap();
    let skipped_panels = dashboard.spec.skipped_panels;
    let title = dashboard.spec.title;
    let panels = dashboard
        .spec
        .panels
        .into_iter()
        .map(|panel| {
            let series = match panel.panel_type {
                PanelType::Graph => vec![SeriesView {
                    query_index: 0,
                    name: "200".to_string(),
                    display_name: None,
                    value: Some(4.0),
                    points: vec![
                        (1_699_999_940.0, 1.0),
                        (1_699_999_970.0, 3.0),
                        (1_700_000_000.0, 4.0),
                    ],
                }],
                PanelType::Stat => vec![SeriesView {
                    query_index: 0,
                    name: "Memory".to_string(),
                    display_name: None,
                    value: Some(128.0),
                    points: vec![
                        (1_699_999_940.0, 120.0),
                        (1_699_999_970.0, 124.0),
                        (1_700_000_000.0, 128.0),
                    ],
                }],
                other => panic!("unexpected V2 example panel type: {other:?}"),
            };
            let spec = PanelSpec {
                grid: panel.grid.map(|grid| GridUnit {
                    x: grid.x,
                    y: grid.y,
                    w: grid.w,
                    h: grid.h,
                }),
                display_name_template: None,
                ..(*panel).clone()
            };
            let mut runtime = PanelRuntime::from_spec(
                crate::dashboard::PanelId::source(0),
                std::sync::Arc::new(spec),
            );
            runtime.data.series = series;
            runtime.data.last_samples = 3;
            runtime
        })
        .collect();
    let mut app = AppState::new_test(
        PromClient::new("http://127.0.0.1:9".to_string()),
        std::time::Duration::from_secs(60),
        std::time::Duration::from_secs(5),
        std::time::Duration::from_secs(5),
        format!("{title} (imported)"),
        panels,
        skipped_panels,
        Theme::default(),
        "dashed-line".to_string(),
    );
    app.time.set_view_end_ts(1_700_000_000);
    app
}

fn workspace_view<'a>(workspace: &'a DashboardWorkspace) -> WorkspaceView<'a> {
    WorkspaceView {
        active_index: workspace.active_index(),
        dashboard_count: workspace.dashboard_count(),
        titles: workspace.dashboard_titles(),
        dashboard: workspace.active().view(),
        status: None,
        recording: false,
    }
}

#[test]
fn workspace_title_shows_all_top_level_tabs_and_active_dashboard() {
    use crate::dashboard::DashboardLayout;

    let mut alpha = test_app();
    alpha.title = "Alpha".into();
    alpha.panels = vec![graph_panel("Alpha CPU")];
    alpha.reindex_panels_for_test();
    alpha.apply_layout(DashboardLayout::flat(1));
    let mut beta = test_app();
    beta.title = "Beta".into();
    beta.panels = vec![graph_panel("Beta Memory")];
    beta.reindex_panels_for_test();
    beta.apply_layout(DashboardLayout::flat(1));
    alpha.time.set_view_end_ts(1_783_080_000);
    beta.time.set_view_end_ts(1_783_080_000);
    let mut workspace = DashboardWorkspace::new_default(vec![alpha, beta]);
    let mut terminal = Terminal::new(TestBackend::new(100, 30)).unwrap();

    terminal
        .draw(|frame| {
            let _ = crate::ui::draw_workspace_ui(frame, &workspace_view(&workspace));
        })
        .unwrap();
    let initial = terminal_text(&terminal);
    assert!(initial.contains("* Alpha"));
    assert!(initial.contains("Beta"));
    assert!(initial.contains("Alpha CPU"));
    assert!(!initial.contains("Beta Memory"));
    if let Ok(directory) = std::env::var("GRAFATUI_MULTI_DASHBOARD_CAPTURE_DIR") {
        let directory = std::path::PathBuf::from(directory);
        std::fs::create_dir_all(&directory).unwrap();
        crate::ui::capture_buffer(&terminal, &directory.join("alpha-active-100x30.json"));
    }

    workspace.switch_next();
    terminal
        .draw(|frame| {
            let _ = crate::ui::draw_workspace_ui(frame, &workspace_view(&workspace));
        })
        .unwrap();
    let switched = terminal_text(&terminal);
    assert!(switched.contains("Alpha"));
    assert!(switched.contains("* Beta"));
    assert!(switched.contains("Beta Memory"));
    assert!(!switched.contains("Alpha CPU"));
    if let Ok(directory) = std::env::var("GRAFATUI_MULTI_DASHBOARD_CAPTURE_DIR") {
        let directory = std::path::PathBuf::from(directory);
        std::fs::create_dir_all(&directory).unwrap();
        crate::ui::capture_buffer(&terminal, &directory.join("beta-active-100x30.json"));
    }
}

#[test]
fn single_dashboard_workspace_keeps_the_legacy_screen() {
    let mut legacy_app = test_app();
    legacy_app.title = "Solo".into();
    let mut workspace_app = test_app();
    workspace_app.title = "Solo".into();
    let workspace_state = DashboardWorkspace::new_default(vec![workspace_app]);
    let mut legacy = Terminal::new(TestBackend::new(80, 24)).unwrap();
    let mut workspace = Terminal::new(TestBackend::new(80, 24)).unwrap();

    legacy
        .draw(|frame| {
            let _ = crate::ui::draw_ui(frame, &legacy_app.view());
        })
        .unwrap();
    workspace
        .draw(|frame| {
            let _ = crate::ui::draw_workspace_ui(frame, &workspace_view(&workspace_state));
        })
        .unwrap();

    assert_eq!(terminal_text(&workspace), terminal_text(&legacy));
}

#[test]
fn workspace_tabs_keep_the_active_dashboard_visible_when_narrow() {
    use crate::dashboard::DashboardLayout;

    let dashboards = ["Alpha", "Beta", "Gamma"]
        .into_iter()
        .map(|name| {
            let mut dashboard = test_app();
            dashboard.title = name.to_string();
            dashboard.panels = vec![graph_panel(&format!("{name} panel"))];
            dashboard.reindex_panels_for_test();
            dashboard.apply_layout(DashboardLayout::flat(1));
            dashboard.time.set_view_end_ts(1_783_080_000);
            dashboard
        })
        .collect();
    let mut workspace = DashboardWorkspace::new_default(dashboards);
    workspace.switch_next();
    workspace.switch_next();
    let mut terminal = Terminal::new(TestBackend::new(24, 16)).unwrap();

    terminal
        .draw(|frame| {
            let _ = crate::ui::draw_workspace_ui(frame, &workspace_view(&workspace));
        })
        .unwrap();
    let text = terminal_text(&terminal);
    assert!(text.contains("* Gamma"), "{text}");
    assert!(text.contains("Gamma — 5m"), "{text}");

    let titles = workspace.dashboard_titles();
    let geometry = crate::ui::tab_bar_geometry(
        ratatui::layout::Rect::new(0, 0, 24, 1),
        &titles,
        Some(workspace.active_index()),
        0,
    );
    assert!(
        geometry
            .segments
            .iter()
            .all(|segment| segment.rect.right() <= 24)
    );
    if let Ok(directory) = std::env::var("GRAFATUI_MULTI_DASHBOARD_CAPTURE_DIR") {
        let directory = std::path::PathBuf::from(directory);
        std::fs::create_dir_all(&directory).unwrap();
        crate::ui::capture_buffer(&terminal, &directory.join("gamma-active-24x16.json"));
    }
}

#[test]
fn tabs_render_empty_overflow_nested_and_scrolled_contracts() {
    use crate::dashboard::{
        DashboardItemId, DashboardLayout, DashboardLayoutItem, DashboardRow, DashboardTab,
        DashboardTabs, RowId, TabGroupId,
    };

    let mut empty = test_app();
    empty.time.set_view_end_ts(1_783_080_000);
    empty.apply_layout(DashboardLayout::new(vec![
        DashboardLayoutItem::Tabs(DashboardTabs::new(TabGroupId(0), vec![])),
        DashboardLayoutItem::Tabs(DashboardTabs::new(
            TabGroupId(1),
            vec![DashboardTab {
                title: "Empty".into(),
                children: vec![],
            }],
        )),
    ]));
    let empty_text = draw_contract_capture(&empty, 40, 12, "tabs-empty");
    assert!(empty_text.contains("No tabs"));
    assert!(empty_text.contains("No supported panels in this tab"));

    let overflow_id = TabGroupId(2);
    let mut overflow = test_app();
    overflow.time.set_view_end_ts(1_783_080_000);
    overflow.apply_layout(DashboardLayout::new(vec![DashboardLayoutItem::Tabs(
        DashboardTabs::new(
            overflow_id,
            ["Overview", "服务", "e\u{301}rrors", "Latency", "Final"]
                .into_iter()
                .map(|title| DashboardTab {
                    title: title.into(),
                    children: vec![],
                })
                .collect(),
        ),
    )]));
    overflow.layout.set_active_tab(overflow_id, 4);
    overflow
        .navigation
        .set_selected_item(Some(DashboardItemId::Tabs(overflow_id)));
    let overflow_text = draw_contract_capture(&overflow, 24, 12, "tabs-overflow");
    assert!(overflow_text.contains("<"));
    assert!(overflow_text.contains("* Final"));

    let outer_id = TabGroupId(3);
    let inner_id = TabGroupId(4);
    let mut nested = test_app();
    nested.time.set_view_end_ts(1_783_080_000);
    nested.panels = vec![graph_panel("Inactive")];
    nested.reindex_panels_for_test();
    nested.apply_layout(DashboardLayout::new(vec![DashboardLayoutItem::Tabs(
        DashboardTabs::new(
            outer_id,
            vec![
                DashboardTab {
                    title: "Nested".into(),
                    children: vec![DashboardLayoutItem::Tabs(DashboardTabs::new(
                        inner_id,
                        vec![
                            DashboardTab {
                                title: "First".into(),
                                children: vec![],
                            },
                            DashboardTab {
                                title: "Second".into(),
                                children: vec![DashboardLayoutItem::Row(DashboardRow::new(
                                    RowId(0),
                                    "Collapsed",
                                    true,
                                    false,
                                    vec![],
                                ))],
                            },
                        ],
                    ))],
                },
                DashboardTab {
                    title: "Other".into(),
                    children: vec![DashboardLayoutItem::panel(0)],
                },
            ],
        ),
    )]));
    nested.layout.set_active_tab(inner_id, 1);
    nested
        .navigation
        .set_selected_item(Some(DashboardItemId::Tabs(outer_id)));
    let nested_text = draw_contract_capture(&nested, 100, 40, "tabs-nested");
    assert!(nested_text.contains("* Nested Other"));
    assert!(nested_text.contains("First * Second"));
    assert!(nested_text.contains('▶'));
    assert!(nested_text.contains("Collapsed"));
    assert!(!nested_text.contains("Inactive"));

    let scroll_id = TabGroupId(5);
    let mut scrolled = test_app();
    scrolled.time.set_view_end_ts(1_783_080_000);
    scrolled.panels = vec![graph_panel("Above one"), graph_panel("Above two")];
    scrolled.reindex_panels_for_test();
    scrolled.apply_layout(DashboardLayout::new(vec![
        DashboardLayoutItem::panel(0),
        DashboardLayoutItem::panel(1),
        DashboardLayoutItem::Tabs(DashboardTabs::new(
            scroll_id,
            vec![DashboardTab {
                title: "Below".into(),
                children: vec![],
            }],
        )),
    ]));
    scrolled
        .navigation
        .set_selected_item(Some(DashboardItemId::Tabs(scroll_id)));
    crate::runtime::panel_scroll::scroll_selected_into_view(
        Rect::new(0, 0, 100, 12),
        &mut scrolled,
    );
    assert!(scrolled.document_scroll > 0);
    let scroll_text = draw_contract_capture(&scrolled, 100, 12, "tabs-scroll");
    assert!(scroll_text.contains("* Below"));
}

#[test]
fn imported_exact_value_mapping_renders_stat_text() {
    let path = std::env::temp_dir().join("grafatui-value-mapping-render.json");
    std::fs::write(
        &path,
        r#"{
            "title": "Mapped",
            "panels": [{
                "type": "stat",
                "title": "Service health",
                "targets": [{"expr": "up"}],
                "fieldConfig": {"defaults": {"mappings": [{
                    "type": "value",
                    "options": {"1": {"text": "Healthy"}}
                }]}}
            }]
        }"#,
    )
    .unwrap();
    let imported = crate::grafana::load_grafana_dashboard(&path).unwrap();
    std::fs::remove_file(path).unwrap();

    let mut app = test_app();
    let mut panel = graph_panel("Service health");
    panel.spec_mut().panel_type = PanelType::Stat;
    panel.spec_mut().display = imported.spec.panels[0].display.clone();
    panel.data.series = vec![SeriesView {
        query_index: 0,
        name: "up".to_string(),
        display_name: None,
        value: Some(1.0),
        points: vec![(1_700_000_000.0, 1.0)],
    }];
    app.panels = vec![panel];
    app.reindex_panels_for_test();
    app.apply_layout(crate::dashboard::DashboardLayout::flat(1));
    assert_eq!(app.panels[0].data.series[0].value, Some(1.0));

    let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
    terminal
        .draw(|frame| {
            let _ = crate::ui::draw_ui(frame, &app.view());
        })
        .unwrap();

    let text = terminal_text(&terminal);
    assert!(text.contains("Service health"), "{text}");
    assert!(text.contains("Healthy"), "{text}");
    assert!(!text.contains("1.00"), "{text}");

    if let Ok(root) = std::env::var("GRAFATUI_VALUE_MAPPING_CAPTURE_DIR") {
        let directory = std::path::PathBuf::from(root);
        std::fs::create_dir_all(&directory).unwrap();
        crate::ui::capture_buffer(&terminal, &directory.join("mapped-stat-80x24.json"));
    }
}

#[test]
fn v2_example_fixed_grid_renders_at_supported_viewports() {
    for (width, height) in [(120, 30), (80, 24)] {
        let app = v2_compatibility_app();
        assert_eq!(app.panels.len(), 2);
        assert_eq!(app.selected_panel_index(), Some(0));
        assert_eq!(app.skipped_panels, 0);
        assert_eq!(app.panels[0].spec.panel_type, PanelType::Graph);
        assert_eq!(app.panels[1].spec.panel_type, PanelType::Stat);
        assert_eq!(
            app.panels[0]
                .spec
                .grid
                .map(|grid| (grid.x, grid.y, grid.w, grid.h)),
            Some((0, 0, 16, 8))
        );
        assert_eq!(
            app.panels[1]
                .spec
                .grid
                .map(|grid| (grid.x, grid.y, grid.w, grid.h)),
            Some((16, 0, 8, 8))
        );

        let rects = crate::ui::visible_panel_rects(Rect::new(0, 0, width, height), &app.view());
        assert_eq!(rects.len(), 2);
        assert_eq!((rects[0].1, rects[1].1), (0, 1));
        let (left, right) = (rects[0].0, rects[1].0);
        assert_eq!(left.y, right.y);
        assert_eq!(left.height, right.height);
        assert_eq!(left.width, right.width * 2);
        assert!(left.right() <= right.x);

        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal
            .draw(|frame| {
                let _ = crate::ui::draw_ui(frame, &app.view());
            })
            .unwrap();
        let text = terminal_text(&terminal);
        assert!(text.contains("HTTP Request Rate by Status Code"));
        assert!(text.contains("Process Resident"));
        assert!(text.contains("panels=2 (skipped 0)"));
        assert!(!text.contains("No panels"));
        assert!(!text.contains("panic"));
        assert_eq!(
            terminal
                .backend()
                .buffer()
                .cell((left.x, left.y))
                .unwrap()
                .fg,
            app.theme.border_selected
        );
        assert_eq!(
            terminal
                .backend()
                .buffer()
                .cell((right.x, right.y))
                .unwrap()
                .fg,
            app.theme.border
        );
    }
}

#[test]
fn export_status_stays_visible_in_a_narrow_footer() {
    let app = v2_compatibility_app();
    let selected = app.navigation.selected_item().clone();
    let workspace = DashboardWorkspace::new_default(vec![app]);
    let view = WorkspaceView {
        active_index: 0,
        dashboard_count: 1,
        titles: workspace.dashboard_titles(),
        dashboard: workspace.active().view(),
        status: Some("Export failed: disk full"),
        recording: false,
    };
    let mut terminal = Terminal::new(TestBackend::new(52, 12)).unwrap();

    terminal
        .draw(|frame| {
            let _ = crate::ui::draw_workspace_ui(frame, &view);
        })
        .unwrap();

    assert!(terminal_text(&terminal).contains("Export failed: disk full"));
    assert_eq!(workspace.active().navigation.selected_item(), selected);
    if let Ok(path) = std::env::var("GRAFATUI_EXPORT_STATUS_CAPTURE") {
        crate::ui::capture_buffer(&terminal, std::path::Path::new(&path));
    }
}

#[test]
fn stat_displays_iec_units() {
    let mut app = test_app();
    let mut panel = graph_panel("Service");
    panel.spec_mut().panel_type = PanelType::Stat;
    panel.spec_mut().display.unit = Some("bytes".into());
    panel.spec_mut().display.decimals = Some(1);
    panel.data.series = vec![SeriesView {
        query_index: 0,
        name: "up".into(),
        display_name: None,
        value: Some(1536.),
        points: vec![(1_700_000_000., 1536.)],
    }];
    app.panels = vec![panel];
    app.reindex_panels_for_test();
    app.apply_layout(crate::dashboard::DashboardLayout::flat(1));
    assert_eq!(app.panels[0].data.series[0].value, Some(1536.));
    let text = draw_contract_capture(&app, 80, 24, "units");
    assert!(
        text.contains("1.5KiB") && text.contains("Service"),
        "{text}"
    );
}

#[test]
fn imported_range_renders_stat_and_svg() {
    let path = std::env::temp_dir().join("grafatui-range-render.json");
    std::fs::write(
        &path,
        r#"{
            "title": "Mapped",
            "panels": [{
                "type": "stat",
                "title": "Service",
                "targets": [{"expr": "up"}],
                "fieldConfig": {"defaults": {"mappings": [{
                    "type": "range",
                    "options": {"from":0,"to":1,"result": {"text": "Healthy"}}
                }]}}
            }]
        }"#,
    )
    .unwrap();
    let imported = crate::grafana::load_grafana_dashboard(&path).unwrap();
    std::fs::remove_file(path).unwrap();

    let mut app = test_app();
    let mut panel = graph_panel("Service");
    panel.spec_mut().panel_type = PanelType::Stat;
    panel.spec_mut().display = imported.spec.panels[0].display.clone();
    panel.data.series = vec![SeriesView {
        query_index: 0,
        name: "up".to_string(),
        display_name: None,
        value: Some(1.0),
        points: vec![(1_700_000_000.0, 1.0)],
    }];
    app.panels = vec![panel];
    app.reindex_panels_for_test();
    app.apply_layout(crate::dashboard::DashboardLayout::flat(1));
    assert_eq!(app.panels[0].data.series[0].value, Some(1.0));

    let text = draw_contract_capture(&app, 80, 24, "ranges");
    assert!(text.contains("Healthy") && text.contains("Service"));
    assert!(crate::export::render_svg(&app.view(), Rect::new(0, 0, 80, 24)).contains("Healthy"));
}

#[tokio::test]
async fn variable_picker_applies_only_on_enter() {
    use crate::runtime::{InputAction, input::handle_key};
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    for (width, height) in [(80, 24), (36, 10)] {
        let imported = crate::grafana::load_grafana_dashboard(std::path::Path::new(
            "tests/fixtures/picker.json",
        ))
        .unwrap();
        let mut app = test_app();
        app.time.set_view_end_ts(1_700_000_000);
        app.title = imported.spec.title;
        app.panels = vec![graph_panel("Service")];
        app.reindex_panels_for_test();
        app.apply_layout(crate::dashboard::DashboardLayout::flat(1));
        app.install_variables(
            imported.spec.variables,
            imported.spec.initial_values,
            Default::default(),
        );
        let size = ratatui::layout::Size::new(width, height);
        for (code, name, focused) in [
            (KeyCode::Char('V'), "open", "alpha"),
            (KeyCode::Down, "focus", "beta"),
            (KeyCode::Enter, "applied", ""),
        ] {
            let action = handle_key(KeyEvent::new(code, KeyModifiers::NONE), size, &mut app)
                .await
                .unwrap();
            let applied = code == KeyCode::Enter;
            assert_eq!(matches!(action, InputAction::Refresh), applied);
            assert_eq!(
                app.variables.scope_values(0)["host"],
                if applied { "beta" } else { "alpha" }
            );
            assert_eq!(
                app.mode,
                if applied {
                    crate::app::AppMode::Normal
                } else {
                    crate::app::AppMode::Variables
                }
            );
            if !applied {
                let field = app.view().picker.field().unwrap();
                assert_eq!(field.options[field.visible[field.cursor]].value, focused);
            }
            let text = draw_contract_capture(&app, width, height, name);
            if applied {
                assert!(
                    !text.contains("Variables") && text.contains("Service"),
                    "{text}"
                );
            } else {
                for required in [
                    "Variables",
                    "host",
                    "alpha",
                    "beta",
                    "Enter",
                    &format!("› {focused}"),
                ] {
                    assert!(text.contains(required), "{required}: {text}");
                }
            }
        }
        assert!(matches!(
            handle_key(
                KeyEvent::new(KeyCode::Char('q'), KeyModifiers::NONE),
                size,
                &mut app
            )
            .await
            .unwrap(),
            InputAction::Quit
        ));
    }
}

#[tokio::test]
async fn picker_empty_filter_does_not_refresh_and_escape_discards_edits() {
    use crate::runtime::{InputAction, input::handle_key};
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    let imported =
        crate::grafana::load_grafana_dashboard(std::path::Path::new("tests/fixtures/picker.json"))
            .unwrap();
    let mut app = test_app();
    app.install_variables(
        imported.spec.variables,
        imported.spec.initial_values,
        Default::default(),
    );
    for code in [
        KeyCode::Char('V'),
        KeyCode::Char('z'),
        KeyCode::Enter,
        KeyCode::Backspace,
        KeyCode::Down,
        KeyCode::Esc,
    ] {
        assert_eq!(
            handle_key(
                KeyEvent::new(code, KeyModifiers::NONE),
                ratatui::layout::Size::new(80, 24),
                &mut app
            )
            .await
            .unwrap(),
            InputAction::Redraw
        );
    }
    assert_eq!(app.mode, crate::app::AppMode::Normal);
    assert_eq!(app.variables.scope_values(0)["host"], "alpha");
}

#[tokio::test]
async fn open_picker_receives_first_query_options_without_reopening() {
    use crate::app::AppMode;
    use crate::runtime::{InputAction, input::handle_key};
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    let (url, _) = super::state_workspace::mock_prometheus(
        |_| r#"{"status":"success","data":["vllm-10:8000","vllm-2:8000","vllm-2:8000"]}"#,
    )
    .await;
    for (width, height, filtered) in [(36, 10, true), (80, 24, false)] {
        let imported = crate::grafana::load_grafana_dashboard(std::path::Path::new(
            "examples/demo/vllm_demo.json",
        ))
        .unwrap();
        let mut app = test_app();
        app.time.set_view_end_ts(1_700_000_000);
        app.install_variables(
            imported.spec.variables,
            imported.spec.initial_values,
            Default::default(),
        );
        let mut snapshot = app.refresh_snapshot();
        snapshot.prometheus = PromClient::new(url.clone());
        snapshot.end_ts = 1_700_000_000;
        let size = ratatui::layout::Size::new(width, height);
        let key = |code| KeyEvent::new(code, KeyModifiers::NONE);
        let draw = |app: &AppState, name| draw_contract_capture(app, width, height, name);
        handle_key(key(KeyCode::Char('V')), size, &mut app)
            .await
            .unwrap();
        assert_eq!(app.mode, AppMode::Variables);
        assert_eq!(app.view().picker.field().unwrap().options.len(), 1);
        assert!(draw(&app, "pending").contains("› [x] All"));
        if filtered {
            handle_key(key(KeyCode::Char('2')), size, &mut app)
                .await
                .unwrap();
            assert!(draw(&app, "filtering").contains("No matches"));
        }
        app.apply_refresh_completion(snapshot.execute().await);
        assert_eq!(app.mode, AppMode::Variables);
        assert_eq!(app.variables.scope_values(0)["instance"], ".*");
        let field = app.view().picker.field().unwrap();
        assert_eq!(
            field
                .options
                .iter()
                .map(|o| o.value.as_str())
                .collect::<Vec<_>>(),
            ["$__all", "vllm-2:8000", "vllm-10:8000"]
        );
        assert_eq!(field.selected, ["$__all"]);
        assert_eq!(field.cursor, 0);
        let loaded = draw(&app, "loaded");
        assert!(
            loaded.contains("Variables")
                && loaded.contains("Enter")
                && loaded.contains("vllm-2:8000")
        );
        if filtered {
            assert_eq!(field.filter, "2");
            assert!(
                loaded.contains("Filter: 2")
                    && loaded.contains("› [ ] vllm-2:8000")
                    && !loaded.contains("vllm-1")
            );
        } else {
            assert!(
                loaded.contains("› [x] All")
                    && loaded.find("vllm-2:8000").unwrap() < loaded.find("vllm-10:8000").unwrap()
            );
            handle_key(key(KeyCode::Down), size, &mut app)
                .await
                .unwrap();
            assert_eq!(app.view().picker.field().unwrap().cursor, 1);
            assert!(draw(&app, "moved").contains("› [ ] vllm-2:8000"));
        }
        assert_eq!(
            handle_key(key(KeyCode::Enter), size, &mut app)
                .await
                .unwrap(),
            InputAction::Refresh
        );
        assert_eq!(
            app.variables.lookup(0, "instance").unwrap().values,
            ["vllm-2:8000"]
        );
        assert_eq!(app.mode, AppMode::Normal);
        assert!(!draw(&app, "closed").contains("Variables"));
        assert_eq!(
            handle_key(key(KeyCode::Char('q')), size, &mut app)
                .await
                .unwrap(),
            InputAction::Quit
        );
    }
}
