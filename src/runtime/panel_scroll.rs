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

//! Runtime orchestration for document and panel-body scrolling.
//!
//! Geometry decisions live in `ui`; every write to `AppState` goes through
//! `AppCommand` dispatch from this module.

use crate::app::panel_scroll::BodyScrollAction;
use crate::app::{AppCommand, AppMode, AppState};
use crate::ui;
use ratatui::layout::Rect;
use std::time::Instant;

/// Aligns stored body offsets with the currently rendered geometries.
pub(crate) fn reconcile_panel_body_scroll(viewport: Rect, app: &mut AppState) {
    let present = app
        .view()
        .panels
        .iter()
        .map(|panel| panel.id.clone())
        .collect::<std::collections::HashSet<_>>();
    let geometries = ui::panel_body_geometries(viewport, &app.view());
    app.reconcile_panel_body_scroll(&present, &geometries);
}

/// Scrolls the selected panel body, reconciling geometry first.
pub(crate) fn scroll_selected_body(viewport: Rect, app: &mut AppState, action: BodyScrollAction) {
    reconcile_panel_body_scroll(viewport, app);
    let selected = crate::app::view_selected_panel_id(&app.view());
    let geometry = ui::panel_body_geometries(viewport, &app.view())
        .into_iter()
        .find(|geometry| Some(&geometry.id) == selected.as_ref() && geometry.capacity > 0);
    if let Some(geometry) = geometry {
        app.scroll_selected_body(&geometry, action);
    }
}

/// Moves the selected item into view. Flat panel layouts keep the grid-backed
/// heuristic owned by `AppState`; structured layouts use UI geometry and the
/// runtime writes the resulting offset through `AppCommand`.
pub(crate) fn scroll_selected_into_view(viewport: Rect, app: &mut AppState) {
    let view = app.view();
    if view
        .layout
        .layout()
        .items
        .iter()
        .all(|item| matches!(item, crate::dashboard::DashboardLayoutItem::Panel(_)))
    {
        app.scroll_to_selected_panel();
        return;
    }
    if let Some(offset) = ui::selected_document_offset(viewport, &view) {
        let _ = app.dispatch(AppCommand::SetDocumentScroll(offset));
    }
}

/// Clamps the document offset to the current viewport.
pub(crate) fn clamp_dashboard_scroll(viewport: Rect, app: &mut AppState) {
    if let Some(offset) = ui::clamped_document_offset(viewport, &app.view()) {
        let _ = app.dispatch(AppCommand::SetDocumentScroll(offset));
    }
}

/// Restores presentation invariants after a refresh completed at `before`.
pub(crate) fn reconcile_after_refresh(viewport: Rect, app: &mut AppState, before: Instant) {
    let schedule = app.refresh_schedule();
    if schedule.last != before && matches!(app.view().mode, AppMode::Normal | AppMode::Inspect) {
        scroll_selected_into_view(viewport, app);
        clamp_dashboard_scroll(viewport, app);
    }
    reconcile_panel_body_scroll(viewport, app);
    app.apply_document_change();
}
