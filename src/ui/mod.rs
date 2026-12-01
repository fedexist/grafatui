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

use crate::annotations::AnnotationEvent;
pub(crate) use crate::app::WorkspaceView;

mod annotations;
mod draw;
mod format;
mod layout;
mod panels;
mod tabs;

/// State produced by a draw that belongs to the renderer, not the dashboard.
/// The event loop stores it after drawing and before recording a capture.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct RenderResult {
    pub(crate) selected_annotation_cluster: Option<Vec<AnnotationEvent>>,
}

/// Draws one workspace from a read-only projection. No dashboard or workspace
/// state is mutated; all render-owned output is returned in `RenderResult`.
pub(crate) fn draw_workspace_ui(
    frame: &mut ratatui::Frame,
    view: &WorkspaceView<'_>,
) -> RenderResult {
    draw::draw_ui_with_tabs(
        frame,
        view.dashboard(),
        if view.dashboard_count > 1 {
            Some((&view.titles, view.active_index))
        } else {
            None
        },
        view.status,
        view.recording,
    )
}

/// Shared content geometry for rendering, input hit testing and scroll clamping.
pub(crate) fn dashboard_viewport(
    viewport: ratatui::layout::Rect,
    has_workspace_tabs: bool,
) -> ratatui::layout::Rect {
    let tab_rows = u16::from(has_workspace_tabs).min(viewport.height);
    ratatui::layout::Rect::new(
        viewport.x,
        viewport.y.saturating_add(tab_rows),
        viewport.width,
        viewport.height.saturating_sub(tab_rows),
    )
}

pub(crate) use annotations::{annotation_cluster_page_size, render_annotation_modal};
#[cfg(test)]
pub(crate) use draw::draw_ui;
#[cfg(test)]
pub(crate) use draw::tests::capture_buffer;
pub(crate) use format::{format_time, get_hash_color, value_to_heatmap_color};
#[cfg(test)]
pub(crate) use layout::visible_panel_rects;
pub(crate) use layout::{
    DashboardRectKind, clamped_document_offset, hit_test, selected_document_offset,
    visible_dashboard_rects,
};
pub(crate) use panels::body::{
    error_body_window, measure_panel_content, panel_body_offset, prepare_table_rows,
};
pub(crate) use panels::{NoticeLevel, PanelRenderContext, calculate_y_bounds, data_notice};
pub(crate) use tabs::{render_tab_bar, tab_at, tab_bar_geometry};

pub(crate) use layout::{panel_body_geometries, panel_body_viewports, panel_render_context};
