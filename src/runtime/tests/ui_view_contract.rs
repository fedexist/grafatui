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

//! Regression tests for the view-only rendering contract: the UI consumes read-only
//! views and returns its render-owned results without mutating runtime state.
//!
//! This suite lives in the controller layer because it deliberately spans the
//! UI/runtime boundary: a UI-only test module cannot import runtime types.

use crate::annotations::AnnotationEvent;
use crate::app::{AppMode, AppState};
use crate::runtime::{SessionStatus, WorkspaceView};
use crate::ui::draw_workspace_ui;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::{Terminal, backend::TestBackend};

fn test_app() -> AppState {
    let mut app = AppState::new_test(
        crate::prom::PromClient::new("http://localhost:9090".to_string()),
        std::time::Duration::from_secs(100),
        std::time::Duration::from_secs(5),
        std::time::Duration::from_secs(1),
        "View only".to_string(),
        vec![crate::app::test_runtime("CPU")],
        0,
        crate::app::Theme::default(),
        "dashed-line".to_string(),
    );
    app.apply_layout(crate::dashboard::DashboardLayout::flat(1));
    app.time.set_view_end_ts(100);
    app
}

/// Snapshot of the state a render must never write to. Test-only deref exposes
/// the aggregate fields so the assertions stay local to this module.
fn render_state_snapshot(app: &AppState) -> String {
    format!(
        "{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}",
        app.mode,
        app.navigation.selected_item(),
        app.time.cursor_x(),
        app.time.view_end_ts(),
        app.document_scroll,
        app.annotations.snapshot().map(|s| s.events().len()),
        app.annotation_modal,
    )
}

fn workspace_view<'a>(
    app: &'a AppState,
    titles: Vec<String>,
    status: &'a SessionStatus,
    recording: bool,
) -> WorkspaceView<'a> {
    WorkspaceView {
        active_index: 0,
        dashboard_count: 1,
        titles,
        dashboard: app.view(),
        status: status.export_status(),
        recording,
    }
}

/// Rendering accepts a read-only view and returns the active panel's filtered
/// annotation cluster. Nothing in the dashboard or workspace changes.
#[test]
fn ui_view_only_rendering_returns_selected_cluster_without_mutation() {
    let mut deploy = crate::annotations::test_event_at(50.0, "cpu deploy");
    deploy.tags = vec!["deploy".to_string()];
    deploy.target = crate::annotations::AnnotationTarget::PanelTitles(
        ["CPU".to_string()].into_iter().collect(),
    );
    let mut incident = crate::annotations::test_event_at(50.0, "cpu incident");
    incident.target = crate::annotations::AnnotationTarget::PanelTitles(
        ["CPU".to_string()].into_iter().collect(),
    );
    let mut app = test_app();
    app.mode = AppMode::Inspect;
    app.time.set_cursor(50.0);
    app.annotations =
        crate::annotations::AnnotationState::from_events_for_test(vec![deploy, incident]);
    app.annotations
        .set_filter(crate::annotations::TagFilter::from_selected([
            "deploy".to_string()
        ]));
    assert_eq!(
        app.annotations
            .events_for_panel(
                crate::annotations::AnnotationPanelContext {
                    index: 0,
                    title: "CPU",
                },
                [0.0, 100.0],
            )
            .len(),
        1,
        "fixture must route the deploy event to the CPU panel"
    );
    let status = SessionStatus::running();
    let titles = vec![app.view().title.to_owned()];
    let view = workspace_view(&app, titles, &status, false);
    let before = render_state_snapshot(&app);
    let mut terminal = Terminal::new(TestBackend::new(100, 30)).unwrap();

    let mut render_result = None;
    terminal
        .draw(|frame| render_result = Some(draw_workspace_ui(frame, &view)))
        .unwrap();
    let result = render_result.expect("draw returns its result");

    assert_eq!(
        result
            .selected_annotation_cluster
            .as_deref()
            .unwrap_or_default()
            .iter()
            .map(|event: &AnnotationEvent| event.text.as_str())
            .collect::<Vec<_>>(),
        vec!["cpu deploy"]
    );
    assert_eq!(render_state_snapshot(&app), before);
}

/// A workspace with multiple dashboards renders from a read-only projection of
/// the active slot and keeps its navigation state unchanged.
#[test]
fn ui_view_only_rendering_keeps_multi_dashboard_workspace_read_only() {
    let mut alpha = test_app();
    alpha.title = "Alpha".into();
    let mut beta = test_app();
    beta.title = "Beta".into();
    let mut workspace = crate::runtime::DashboardWorkspace::new_default(vec![alpha, beta]);
    workspace.switch_next();
    let status = SessionStatus::running();
    let titles = workspace.dashboard_titles();
    let view = WorkspaceView {
        active_index: workspace.active_index(),
        dashboard_count: workspace.dashboard_count(),
        titles,
        dashboard: workspace.active().view(),
        status: status.export_status(),
        recording: false,
    };
    let before = render_state_snapshot(workspace.active());
    let mut terminal = Terminal::new(TestBackend::new(100, 30)).unwrap();

    let mut render_result = None;
    terminal
        .draw(|frame| render_result = Some(draw_workspace_ui(frame, &view)))
        .unwrap();
    let result = render_result.expect("draw returns its result");

    assert!(result.selected_annotation_cluster.is_none());
    assert_eq!(workspace.active_index(), 1);
    assert_eq!(render_state_snapshot(workspace.active()), before);
    let buffer = terminal.backend().buffer();
    let text = (0..buffer.area.height)
        .map(|y| {
            (0..buffer.area.width)
                .map(|x| buffer.cell((x, y)).unwrap().symbol())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n");
    assert!(text.contains("* Beta"), "{text}");
}

/// End-to-end ownership of the rendered annotation cluster: draw produces the
/// active filter's cluster, runtime stores it on the owning slot, and the
/// inspect-mode Enter command opens exactly that cluster in a modal. The
/// events present in the snapshot but filtered out of the render must not leak
/// into the modal.
#[tokio::test]
async fn draw_store_enter_retains_only_the_rendered_annotation_cluster() {
    let mut deploy = crate::annotations::test_event_at(50.0, "cpu deploy");
    deploy.tags = vec!["deploy".to_string()];
    deploy.target = crate::annotations::AnnotationTarget::PanelTitles(
        ["CPU".to_string()].into_iter().collect(),
    );
    let mut incident = crate::annotations::test_event_at(50.0, "cpu incident");
    incident.target = crate::annotations::AnnotationTarget::PanelTitles(
        ["CPU".to_string()].into_iter().collect(),
    );
    let mut app = test_app();
    app.mode = AppMode::Inspect;
    app.time.set_cursor(50.0);
    app.annotations =
        crate::annotations::AnnotationState::from_events_for_test(vec![deploy, incident]);
    app.annotations
        .set_filter(crate::annotations::TagFilter::from_selected([
            "deploy".to_string()
        ]));
    let mut workspace = crate::runtime::DashboardWorkspace::new_default(vec![app]);
    let status = SessionStatus::running();
    let titles = workspace.dashboard_titles();
    let view = WorkspaceView {
        active_index: workspace.active_index(),
        dashboard_count: workspace.dashboard_count(),
        titles,
        dashboard: workspace.active().view(),
        status: status.export_status(),
        recording: false,
    };
    let mut terminal = Terminal::new(TestBackend::new(100, 30)).unwrap();

    let mut render_result = None;
    terminal
        .draw(|frame| render_result = Some(draw_workspace_ui(frame, &view)))
        .unwrap();
    let cluster = render_result
        .expect("draw produces a render result")
        .selected_annotation_cluster;
    assert_eq!(
        cluster
            .as_deref()
            .unwrap_or_default()
            .iter()
            .map(|event: &AnnotationEvent| event.text.as_str())
            .collect::<Vec<_>>(),
        vec!["cpu deploy"]
    );
    workspace.store_selected_annotation_cluster(workspace.active_index(), cluster);

    crate::runtime::event_loop::handle_event(
        crossterm::event::Event::Key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE)),
        ratatui::layout::Rect::new(0, 0, 100, 30),
        &mut workspace,
    )
    .await
    .unwrap();

    let Some(crate::annotations::AnnotationModal::Cluster(modal)) =
        workspace.active().annotation_modal.as_ref()
    else {
        panic!("Enter must open the rendered annotation cluster");
    };
    assert_eq!(
        modal
            .events()
            .iter()
            .map(|e| e.text.as_str())
            .collect::<Vec<_>>(),
        vec!["cpu deploy"]
    );
    assert!(!modal.events().iter().any(|e| e.text == "cpu incident"));
}
