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

//! Per-dashboard workspace bookkeeping: one slot owns the dashboard state and
//! all refresh metadata that belongs to it.

use super::AnnotationRenderCache;
use super::InputAction;
use super::SessionStatus;
use super::input;
use super::panel_scroll;
use crate::app::AppState;
use crate::app::RefreshCompletion;
use crate::app::variables::VariableUpdate;
use crate::export::{
    ExportOptions, ExportSession, RecordingCompletionReason, capture_recording_frame,
    export_current, stop_recording, toggle_recording,
};
use anyhow::Result;
use crossterm::event::{Event, KeyEvent, MouseEvent};
use ratatui::layout::Rect;
use std::time::{Duration, Instant};
use tokio::task::JoinHandle;

/// Independent imported dashboards hosted in one terminal session.
pub(crate) const MAX_CONCURRENT_DASHBOARD_REFRESHES: usize = 4;

/// A dashboard together with the refresh metadata that belongs to it. Keeping
/// these fields in one slot makes it impossible for a task, a generation, or a
/// pending request to become associated with the wrong dashboard.
pub(crate) struct DashboardSlot {
    pub(crate) app: AppState,
    pub(crate) generation: u64,
    pub(crate) refresh_task: Option<DashboardRefreshTask>,
    pub(crate) pending_request: Option<RefreshRequest>,
    /// Export options and any active recording for this dashboard only.
    pub(crate) export_session: ExportSession,
    /// User-visible status produced by export and refresh steps.
    pub(crate) status: SessionStatus,
    /// Annotation cluster retained from the most recent draw of this slot.
    pub(crate) render_cache: AnnotationRenderCache,
}

/// Why a dashboard refresh was requested.
#[derive(Clone)]
pub(crate) enum RefreshRequest {
    Manual,
    Activation(Vec<usize>),
}

pub(crate) struct DashboardRefreshTask {
    pub(crate) request: Option<RefreshRequest>,
    pub(crate) handle: JoinHandle<RefreshTaskCompletion>,
}

/// Workspace-level envelope for one refresh. It carries scheduling metadata
/// plus an explicit, query-owned [`RefreshCompletion`].
pub(crate) struct RefreshTaskCompletion {
    pub(crate) generation: u64,
    pub(crate) previous_refresh: Instant,
    pub(crate) data: RefreshCompletion,
}

/// A narrow, explicit mutation of one dashboard. Dispatching a command is the
/// only way production code changes dashboard state; queries and views cover
/// reads.
pub(crate) enum DashboardCommand {
    ReconcilePanelBodyScroll(Rect),
    ApplyDocumentChange,
    ReconcileAfterRefresh { viewport: Rect, before: Instant },
    HandleKey { key: KeyEvent, viewport: Rect },
    HandleMouse { mouse: MouseEvent, viewport: Rect },
    Resize(Rect),
    ExportCurrent(Rect),
    ToggleRecording(Rect),
}

pub(crate) struct DashboardWorkspace {
    slots: Vec<DashboardSlot>,
    active: usize,
    next_refresh_index: usize,
}

impl<'a> crate::app::WorkspaceView<'a> {
    /// Builds the read-only projection consumed by the renderer. This inherent
    /// impl lives in the controller so the UI module never depends on runtime.
    pub(crate) fn from_workspace(workspace: &'a DashboardWorkspace) -> Self {
        Self {
            active_index: workspace.active_index(),
            dashboard_count: workspace.dashboard_count(),
            titles: workspace.dashboard_titles(),
            dashboard: workspace.active_dashboard_view(),
            status: workspace.active_export_status(),
            recording: workspace.is_recording(workspace.active_index()),
        }
    }
}

impl DashboardWorkspace {
    pub(crate) fn new(dashboards: Vec<AppState>, export_options: ExportOptions) -> Self {
        assert!(
            !dashboards.is_empty(),
            "a dashboard workspace cannot be empty"
        );
        Self {
            slots: dashboards
                .into_iter()
                .map(|app| DashboardSlot {
                    app,
                    generation: 0,
                    refresh_task: None,
                    pending_request: None,
                    export_session: ExportSession::new(export_options.clone()),
                    status: SessionStatus::running(),
                    render_cache: AnnotationRenderCache::default(),
                })
                .collect(),
            active: 0,
            next_refresh_index: 0,
        }
    }

    /// Test helper that builds a workspace with default export options.
    #[cfg(test)]
    pub(crate) fn new_default(dashboards: Vec<AppState>) -> Self {
        Self::new(dashboards, ExportOptions::default())
    }

    // -- Queries and views -------------------------------------------------

    /// Read-only view of the active dashboard.
    #[cfg(test)]
    pub(crate) fn active_view(&self) -> &AppState {
        &self.slots[self.active].app
    }

    pub(crate) fn active_index(&self) -> usize {
        self.active
    }

    pub(crate) fn dashboard_count(&self) -> usize {
        self.slots.len()
    }

    /// Whether one dashboard's export session has an active recording.
    pub(crate) fn is_recording(&self, index: usize) -> bool {
        self.slots[index].export_session.is_recording()
    }

    pub(crate) fn active_dashboard_view(&self) -> crate::app::DashboardView<'_> {
        self.slots[self.active].app.view()
    }

    pub(crate) fn active_export_status(&self) -> Option<&str> {
        self.slots[self.active].status.export_status()
    }

    /// Stores the annotation cluster owned by a render, replacing the previous
    /// one for that dashboard. The event loop calls this after drawing.
    pub(crate) fn store_selected_annotation_cluster(
        &mut self,
        index: usize,
        cluster: Option<Vec<crate::annotations::AnnotationEvent>>,
    ) {
        self.slots[index].render_cache.selected_annotation_cluster = cluster;
    }

    pub(crate) fn dashboard_titles(&self) -> Vec<String> {
        self.slots
            .iter()
            .map(|slot| slot.app.view().title.to_owned())
            .collect()
    }

    // -- Navigation commands -----------------------------------------------

    pub(crate) fn switch_next(&mut self) {
        self.active = (self.active + 1) % self.slots.len();
    }

    pub(crate) fn switch_previous(&mut self) {
        self.active = self.active.checked_sub(1).unwrap_or(self.slots.len() - 1);
    }

    // -- Refresh scheduling commands ---------------------------------------

    pub(crate) fn invalidate_active(&mut self) {
        let slot = &mut self.slots[self.active];
        slot.generation = slot.generation.wrapping_add(1);
    }

    pub(crate) fn request_active_refresh(&mut self) {
        self.invalidate_active();
        self.slots[self.active].pending_request = Some(RefreshRequest::Manual);
    }

    pub(crate) fn request_activation_refresh(&mut self, indices: Vec<usize>) {
        self.invalidate_active();
        let slot = &mut self.slots[self.active];
        // A superseded manual refresh must retain its variable-refresh policy.
        let in_flight = slot
            .refresh_task
            .as_ref()
            .and_then(|task| task.request.clone());
        for request in in_flight
            .into_iter()
            .chain([RefreshRequest::Activation(indices)])
        {
            let pending = &mut slot.pending_request;
            match (&mut *pending, request) {
                (Some(RefreshRequest::Manual), _) => {}
                (_, RefreshRequest::Manual) => *pending = Some(RefreshRequest::Manual),
                (Some(RefreshRequest::Activation(current)), RefreshRequest::Activation(next)) => {
                    current.extend(next);
                    current.sort_unstable();
                    current.dedup();
                }
                (None, next) => *pending = Some(next),
            }
        }
    }

    pub(crate) fn next_refresh_in(&self) -> Duration {
        if self
            .slots
            .iter()
            .filter(|slot| slot.refresh_task.is_some())
            .count()
            >= MAX_CONCURRENT_DASHBOARD_REFRESHES
        {
            return Duration::from_millis(250);
        }
        self.slots
            .iter()
            .enumerate()
            .filter(|(_, slot)| slot.refresh_task.is_none())
            .map(|(_, slot)| {
                if slot.pending_request.is_some() {
                    return Duration::ZERO;
                }
                let schedule = slot.app.refresh_schedule();
                schedule.every.saturating_sub(schedule.last.elapsed())
            })
            .min()
            .unwrap_or(Duration::from_millis(250))
    }

    pub(crate) fn start_due_refreshes(&mut self) -> bool {
        let mut in_flight = self
            .slots
            .iter()
            .filter(|slot| slot.refresh_task.is_some())
            .count();
        let mut started = false;
        let start_index = self.next_refresh_index;
        for offset in 0..self.slots.len() {
            let index = (start_index + offset) % self.slots.len();
            if in_flight >= MAX_CONCURRENT_DASHBOARD_REFRESHES {
                break;
            }
            let slot = &mut self.slots[index];
            let schedule = slot.app.refresh_schedule();
            if slot.refresh_task.is_some()
                || (slot.pending_request.is_none() && schedule.last.elapsed() < schedule.every)
            {
                continue;
            }
            let request = slot.pending_request.take();
            let update = if matches!(request, Some(RefreshRequest::Manual)) {
                VariableUpdate::TimeRangeChange
            } else {
                VariableUpdate::Tick
            };
            let activation = match &request {
                Some(RefreshRequest::Activation(indices)) if slot.app.variables_loaded() => {
                    Some(indices.clone())
                }
                _ => None,
            };
            let window = slot.app.refresh_window();
            let end_ts = if activation.is_some() {
                window.view_end_ts
            } else {
                window.end_ts
            };
            let context = crate::annotations::AnnotationRefreshContext::from_unix_window(
                end_ts,
                window.range,
            );
            let provider = if activation.is_none() {
                slot.app.take_annotation_provider()
            } else {
                None
            };
            let mut snapshot = slot.app.refresh_snapshot();
            snapshot.end_ts = end_ts;
            snapshot.update = update;
            snapshot.activation = activation.clone();
            let generation = slot.generation;
            let previous_refresh = slot.app.refresh_schedule().last;
            slot.refresh_task = Some(DashboardRefreshTask {
                request,
                handle: tokio::task::spawn_local(async move {
                    let annotation_refresh = async move {
                        match provider {
                            Some(mut provider) => {
                                let poll = provider.refresh(&context).await;
                                Some((provider, poll))
                            }
                            None => None,
                        }
                    };
                    let (annotation, mut data) =
                        tokio::join!(annotation_refresh, snapshot.execute());
                    data.annotation = annotation;
                    // Activation refreshes query data only; it never advances
                    // the periodic refresh clock.
                    if activation.is_some() {
                        data.completed_at = previous_refresh;
                    }
                    RefreshTaskCompletion {
                        generation,
                        previous_refresh,
                        data,
                    }
                }),
            });
            in_flight += 1;
            started = true;
            self.next_refresh_index = (index + 1) % self.slots.len();
        }
        started
    }

    pub(crate) async fn collect_completed_refreshes(&mut self) -> Result<Vec<(usize, Instant)>> {
        let mut completed_indices = Vec::new();
        for index in 0..self.slots.len() {
            if !self.slots[index]
                .refresh_task
                .as_ref()
                .is_some_and(|task| task.handle.is_finished())
            {
                continue;
            }
            let task = self.slots[index]
                .refresh_task
                .take()
                .expect("checked as present");
            let mut completion = task
                .handle
                .await
                .map_err(|error| anyhow::anyhow!("dashboard refresh task failed: {error}"))?;
            let slot = &mut self.slots[index];
            let current_generation = slot.generation == completion.generation;
            if let Some((provider, poll)) = completion.data.annotation.take() {
                slot.app
                    .restore_annotation_provider(provider, current_generation.then_some(poll));
            }
            if let Some(error) = completion.data.error.take() {
                if current_generation {
                    slot.app.mark_refresh_failed();
                    slot.status
                        .set_export_status(format!("Dashboard refresh failed: {error}"));
                }
            } else if current_generation {
                let delta = slot.app.apply_refresh_completion(completion.data);
                if delta.annotation_targets_changed {
                    slot.app.reconcile_visible_annotation_targets();
                }
            }
            completed_indices.push((index, completion.previous_refresh));
        }
        Ok(completed_indices)
    }

    // -- Dashboard commands -------------------------------------------------

    pub(crate) async fn dispatch(
        &mut self,
        index: usize,
        command: DashboardCommand,
    ) -> Result<InputAction> {
        let slot = &mut self.slots[index];
        match command {
            DashboardCommand::ReconcilePanelBodyScroll(viewport) => {
                panel_scroll::reconcile_panel_body_scroll(viewport, &mut slot.app);
                Ok(InputAction::Redraw)
            }
            DashboardCommand::ApplyDocumentChange => {
                slot.app.apply_document_change();
                Ok(InputAction::Redraw)
            }
            DashboardCommand::ReconcileAfterRefresh { viewport, before } => {
                panel_scroll::reconcile_after_refresh(viewport, &mut slot.app, before);
                Ok(InputAction::Redraw)
            }
            DashboardCommand::HandleKey { key, viewport } => {
                input::handle_event_with_cache(
                    Event::Key(key),
                    viewport,
                    &mut slot.app,
                    &slot.render_cache,
                )
                .await
            }
            DashboardCommand::HandleMouse { mouse, viewport } => {
                input::handle_event_with_cache(
                    Event::Mouse(mouse),
                    viewport,
                    &mut slot.app,
                    &slot.render_cache,
                )
                .await
            }
            DashboardCommand::Resize(viewport) => {
                panel_scroll::scroll_selected_into_view(viewport, &mut slot.app);
                Ok(InputAction::Redraw)
            }
            DashboardCommand::ExportCurrent(viewport) => {
                let exported = export_step(slot, viewport, export_current);
                report_export_error(&mut slot.status, "Export", exported);
                Ok(InputAction::Redraw)
            }
            DashboardCommand::ToggleRecording(viewport) => {
                let toggled = export_step(slot, viewport, toggle_recording);
                report_export_error(&mut slot.status, "Recording", toggled);
                Ok(InputAction::Redraw)
            }
        }
    }

    /// Captures one recording frame for a dashboard, if it is recording.
    pub(crate) fn capture_recording_frame(&mut self, index: usize, viewport: Rect) {
        let slot = &mut self.slots[index];
        if slot.export_session.is_recording() {
            let captured = export_step(slot, viewport, capture_recording_frame);
            report_export_error(&mut slot.status, "Recording frame", captured);
        }
    }

    pub(crate) async fn dispatch_active(
        &mut self,
        command: DashboardCommand,
    ) -> Result<InputAction> {
        let index = self.active;
        self.dispatch(index, command).await
    }

    pub(crate) fn finalize_recordings(&mut self) -> Result<()> {
        self.cancel_refreshes();
        for slot in &mut self.slots {
            if slot.export_session.is_recording() {
                let stopped =
                    stop_recording(&mut slot.export_session, RecordingCompletionReason::Quit);
                transfer_status(slot);
                stopped?;
            }
        }
        Ok(())
    }

    fn cancel_refreshes(&mut self) {
        for slot in &mut self.slots {
            if let Some(refresh) = slot.refresh_task.take() {
                refresh.handle.abort();
            }
        }
    }

    // -- Test-only accessors ------------------------------------------------

    #[cfg(test)]
    pub(crate) fn active(&self) -> &AppState {
        &self.slots[self.active].app
    }

    #[cfg(test)]
    pub(crate) fn active_mut(&mut self) -> &mut AppState {
        &mut self.slots[self.active].app
    }

    #[cfg(test)]
    pub(crate) fn dashboards(&self) -> Vec<&AppState> {
        self.slots.iter().map(|slot| &slot.app).collect()
    }

    #[cfg(test)]
    pub(crate) fn slot(&self, index: usize) -> &DashboardSlot {
        &self.slots[index]
    }

    #[cfg(test)]
    pub(crate) fn slot_mut(&mut self, index: usize) -> &mut DashboardSlot {
        &mut self.slots[index]
    }

    #[cfg(test)]
    pub(crate) fn slots(&self) -> &[DashboardSlot] {
        &self.slots
    }

    #[cfg(test)]
    pub(crate) fn active_slot(&self) -> &DashboardSlot {
        &self.slots[self.active]
    }
}

#[cfg(test)]
pub(crate) mod test_support {
    use super::*;
    use std::time::Duration;

    pub(crate) fn loaded_fixture(mut app: AppState) -> AppState {
        app.variables.mark_loaded();
        app
    }

    async fn complete(mut workspace: DashboardWorkspace) -> AppState {
        assert!(workspace.start_due_refreshes());
        tokio::time::timeout(Duration::from_secs(3), async {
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
        .expect("requested dashboard refresh should finish");
        workspace.slots.remove(0).app
    }

    pub(crate) async fn complete_activation(app: AppState, indices: Vec<usize>) -> AppState {
        tokio::task::LocalSet::new()
            .run_until(async {
                let mut workspace = DashboardWorkspace::new_default(vec![app]);
                workspace.request_activation_refresh(indices);
                complete(workspace).await
            })
            .await
    }

    pub(crate) async fn complete_event(
        app: AppState,
        event: crossterm::event::Event,
        viewport: Rect,
    ) -> AppState {
        tokio::task::LocalSet::new()
            .run_until(async {
                let mut workspace = DashboardWorkspace::new_default(vec![app]);
                let action = handle_event(event, viewport, &mut workspace).await.unwrap();
                if matches!(action, InputAction::Refresh | InputAction::Activate(_)) {
                    complete(workspace).await
                } else {
                    workspace.slots.remove(0).app
                }
            })
            .await
    }
}

impl Drop for DashboardWorkspace {
    fn drop(&mut self) {
        self.cancel_refreshes();
    }
}

/// Runs one export step against a slot's read-only dashboard view and its own
/// session, then moves the status produced by the step into runtime status.
fn export_step(
    slot: &mut DashboardSlot,
    viewport: Rect,
    step: fn(&crate::app::DashboardView<'_>, &mut ExportSession, Rect) -> Result<()>,
) -> Result<()> {
    let view = slot.app.view();
    let result = step(&view, &mut slot.export_session, viewport);
    transfer_status(slot);
    result
}

/// Moves the export session's status output into the runtime-owned status line.
fn transfer_status(slot: &mut DashboardSlot) {
    if let Some(status) = slot.export_session.take_status() {
        slot.status.set_export_status(status);
    }
}

/// Shows a failed export or recording step in the status line instead of
/// ending the session, so a full disk or a read-only directory is recoverable.
fn report_export_error<T>(status: &mut SessionStatus, action: &str, result: Result<T>) {
    if let Err(error) = result {
        status.set_export_status(format!("{action} failed: {error:#}"));
    }
}

/// Handles a workspace event and returns the action produced by the active
/// dashboard. Tab switching is workspace navigation; every other event is a
/// dashboard command.
pub(crate) async fn handle_event(
    event: Event,
    viewport: Rect,
    workspace: &mut DashboardWorkspace,
) -> Result<InputAction> {
    let viewport = match &event {
        Event::Resize(width, height) => Rect::new(0, 0, *width, *height),
        _ => viewport,
    };
    let content_viewport = super::dashboard_viewport(viewport, workspace.dashboard_count() > 1);
    let action = match event {
        Event::Key(key) if key.code == crossterm::event::KeyCode::Tab => {
            workspace.switch_next();
            InputAction::Redraw
        }
        Event::Key(key) if key.code == crossterm::event::KeyCode::BackTab => {
            workspace.switch_previous();
            InputAction::Redraw
        }
        Event::Key(key) => {
            workspace
                .dispatch_active(DashboardCommand::HandleKey {
                    key,
                    viewport: content_viewport,
                })
                .await?
        }
        Event::Mouse(mouse) => {
            if content_viewport.contains(ratatui::layout::Position::new(mouse.column, mouse.row)) {
                workspace
                    .dispatch_active(DashboardCommand::HandleMouse {
                        mouse,
                        viewport: content_viewport,
                    })
                    .await?
            } else {
                InputAction::Redraw
            }
        }
        Event::Resize(_, _) => {
            workspace
                .dispatch_active(DashboardCommand::Resize(content_viewport))
                .await?
        }
        _ => InputAction::Redraw,
    };
    match &action {
        InputAction::Refresh => workspace.request_active_refresh(),
        InputAction::Activate(indices) => workspace.request_activation_refresh(indices.clone()),
        _ => {}
    }
    workspace
        .dispatch_active(DashboardCommand::ReconcilePanelBodyScroll(content_viewport))
        .await?;
    workspace
        .dispatch_active(DashboardCommand::ApplyDocumentChange)
        .await?;
    Ok(action)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::AppState;
    use crate::app::Theme;
    use crate::export::ExportOptions;
    use crate::prom;

    fn test_dashboard(title: &str) -> AppState {
        AppState::new_test(
            prom::PromClient::new("http://localhost:9090".to_string()),
            Duration::from_secs(3600),
            Duration::from_secs(60),
            Duration::from_secs(1),
            title.to_string(),
            vec![],
            0,
            Theme::default(),
            "dashed".to_string(),
        )
    }

    #[test]
    fn dashboard_slot_invariants_metadata_travels_with_its_dashboard() {
        let mut workspace =
            DashboardWorkspace::new_default(vec![test_dashboard("Alpha"), test_dashboard("Beta")]);

        workspace.request_active_refresh();
        assert_eq!(workspace.active_slot().generation, 1);
        assert!(matches!(
            workspace.active_slot().pending_request,
            Some(RefreshRequest::Manual)
        ));
        assert!(workspace.slot(1).pending_request.is_none());
        assert_eq!(workspace.slot(1).generation, 0);

        workspace.switch_next();
        assert_eq!(workspace.active_slot().generation, 0);
        assert_eq!(workspace.active_view().title, "Beta");
        workspace.request_activation_refresh(vec![0]);
        assert_eq!(workspace.active_slot().generation, 1);
        assert!(matches!(
            workspace.active_slot().pending_request,
            Some(RefreshRequest::Activation(ref indices)) if indices == &[0]
        ));
        assert!(workspace.slot(0).pending_request.is_some());
    }

    #[tokio::test]
    async fn per_dashboard_export_sessions_record_independently() {
        let viewport = ratatui::layout::Rect::new(0, 0, 100, 40);
        let dir = std::env::temp_dir().join(format!(
            "grafatui-independent-recording-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let mut workspace = DashboardWorkspace::new(
            vec![test_dashboard("Alpha"), test_dashboard("Beta")],
            ExportOptions {
                dir: dir.clone(),
                ..Default::default()
            },
        );

        workspace
            .dispatch(0, DashboardCommand::ToggleRecording(viewport))
            .await
            .unwrap();

        assert!(workspace.slot(0).export_session.is_recording());
        assert!(!workspace.slot(1).export_session.is_recording());
        workspace.finalize_recordings().unwrap();
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn per_dashboard_export_sessions_caps_and_manifests_are_independent() {
        let viewport = ratatui::layout::Rect::new(0, 0, 100, 40);
        let dir = std::env::temp_dir().join(format!(
            "grafatui-per-dashboard-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let mut workspace = DashboardWorkspace::new(
            vec![test_dashboard("Alpha"), test_dashboard("Beta")],
            ExportOptions {
                dir: dir.clone(),
                format: crate::export::ExportFormat::Svg,
                record_max_frames: 1,
            },
        );
        workspace.slot_mut(1).export_session = crate::export::ExportSession::new(ExportOptions {
            dir: dir.clone(),
            format: crate::export::ExportFormat::Svg,
            record_max_frames: 3,
        });

        workspace
            .dispatch(0, DashboardCommand::ToggleRecording(viewport))
            .await
            .unwrap();
        workspace
            .dispatch(1, DashboardCommand::ToggleRecording(viewport))
            .await
            .unwrap();

        assert_eq!(workspace.slot(0).export_session.frame_count(), 1);
        assert_eq!(workspace.slot(1).export_session.frame_count(), 1);
        let alpha_dir = workspace
            .slot(0)
            .export_session
            .recording_dir()
            .unwrap()
            .to_path_buf();
        let beta_dir = workspace
            .slot(1)
            .export_session
            .recording_dir()
            .unwrap()
            .to_path_buf();
        assert_ne!(alpha_dir, beta_dir);

        workspace.finalize_recordings().unwrap();
        let alpha: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(alpha_dir.join("manifest.json")).unwrap(),
        )
        .unwrap();
        let beta: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(beta_dir.join("manifest.json")).unwrap())
                .unwrap();
        assert_eq!(alpha["max_frames"], 1);
        assert_eq!(beta["max_frames"], 3);
        assert_eq!(alpha["completed_reason"], "capped");
        assert_eq!(beta["completed_reason"], "quit");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn per_dashboard_export_sessions_finalize_all_on_quit() {
        let viewport = ratatui::layout::Rect::new(0, 0, 100, 40);
        let dir = std::env::temp_dir().join(format!(
            "grafatui-finalize-all-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let mut workspace = DashboardWorkspace::new(
            vec![
                test_dashboard("Alpha"),
                test_dashboard("Beta"),
                test_dashboard("Gamma"),
            ],
            ExportOptions {
                dir: dir.clone(),
                format: crate::export::ExportFormat::Svg,
                record_max_frames: 10,
            },
        );

        for index in 0..3 {
            workspace
                .dispatch(index, DashboardCommand::ToggleRecording(viewport))
                .await
                .unwrap();
            assert!(workspace.slot(index).export_session.is_recording());
        }
        let dirs = (0..3)
            .map(|index| {
                workspace
                    .slot(index)
                    .export_session
                    .recording_dir()
                    .unwrap()
                    .to_path_buf()
            })
            .collect::<Vec<_>>();

        workspace.finalize_recordings().unwrap();

        for (index, recording_dir) in dirs.iter().enumerate() {
            assert!(!workspace.slot(index).export_session.is_recording());
            let manifest: serde_json::Value = serde_json::from_str(
                &std::fs::read_to_string(recording_dir.join("manifest.json")).unwrap(),
            )
            .unwrap();
            assert_eq!(manifest["completed_reason"], "quit");
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn dashboard_slot_invariants_four_refresh_cap_rotates_over_slots() {
        tokio::task::LocalSet::new()
            .run_until(async {
                let dashboards = (0..MAX_CONCURRENT_DASHBOARD_REFRESHES + 2)
                    .map(|index| {
                        let mut dashboard = test_dashboard(&format!("Dashboard {index}"));
                        dashboard.refresh_every = Duration::ZERO;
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
                assert_eq!(workspace.active_index(), 0);
                assert_eq!(workspace.dashboard_titles()[0], "Dashboard 0");

                tokio::task::yield_now().await;
                workspace.collect_completed_refreshes().await.unwrap();
                assert!(workspace.start_due_refreshes());
                assert_eq!(
                    workspace
                        .slots()
                        .iter()
                        .filter(|slot| slot.refresh_task.is_some())
                        .count(),
                    MAX_CONCURRENT_DASHBOARD_REFRESHES
                );
                assert!(workspace.slot(4).refresh_task.is_some());
                assert!(workspace.slot(5).refresh_task.is_some());
            })
            .await;
    }
}
