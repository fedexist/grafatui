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

//! Controller layer: translate terminal input into commands, apply them to the
//! dashboard workspace, and drive the event loop.

pub(crate) mod event_loop;
pub(crate) mod input;
pub(crate) mod panel_scroll;
#[cfg(test)]
mod tests;
pub(crate) mod workspace;

pub(crate) use event_loop::run_app;
pub(crate) use workspace::DashboardWorkspace;

use crate::annotations::AnnotationEvent;
use crate::app::panel_scroll::BodyScrollAction;
use crate::app::{AppCommand, AppMode};
use crate::dashboard::{DashboardItemId, TabGroupId};
use crossterm::event::KeyEvent;
use ratatui::layout::Rect;

/// Shared content geometry for rendering, input hit testing and scroll clamping.
/// It lives in the controller so the workspace never depends on the UI module.
pub(crate) fn dashboard_viewport(viewport: Rect, has_workspace_tabs: bool) -> Rect {
    let tab_rows = u16::from(has_workspace_tabs).min(viewport.height);
    Rect::new(
        viewport.x,
        viewport.y.saturating_add(tab_rows),
        viewport.width,
        viewport.height.saturating_sub(tab_rows),
    )
}

/// Immutable snapshot of everything translation needs to know about the
/// active dashboard. It is built from a `DashboardView` before dispatch.
#[derive(Debug, Clone)]
pub(crate) struct InputContext {
    pub(crate) viewport: Rect,
    pub(crate) mode: AppMode,
    pub(crate) annotation_modal_open: bool,
    pub(crate) has_selected_panel: bool,
    pub(crate) selected_tab_group: bool,
    pub(crate) body_scroll_action: Option<BodyScrollAction>,
    pub(crate) cursor_timestamp: Option<f64>,
    pub(crate) hit: Option<InputHit>,
}

/// Result of hit-testing a mouse position against the rendered dashboard.
#[derive(Debug, Clone)]
pub(crate) struct InputHit {
    pub(crate) id: DashboardItemId,
    pub(crate) disclosure: bool,
    pub(crate) tab_target: Option<(TabGroupId, usize)>,
    pub(crate) in_fullscreen_chart: bool,
}

/// The action the event loop takes after a command is applied.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum InputAction {
    Redraw,
    Refresh,
    Activate(Vec<usize>),
    Quit,
    ExportCurrent,
    ToggleRecording,
}

/// A controller-level change requested by input.
#[derive(Debug, Clone)]
pub(crate) enum Command {
    Noop,
    App(AppCommand),
    Sequence(Vec<Command>),
    AnnotationModalKey(KeyEvent, Rect),
    OpenTagFilterModal,
    AcceptSearch(Rect),
    ToggleSelectedRow,
    CollapseSelectedRow(bool),
    MoveSelectedTab(isize),
    ActivateTab(TabGroupId, usize),
    EnterSelectedTab,
    SelectNextItem(Rect),
    SelectPreviousItem(Rect),
    SelectNextPanel,
    SelectPreviousPanel,
    EnsureSelectedVisible(Rect),
    ClampDocumentScroll(Rect),
    ScrollSelectedBody(Rect, BodyScrollAction),
    OpenRenderedAnnotationCluster,
    ToggleSeries(char),
    ToggleYAxisMode,
    ZoomIn,
    ZoomOut,
    PanLeft,
    PanRight,
    ResetToLive,
    MoveCursor(i32),
    SetModeAndCenterCursor(AppMode),
    SetCursor(f64),
    Resize(Rect),
}

/// Side effects the event loop performs after a command is applied.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct Effects {
    pub(crate) quit: bool,
    pub(crate) refresh: bool,
    pub(crate) activate: Option<Vec<usize>>,
    pub(crate) export_current: bool,
    pub(crate) toggle_recording: bool,
    pub(crate) redraw: bool,
}

impl Effects {
    fn action(&self) -> InputAction {
        if self.quit {
            InputAction::Quit
        } else if self.export_current {
            InputAction::ExportCurrent
        } else if self.toggle_recording {
            InputAction::ToggleRecording
        } else if let Some(indices) = &self.activate {
            InputAction::Activate(indices.clone())
        } else if self.refresh {
            InputAction::Refresh
        } else {
            InputAction::Redraw
        }
    }
}

/// Runtime-owned session status: whether the loop continues and the
/// user-visible status line shown in the dashboard footer.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct SessionStatus {
    quit: bool,
    export_status: Option<String>,
}

impl SessionStatus {
    /// A running session with no status line.
    pub(crate) fn running() -> Self {
        Self::default()
    }

    /// A session that should stop after the current command.
    pub(crate) fn quit() -> Self {
        Self {
            quit: true,
            export_status: None,
        }
    }

    pub(crate) fn is_quit(&self) -> bool {
        self.quit
    }

    pub(crate) fn export_status(&self) -> Option<&str> {
        self.export_status.as_deref()
    }

    pub(crate) fn set_export_status(&mut self, status: impl Into<String>) {
        self.export_status = Some(status.into());
    }
}

/// Render-owned annotation cache. It stores the cluster produced by the most
/// recent draw so an inspect-mode `Enter` can open a modal over exactly the
/// events the user last saw. Runtime owns it; `AppState` never does.
#[derive(Debug, Default, Clone)]
pub(crate) struct AnnotationRenderCache {
    pub(crate) selected_annotation_cluster: Option<Vec<AnnotationEvent>>,
}

/// The read-only workspace projection lives with the other view DTOs and is
/// re-exported here under the controller namespace.
pub(crate) use crate::app::WorkspaceView;
