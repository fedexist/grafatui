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

//! Workspace and controller regressions for application state. These tests
//! span app state, runtime orchestration, UI geometry and event handling, so
//! runtime is their owner; no app-side test reaches upward into runtime or ui.

use crate::annotations::{
    AnnotationProvider, AnnotationRefreshContext, AnnotationSnapshot, ProviderFuture, ProviderPoll,
};
use crate::app::Theme;
use crate::app::refresh::{RefreshCompletion, RefreshPanelData};
use crate::app::{AppMode, AppState, PanelRuntime, SeriesView, YAxisMode};
use crate::dashboard::panel::{PanelType, QueryMode};
use crate::dashboard::{
    DashboardItemId, DashboardLayout, DashboardLayoutItem, DashboardRow, RowId,
};
use crate::prom;
use crate::runtime::workspace::{
    DashboardRefreshTask, DashboardWorkspace, MAX_CONCURRENT_DASHBOARD_REFRESHES,
    RefreshTaskCompletion,
};
use crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::{Barrier, Notify};

fn temp_annotation_path(name: &str) -> std::path::PathBuf {
    let suffix = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    std::env::temp_dir().join(format!(
        "grafatui-app-{name}-{}-{suffix}.jsonl",
        std::process::id()
    ))
}

fn create_test_app() -> AppState {
    AppState::new_test(
        prom::PromClient::new("http://localhost:9090".to_string()),
        Duration::from_secs(3600),
        Duration::from_secs(60),
        Duration::from_millis(1000),
        "Test".to_string(),
        vec![],
        0,
        Theme::default(),
        "dashed".to_string(),
    )
}

/// Builds an explicit completion whose data would be visible if applied.
fn explicit_refresh_data(app: &AppState) -> RefreshCompletion {
    let panels = app
        .panels
        .iter()
        .enumerate()
        .map(|(index, panel)| RefreshPanelData {
            id: panel.id.clone(),
            spec: panel.spec.clone(),
            data: {
                let mut data = panel.data.clone();
                if index == 0 {
                    data.series = vec![SeriesView {
                        query_index: 0,
                        name: "injected".into(),
                        display_name: None,
                        value: Some(42.0),
                        points: vec![(1.0, 2.0)],
                    }];
                    data.last_error = Some("injected error".into());
                    data.last_url = Some("http://injected".into());
                    data.last_samples = 1;
                }
                data
            },
        })
        .collect();
    RefreshCompletion {
        panels,
        variables: app.variables.clone(),
        variable_report: Default::default(),
        dynamic: app.dynamic.clone(),
        layout: app.layout.clone(),
        annotation: None,
        view_end_ts: 1,
        completed_at: Instant::now(),
        error: None,
    }
}

/// Installs variable declarations and the runtime constructed from them.
fn install_variables(
    app: &mut AppState,
    declarations: crate::dashboard::VariableDeclarations,
    initial_values: HashMap<String, String>,
) {
    app.install_variables(declarations, initial_values, HashMap::new());
}

/// Installs classic (flat) query variables with no startup values.
fn install_classic_variables(app: &mut AppState, classic: Vec<crate::dashboard::QueryVariable>) {
    install_variables(
        app,
        crate::dashboard::VariableDeclarations {
            classic,
            ..Default::default()
        },
        HashMap::new(),
    );
}

async fn workspace_regression_wait_for_workspace(workspace: &mut DashboardWorkspace) {
    tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            if !workspace
                .collect_completed_refreshes()
                .await
                .unwrap()
                .is_empty()
            {
                break;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .expect("workspace refresh should finish");
}

fn test_panel(title: &str, panel_type: PanelType) -> PanelRuntime {
    let mut panel = crate::app::test_runtime(title);
    panel.spec_mut().panel_type = panel_type;
    panel
}

fn row_test_layout(parent_collapsed: bool) -> DashboardLayout {
    DashboardLayout::new(vec![DashboardLayoutItem::Row(DashboardRow::new(
        RowId(0),
        "Parent",
        parent_collapsed,
        false,
        vec![
            DashboardLayoutItem::panel(0),
            DashboardLayoutItem::Row(DashboardRow::new(
                RowId(1),
                "Nested",
                true,
                false,
                vec![DashboardLayoutItem::panel(1)],
            )),
        ],
    ))])
}

fn row_test_app() -> AppState {
    let mut app = create_test_app();
    app.panels = vec![
        test_panel("Visible", PanelType::Graph),
        test_panel("Nested hidden", PanelType::Graph),
    ];
    app.reindex_panels_for_test();
    app.apply_layout(row_test_layout(false));
    app
}

fn row_test_app_with_queries(base_url: &str) -> AppState {
    let mut app = create_test_app();
    app.prometheus = prom::PromClient::new(base_url.to_string());
    app.panels = vec![
        test_panel("Visible", PanelType::Graph),
        test_panel("Nested hidden", PanelType::Graph),
    ];
    app.reindex_panels_for_test();
    for panel in &mut app.panels {
        panel.spec_mut().exprs = vec!["up".to_string()];
        panel.spec_mut().legends = vec![None];
        panel.spec_mut().query_modes = vec![QueryMode::Range];
    }
    app.apply_layout(row_test_layout(true));
    app
}

/// Serves Prometheus API requests from `respond` until the test ends,
/// recording each request target.
pub(super) async fn mock_prometheus(
    respond: fn(&str) -> &'static str,
) -> (String, Arc<std::sync::Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let requests = Arc::new(std::sync::Mutex::new(Vec::new()));
    let recorded = Arc::clone(&requests);
    tokio::spawn(async move {
        loop {
            let (mut socket, _) = listener.accept().await.unwrap();
            let recorded = Arc::clone(&recorded);
            tokio::spawn(async move {
                let mut request = Vec::new();
                let mut chunk = [0_u8; 1024];
                while !request.windows(4).any(|window| window == b"\r\n\r\n") {
                    let read = socket.read(&mut chunk).await.unwrap();
                    if read == 0 {
                        return;
                    }
                    request.extend_from_slice(&chunk[..read]);
                }
                let request = String::from_utf8_lossy(&request);
                let target = request.split_whitespace().nth(1).unwrap_or("").to_string();
                let body = respond(&target);
                recorded.lock().unwrap().push(target);
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body,
                );
                socket.write_all(response.as_bytes()).await.unwrap();
            });
        }
    });
    (format!("http://{address}"), requests)
}

fn successful_matrix(_: &str) -> &'static str {
    r#"{"status":"success","data":{"resultType":"matrix","result":[{"metric":{"job":"api"},"values":[[1700000000,"1"],[1700000060,"2"]]}]}}"#
}

fn variable_values(target: &str) -> &'static str {
    if target.starts_with("/api/v1/label/") {
        r#"{"status":"success","data":["api"]}"#
    } else {
        r#"{"status":"success","data":{"resultType":"matrix","result":[]}}"#
    }
}

#[derive(Debug)]
struct BlockedProvider(Arc<Notify>);

impl AnnotationProvider for BlockedProvider {
    fn refresh<'a>(&'a mut self, _context: &'a AnnotationRefreshContext) -> ProviderFuture<'a> {
        let release = Arc::clone(&self.0);
        Box::pin(async move {
            release.notified().await;
            ProviderPoll::Loaded(AnnotationSnapshot::new(vec![
                crate::annotations::test_event_at(0.0, "stale"),
            ]))
        })
    }
}

#[tokio::test]
async fn workspace_regression_workspace_manual_refresh_updates_range_variables() {
    tokio::task::LocalSet::new()
        .run_until(async {
            let (url, requests) = mock_prometheus(variable_values).await;
            let mut app = create_test_app();
            app.prometheus = prom::PromClient::new(url);
            install_classic_variables(
                &mut app,
                vec![
                    crate::dashboard::QueryVariable {
                        name: "range".into(),
                        query: "label_values(range)".into(),
                        regex: None,
                        sort: Default::default(),
                        query_path: "fixture.time.range()".into(),
                        refresh: crate::dashboard::VariableRefreshPolicy::OnTimeRangeChange,
                    },
                    crate::dashboard::QueryVariable {
                        name: "load".into(),
                        query: "label_values(load)".into(),
                        regex: None,
                        sort: Default::default(),
                        query_path: "fixture.load".into(),
                        refresh: crate::dashboard::VariableRefreshPolicy::OnLoad,
                    },
                ],
            );
            let mut workspace = DashboardWorkspace::new_default(vec![app]);
            assert!(workspace.start_due_refreshes());
            workspace_regression_wait_for_workspace(&mut workspace).await;
            workspace.active_mut().last_refresh = Instant::now() - Duration::from_secs(10);
            assert!(workspace.start_due_refreshes());
            workspace_regression_wait_for_workspace(&mut workspace).await;
            for key in ['r', '+'] {
                crate::runtime::event_loop::handle_event(
                    Event::Key(KeyEvent::new(KeyCode::Char(key), KeyModifiers::NONE)),
                    ratatui::layout::Rect::new(0, 0, 80, 24),
                    &mut workspace,
                )
                .await
                .unwrap();
                assert!(workspace.start_due_refreshes());
                workspace_regression_wait_for_workspace(&mut workspace).await;
            }
            let count = requests
                .lock()
                .unwrap()
                .iter()
                .filter(|request| request.starts_with("/api/v1/label/range/"))
                .count();
            assert_eq!(
                count, 3,
                "initial, manual and range changes refresh variables; periodic ticks do not"
            );
            assert_eq!(
                requests
                    .lock()
                    .unwrap()
                    .iter()
                    .filter(|request| request.starts_with("/api/v1/label/load/"))
                    .count(),
                1
            );
        })
        .await;
}

#[tokio::test]

async fn workspace_regression_row_expansion_returns_before_network_reply() {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let mut app = row_test_app_with_queries(&format!("http://{}", listener.local_addr().unwrap()));
    let result = tokio::time::timeout(
        Duration::from_millis(100),
        crate::runtime::input::handle_key(
            KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE),
            ratatui::layout::Size::new(80, 24),
            &mut app,
        ),
    )
    .await;
    assert!(
        result.is_ok(),
        "row expansion blocks inside the input handler waiting for Prometheus"
    );
}

#[tokio::test]
async fn workspace_regression_mouse_click_uses_rendered_row_position() {
    use crossterm::event::{KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
    use ratatui::{Terminal, backend::TestBackend, layout::Rect};
    let mut app = row_test_app();
    app.apply_layout(row_test_layout(true));
    let mut workspace = DashboardWorkspace::new_default(vec![app, create_test_app()]);
    let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
    terminal
        .draw(|frame| {
            let _ = crate::ui::draw_workspace_ui(
                frame,
                &crate::runtime::WorkspaceView::from_workspace(&workspace),
            );
        })
        .unwrap();
    let row =
        crate::ui::visible_dashboard_rects(Rect::new(0, 1, 80, 23), &workspace.active().view())
            .into_iter()
            .find(|item| item.id == DashboardItemId::Row(RowId(0)))
            .unwrap();
    let disclosure = row.disclosure_rect.unwrap();
    assert_eq!(
        terminal
            .backend()
            .buffer()
            .cell((row.rect.x, row.rect.y))
            .unwrap()
            .symbol(),
        "▶"
    );
    crate::runtime::event_loop::handle_event(
        crossterm::event::Event::Mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: disclosure.x,
            row: disclosure.y,
            modifiers: KeyModifiers::NONE,
        }),
        Rect::new(0, 0, 80, 24),
        &mut workspace,
    )
    .await
    .unwrap();
    assert!(
        !workspace.active().layout.row(RowId(0)).unwrap().collapsed,
        "clicking the displayed row disclosure at {},{} must expand it",
        disclosure.x,
        disclosure.y
    );
}

#[test]
fn workspace_tab_switching_wraps_and_preserves_dashboard_state() {
    let mut alpha = create_test_app();
    alpha.title = "Alpha".into();
    alpha.time.set_range(Duration::from_secs(60));
    alpha.variables.set_classic_value("cluster", "west");
    let mut beta = create_test_app();
    beta.title = "Beta".into();
    beta.time.set_range(Duration::from_secs(300));
    beta.variables.set_classic_value("cluster", "east");
    let mut workspace = DashboardWorkspace::new_default(vec![alpha, beta]);

    assert_eq!(workspace.active_index(), 0);
    assert_eq!(workspace.active().title, "Alpha");
    workspace.switch_next();
    assert_eq!(workspace.active_index(), 1);
    assert_eq!(workspace.active().title, "Beta");
    workspace
        .active_mut()
        .time
        .set_range(Duration::from_secs(900));
    workspace.switch_previous();
    assert_eq!(workspace.active_index(), 0);
    assert_eq!(workspace.active().time.range(), Duration::from_secs(60));
    assert_eq!(
        workspace.active().variables.classic_value("cluster"),
        Some("west")
    );
    workspace.switch_previous();
    assert_eq!(workspace.active().title, "Beta");
    assert_eq!(workspace.active().time.range(), Duration::from_secs(900));
    assert_eq!(
        workspace.active().variables.classic_value("cluster"),
        Some("east")
    );
}

#[tokio::test]
async fn workspace_refresh_preserves_navigation_and_display_edits() {
    tokio::task::LocalSet::new()
        .run_until(async {
            let (url, requests) = mock_prometheus(successful_matrix).await;
            let release = Arc::new(Notify::new());
            let mut app = create_test_app();
            app.prometheus = prom::PromClient::new(url);
            app.panels = ["First", "Second"]
                .into_iter()
                .map(|title| {
                    let mut panel = test_panel(title, PanelType::Graph);
                    panel.spec_mut().exprs = vec!["up".into()];
                    panel.spec_mut().legends = vec![Some("api".into())];
                    panel.spec_mut().query_modes = vec![QueryMode::Range];
                    panel.data.series = vec![SeriesView {
                        query_index: 0,
                        name: "api".into(),
                        display_name: None,
                        value: Some(0.0),
                        points: vec![],
                    }];
                    panel
                })
                .collect();
            app.reindex_panels_for_test();
            app.apply_layout(DashboardLayout::flat(2));
            app.annotations = crate::annotations::AnnotationState::from_provider(Some(Box::new(
                BlockedProvider(Arc::clone(&release)),
            )));
            let mut workspace = DashboardWorkspace::new_default(vec![app]);
            workspace.start_due_refreshes();
            tokio::time::timeout(Duration::from_secs(1), async {
                while requests.lock().unwrap().is_empty() {
                    tokio::task::yield_now().await;
                }
            })
            .await
            .unwrap();
            let app = workspace.active_mut();
            app.navigation
                .set_selected_item(Some(DashboardItemId::panel(1)));
            app.mode = AppMode::Inspect;
            app.time.set_cursor(123.0);
            app.view_options.set_debug_bar(true);
            app.panels[1].view.y_axis_mode = YAxisMode::ZeroBased;
            app.panels[1].set_series_visible(0, false);
            workspace
                .slot_mut(0)
                .status
                .set_export_status("latest export");
            release.notify_one();
            workspace_regression_wait_for_workspace(&mut workspace).await;
            let app = workspace.active();
            assert_eq!(app.panels[1].data.series[0].value, Some(2.0));
            assert_eq!(
                app.navigation.selected_item(),
                Some(DashboardItemId::panel(1))
            );
            assert_eq!(app.mode, AppMode::Inspect);
            assert_eq!(app.time.cursor_x(), Some(123.0));
            assert!(app.view_options.debug_bar());
            assert_eq!(app.panels[1].view.y_axis_mode, YAxisMode::ZeroBased);
            assert!(!app.panels[1].series_visible_at(0));
            assert_eq!(
                workspace.slot(0).status.export_status(),
                Some("latest export")
            );
        })
        .await;
}

#[tokio::test]
async fn workspace_activation_keeps_superseded_manual_refresh_policy() {
    tokio::task::LocalSet::new()
        .run_until(async {
            let (url, requests) = mock_prometheus(variable_values).await;
            let mut app = create_test_app();
            app.prometheus = prom::PromClient::new(url);
            install_classic_variables(
                &mut app,
                vec![crate::dashboard::QueryVariable {
                    name: "range".into(),
                    query: "label_values(range)".into(),
                    regex: None,
                    sort: Default::default(),
                    query_path: "fixture.time.range()".into(),
                    refresh: crate::dashboard::VariableRefreshPolicy::OnTimeRangeChange,
                }],
            );
            app.apply_layout(DashboardLayout::new(vec![DashboardLayoutItem::Row(
                DashboardRow::new(RowId(0), "Empty row", true, false, vec![]),
            )]));
            app.refresh_initial().await.unwrap();
            let release = Arc::new(Notify::new());
            app.annotations = crate::annotations::AnnotationState::from_provider(Some(Box::new(
                BlockedProvider(Arc::clone(&release)),
            )));
            let mut workspace = DashboardWorkspace::new_default(vec![app]);
            let viewport = ratatui::layout::Rect::new(0, 0, 80, 24);
            crate::runtime::event_loop::handle_event(
                Event::Key(KeyEvent::new(KeyCode::Char('r'), KeyModifiers::NONE)),
                viewport,
                &mut workspace,
            )
            .await
            .unwrap();
            assert!(workspace.start_due_refreshes());
            tokio::time::timeout(Duration::from_secs(1), async {
                while requests.lock().unwrap().len() < 2 {
                    tokio::task::yield_now().await;
                }
            })
            .await
            .unwrap();
            crate::runtime::event_loop::handle_event(
                Event::Key(KeyEvent::new(KeyCode::Right, KeyModifiers::NONE)),
                viewport,
                &mut workspace,
            )
            .await
            .unwrap();
            release.notify_one();
            workspace_regression_wait_for_workspace(&mut workspace).await;
            assert!(workspace.start_due_refreshes());
            release.notify_one();
            workspace_regression_wait_for_workspace(&mut workspace).await;
            assert_eq!(
                requests
                    .lock()
                    .unwrap()
                    .iter()
                    .filter(|request| request.starts_with("/api/v1/label/range/"))
                    .count(),
                3,
                "activation must not downgrade the pending manual request to a tick"
            );
        })
        .await;
}

#[tokio::test]
async fn workspace_refresh_maps_live_selection_to_repeated_panel_identity() {
    use crate::dashboard::{
        AutoGridBehavior, DashboardAutoGrid, QueryVariable, SavedSelection, VariableDeclaration,
        VariableDeclarations, VariableOption, VariableScope, test_items,
    };
    fn changed_node(target: &str) -> &'static str {
        if target.starts_with("/api/v1/label/") {
            r#"{"status":"success","data":["b"]}"#
        } else {
            successful_matrix(target)
        }
    }
    tokio::task::LocalSet::new()
        .run_until(async {
            let (url, requests) = mock_prometheus(changed_node).await;
            let mut app = create_test_app();
            app.prometheus = prom::PromClient::new(url);
            let mut panel = test_panel("Load $node", PanelType::Graph);
            panel.spec_mut().exprs = vec!["up{node=\"$node\"}".into()];
            panel.spec_mut().legends = vec![Some("api".into())];
            panel.spec_mut().query_modes = vec![QueryMode::Range];
            app.panels = vec![panel];
            app.reindex_panels_for_test();
            let node = VariableDeclaration {
                picker: None,
                name: "node".into(),
                all: false,
                all_value: None,
                repeatable: true,
                query: Some(QueryVariable {
                    name: "node".into(),
                    query: "label_values(node)".into(),
                    regex: None,
                    sort: Default::default(),
                    query_path: "fixture.node".into(),
                    refresh: crate::dashboard::VariableRefreshPolicy::OnTimeRangeChange,
                }),
                saved: SavedSelection {
                    values: vec!["a".into(), "b".into()],
                    texts: vec!["a".into(), "b".into()],
                    options: ["a", "b"]
                        .into_iter()
                        .map(|v| VariableOption {
                            value: v.into(),
                            text: v.into(),
                        })
                        .collect(),
                },
            };
            install_variables(
                &mut app,
                VariableDeclarations {
                    scopes: vec![VariableScope {
                        parent: None,
                        variables: vec![node],
                    }],
                    panel_scopes: vec![0],
                    classic: vec![],
                },
                HashMap::new(),
            );
            let mut grid = DashboardAutoGrid {
                options: Default::default(),
                items: test_items(vec![0]),
            };
            grid.items[0].behavior = AutoGridBehavior {
                repeat: Some("node".into()),
                ..Default::default()
            };
            app.apply_layout(DashboardLayout::new(vec![DashboardLayoutItem::AutoGrid(
                grid,
            )]));
            app.configure_dynamic();
            app.variables.mark_loaded();
            let release = Arc::new(Notify::new());
            app.annotations = crate::annotations::AnnotationState::from_provider(Some(Box::new(
                BlockedProvider(Arc::clone(&release)),
            )));
            let mut workspace = DashboardWorkspace::new_default(vec![app]);
            workspace.request_active_refresh();
            workspace.start_due_refreshes();
            tokio::time::timeout(Duration::from_secs(1), async {
                while requests.lock().unwrap().len() < 2 {
                    tokio::task::yield_now().await;
                }
            })
            .await
            .unwrap();
            let selected = workspace.active_mut().panels[1].id.clone();
            workspace
                .active_mut()
                .navigation
                .set_selected_item(Some(DashboardItemId::Panel(selected)));
            workspace.active_mut().panels[1].view.y_axis_mode = YAxisMode::ZeroBased;
            release.notify_one();
            workspace_regression_wait_for_workspace(&mut workspace).await;
            assert_eq!(workspace.active().panels.len(), 1);
            assert_eq!(workspace.active().panels[0].spec.title, "Load b");
            assert_eq!(workspace.active().selected_panel_index(), Some(0));
            assert_eq!(
                workspace.active().panels[0].view.y_axis_mode,
                YAxisMode::ZeroBased
            );
        })
        .await;
}

#[derive(Debug)]
struct DashboardRefreshBarrier(Arc<Barrier>);

impl AnnotationProvider for DashboardRefreshBarrier {
    fn refresh<'a>(&'a mut self, _context: &'a AnnotationRefreshContext) -> ProviderFuture<'a> {
        let barrier = Arc::clone(&self.0);
        Box::pin(async move {
            barrier.wait().await;
            ProviderPoll::Loaded(AnnotationSnapshot::new(Vec::new()))
        })
    }
}

#[tokio::test]
async fn workspace_refreshes_inactive_dashboards_concurrently() {
    tokio::task::LocalSet::new()
        .run_until(async {
            let barrier = Arc::new(Barrier::new(2));
            let mut alpha = create_test_app();
            alpha.title = "Alpha".into();
            alpha.annotations = crate::annotations::AnnotationState::from_provider(Some(Box::new(
                DashboardRefreshBarrier(Arc::clone(&barrier)),
            )));
            let mut beta = create_test_app();
            beta.title = "Beta".into();
            beta.annotations = crate::annotations::AnnotationState::from_provider(Some(Box::new(
                DashboardRefreshBarrier(Arc::clone(&barrier)),
            )));
            let mut workspace = DashboardWorkspace::new_default(vec![alpha, beta]);

            workspace.start_due_refreshes();
            tokio::time::timeout(Duration::from_secs(1), async {
                loop {
                    if workspace.collect_completed_refreshes().await.unwrap().len() == 2 {
                        break;
                    }
                    tokio::task::yield_now().await;
                }
            })
            .await
            .expect("dashboard refreshes must run concurrently");

            assert!(workspace.dashboards()[0].last_refresh.elapsed() < Duration::from_secs(1));
            assert!(workspace.dashboards()[1].last_refresh.elapsed() < Duration::from_secs(1));
            assert!(workspace.dashboards()[0].annotations.snapshot().is_some());
            assert!(workspace.dashboards()[1].annotations.snapshot().is_some());
        })
        .await;
}

#[tokio::test]
async fn workspace_caps_background_dashboard_refreshes() {
    tokio::task::LocalSet::new()
        .run_until(async {
            let dashboards = (0..MAX_CONCURRENT_DASHBOARD_REFRESHES + 2)
                .map(|index| {
                    let mut dashboard = create_test_app();
                    dashboard.title = format!("Dashboard {index}");
                    dashboard
                })
                .collect();
            let mut workspace = DashboardWorkspace::new_default(dashboards);

            assert!(workspace.start_due_refreshes());
            assert_eq!(
                workspace
                    .slots()
                    .iter()
                    .filter(|slot| slot.refresh_task.is_some())
                    .count(),
                MAX_CONCURRENT_DASHBOARD_REFRESHES
            );
            assert!(!workspace.next_refresh_in().is_zero());
            assert!(!workspace.start_due_refreshes());
        })
        .await;
}

#[tokio::test]
async fn requested_refresh_starts_without_waiting_for_the_periodic_interval() {
    tokio::task::LocalSet::new()
        .run_until(async {
            let mut dashboard = create_test_app();
            dashboard.last_refresh = Instant::now();
            let mut workspace = DashboardWorkspace::new_default(vec![dashboard]);

            workspace.request_active_refresh();

            assert!(workspace.start_due_refreshes());
            assert!(workspace.slot(0).refresh_task.is_some());
        })
        .await;
}

#[tokio::test]
async fn requested_refresh_does_not_overlap_an_in_flight_dashboard_refresh() {
    tokio::task::LocalSet::new()
        .run_until(async {
            let mut workspace = DashboardWorkspace::new_default(vec![create_test_app()]);
            assert!(workspace.start_due_refreshes());

            workspace.request_active_refresh();

            assert!(!workspace.start_due_refreshes());
            assert_eq!(
                workspace
                    .slots()
                    .iter()
                    .filter(|slot| slot.refresh_task.is_some())
                    .count(),
                1
            );
        })
        .await;
}

#[tokio::test]
async fn requested_refresh_runs_after_the_in_flight_refresh_is_discarded() {
    tokio::task::LocalSet::new()
        .run_until(async {
            let release = Arc::new(Notify::new());
            let mut dashboard = create_test_app();
            dashboard.annotations = crate::annotations::AnnotationState::from_provider(Some(
                Box::new(BlockedProvider(Arc::clone(&release))),
            ));
            let mut workspace = DashboardWorkspace::new_default(vec![dashboard]);
            assert!(workspace.start_due_refreshes());
            workspace.invalidate_active();
            workspace.request_active_refresh();
            release.notify_one();

            tokio::time::timeout(Duration::from_secs(1), async {
                loop {
                    if !workspace
                        .collect_completed_refreshes()
                        .await
                        .unwrap()
                        .is_empty()
                    {
                        break;
                    }
                    tokio::task::yield_now().await;
                }
            })
            .await
            .expect("the original refresh should complete");

            assert!(workspace.start_due_refreshes());
            assert!(workspace.slot(0).refresh_task.is_some());
        })
        .await;
}

#[tokio::test]
async fn zero_interval_refresh_scheduling_rotates_past_the_first_batch() {
    tokio::task::LocalSet::new()
        .run_until(async {
            let dashboards = (0..MAX_CONCURRENT_DASHBOARD_REFRESHES + 2)
                .map(|index| {
                    let mut dashboard = create_test_app();
                    dashboard.title = format!("Dashboard {index}");
                    dashboard.refresh_every = Duration::ZERO;
                    dashboard
                })
                .collect();
            let mut workspace = DashboardWorkspace::new_default(dashboards);

            workspace.start_due_refreshes();
            tokio::task::yield_now().await;
            workspace.collect_completed_refreshes().await.unwrap();
            workspace.start_due_refreshes();

            assert!(workspace.slot(4).refresh_task.is_some());
            assert!(workspace.slot(5).refresh_task.is_some());
        })
        .await;
}

#[tokio::test]
async fn stale_refresh_failure_does_not_replace_newer_dashboard_status() {
    tokio::task::LocalSet::new()
        .run_until(async {
            let mut dashboard = create_test_app();
            dashboard.last_refresh = Instant::now() - Duration::from_secs(5);
            let last_refresh = dashboard.last_refresh;
            let mut workspace = DashboardWorkspace::new_default(vec![dashboard]);
            workspace
                .slot_mut(0)
                .status
                .set_export_status("newer status");
            let mut data = explicit_refresh_data(workspace.active());
            data.error = Some("outdated failure".into());
            workspace.slot_mut(0).generation = 1;
            workspace.slot_mut(0).refresh_task = Some(DashboardRefreshTask {
                request: None,
                handle: tokio::task::spawn_local(async move {
                    RefreshTaskCompletion {
                        generation: 0,
                        previous_refresh: last_refresh,
                        data,
                    }
                }),
            });
            tokio::task::yield_now().await;

            workspace.collect_completed_refreshes().await.unwrap();

            assert_eq!(
                workspace.slot(0).status.export_status(),
                Some("newer status")
            );
            assert_eq!(workspace.slot(0).app.last_refresh, last_refresh);
        })
        .await;
}

#[tokio::test]
async fn workspace_discards_refresh_results_made_stale_by_input() {
    tokio::task::LocalSet::new()
        .run_until(async {
            let release = Arc::new(Notify::new());
            let mut alpha = create_test_app();
            alpha.time.set_range(Duration::from_secs(60));
            alpha.annotations = crate::annotations::AnnotationState::from_provider(Some(Box::new(
                BlockedProvider(Arc::clone(&release)),
            )));
            let mut workspace = DashboardWorkspace::new_default(vec![alpha]);

            assert!(workspace.start_due_refreshes());
            workspace
                .active_mut()
                .time
                .set_range(Duration::from_secs(900));
            workspace.invalidate_active();
            release.notify_one();

            tokio::time::timeout(Duration::from_secs(1), async {
                loop {
                    if !workspace
                        .collect_completed_refreshes()
                        .await
                        .unwrap()
                        .is_empty()
                    {
                        break;
                    }
                    tokio::task::yield_now().await;
                }
            })
            .await
            .expect("the released refresh should finish");

            assert_eq!(workspace.active().time.range(), Duration::from_secs(900));
            assert_eq!(workspace.active().annotations.snapshot().unwrap().len(), 0);
        })
        .await;
}

#[tokio::test]
async fn workspace_regression_workspace_refresh_reconciles_annotation_targets() {
    tokio::task::LocalSet::new().run_until(async {
        let path = temp_annotation_path("debug-audit-targets");
        tokio::fs::write(&path, "{\"time\":\"2026-08-12T10:00:00Z\",\"text\":\"deploy\",\"panel_titles\":[\"Missing\"]}\n").await.unwrap();
        let mut app = create_test_app();
        app.panels = vec![test_panel("CPU", PanelType::Graph)];
        app.reindex_panels_for_test();
        app.apply_layout(DashboardLayout::flat(1));
        app.annotations = crate::annotations::AnnotationState::from_path(Some(path.clone()));
        let mut workspace = DashboardWorkspace::new_default(vec![app]);
        assert!(workspace.start_due_refreshes());
        workspace_regression_wait_for_workspace(&mut workspace).await;
        tokio::fs::remove_file(path).await.unwrap();
        let status = workspace.active().annotations.footer_status();
        assert!(status.as_deref().is_some_and(|text| text.contains("Missing")),
            "missing target diagnostic must survive workspace merge, got {status:?}");
    }).await;
}

#[tokio::test]

async fn workspace_regression_noop_mouse_movement_does_not_discard_refresh() {
    use crossterm::event::{KeyModifiers, MouseEvent, MouseEventKind};
    tokio::task::LocalSet::new()
        .run_until(async {
            let release = Arc::new(Notify::new());
            let mut app = create_test_app();
            app.annotations = crate::annotations::AnnotationState::from_provider(Some(Box::new(
                BlockedProvider(Arc::clone(&release)),
            )));
            let mut workspace = DashboardWorkspace::new_default(vec![app]);
            assert!(workspace.start_due_refreshes());
            crate::runtime::event_loop::handle_event(
                crossterm::event::Event::Mouse(MouseEvent {
                    kind: MouseEventKind::Moved,
                    column: 10,
                    row: 10,
                    modifiers: KeyModifiers::NONE,
                }),
                ratatui::layout::Rect::new(0, 0, 80, 24),
                &mut workspace,
            )
            .await
            .unwrap();
            release.notify_one();
            workspace_regression_wait_for_workspace(&mut workspace).await;
            assert_eq!(
                workspace.active().annotations.snapshot().unwrap().len(),
                1,
                "no-op mouse movement must not discard a valid refresh result"
            );
        })
        .await;
}

#[tokio::test]

async fn explicit_refresh_completion_stale_does_not_alter_live_state() {
    tokio::task::LocalSet::new()
        .run_until(async {
            let mut app = create_test_app();
            app.panels = vec![test_panel("CPU", PanelType::Graph)];
            app.reindex_panels_for_test();
            app.apply_layout(DashboardLayout::flat(1));
            app.navigation
                .set_selected_item(Some(DashboardItemId::panel(0)));
            app.mode = AppMode::Inspect;
            app.view_options.set_debug_bar(true);
            app.variables.set_classic_value("cluster", "live");
            app.search.open();
            for character in "CPU".chars() {
                app.search.edit(character);
            }
            let before_name = app.panels[0]
                .data
                .series
                .first()
                .map(|series| series.name.clone());
            let before_error = app.panels[0].data.last_error.clone();
            let last_refresh = app.last_refresh;
            let view_end = app.time.view_end_ts();
            let completion_data = explicit_refresh_data(&app);
            let mut workspace = DashboardWorkspace::new_default(vec![app]);
            let previous_refresh = workspace.active().last_refresh;
            workspace.slot_mut(0).generation = 1;
            workspace.slot_mut(0).refresh_task = Some(DashboardRefreshTask {
                request: None,
                handle: tokio::task::spawn_local(async move {
                    RefreshTaskCompletion {
                        generation: 0,
                        previous_refresh,
                        data: completion_data,
                    }
                }),
            });
            tokio::task::yield_now().await;
            workspace.collect_completed_refreshes().await.unwrap();

            let app = workspace.active();
            assert_eq!(
                app.panels[0]
                    .data
                    .series
                    .first()
                    .map(|series| series.name.clone()),
                before_name,
                "panel data must survive a stale completion"
            );
            assert_eq!(app.panels[0].data.last_error, before_error);
            assert_eq!(app.variables.classic_value("cluster"), Some("live"));
            assert_eq!(
                app.navigation.selected_item(),
                Some(DashboardItemId::panel(0))
            );
            assert_eq!(app.search.query(), "CPU");
            assert_eq!(app.mode, AppMode::Inspect);
            assert!(app.view_options.debug_bar());
            assert_eq!(app.last_refresh, last_refresh);
            assert_eq!(app.time.view_end_ts(), view_end);
            assert!(app.annotations.snapshot().is_none());
        })
        .await;
}

#[tokio::test]
async fn refresh_skips_collapsed_panels_and_expand_fetches_only_newly_visible() {
    let mut app = row_test_app_with_queries("http://127.0.0.1:9");

    app.refresh().await.unwrap();
    assert!(app.panels[0].data.last_error.is_none());
    assert!(app.panels[1].data.last_error.is_none());

    let indices = app.toggle_selected_row().await.unwrap().unwrap();
    app = crate::runtime::workspace::test_support::complete_activation(app, indices).await;
    assert!(app.panels[0].data.last_error.is_some());
    assert!(app.panels[1].data.last_error.is_none());
}

#[tokio::test]
async fn expansion_uses_the_displayed_window_without_resetting_refresh_clock() {
    let mut app = row_test_app_with_queries("http://127.0.0.1:9");
    app.time.set_view_end_ts(1_700_000_000);
    app.variables.mark_loaded();
    app.last_refresh = Instant::now() - Duration::from_secs(30);
    let last_refresh = app.last_refresh;

    let indices = app.toggle_selected_row().await.unwrap().unwrap();
    app = crate::runtime::workspace::test_support::complete_activation(app, indices).await;

    assert_eq!(app.time.view_end_ts(), 1_700_000_000);
    assert_eq!(app.last_refresh, last_refresh);
    assert!(
        app.panels[0]
            .data
            .last_url
            .as_deref()
            .unwrap()
            .contains("end=1700000000")
    );
}
