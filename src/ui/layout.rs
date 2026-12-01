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

use crate::{
    app::{AppMode, DashboardView, PanelRuntime, panel_scroll::PanelBodyGeometry},
    dashboard::{DashboardItemId, DashboardLayoutItem, PanelId, RowId, TabGroupId},
};
use ratatui::prelude::*;

use super::panels::body::{PanelBodyMetrics, panel_body_metrics};

mod autogrid;
mod document;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DashboardRect {
    pub(crate) id: DashboardItemId,
    pub(crate) rect: Rect,
    pub(crate) disclosure_rect: Option<Rect>,
    pub(crate) kind: DashboardRectKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum DashboardRectKind {
    Row {
        row_id: RowId,
        depth: usize,
        collapsed: bool,
    },
    Tabs {
        group_id: TabGroupId,
        depth: usize,
    },
    TabEmpty {
        group_id: TabGroupId,
    },
    Panel {
        id: PanelId,
        content_fit: bool,
        body_scroll: bool,
        body_offset: u64,
    },
}

pub(crate) fn centered_rect(percent_x: u16, percent_y: u16, area: Rect) -> Rect {
    let vertical = Layout::vertical([
        Constraint::Percentage((100 - percent_y) / 2),
        Constraint::Percentage(percent_y),
        Constraint::Percentage((100 - percent_y) / 2),
    ])
    .split(area);

    Layout::horizontal([
        Constraint::Percentage((100 - percent_x) / 2),
        Constraint::Percentage(percent_x),
        Constraint::Percentage((100 - percent_x) / 2),
    ])
    .split(vertical[1])[1]
}

/// Returns a list of (Rect, panel identity) for all panels to be rendered.
pub(crate) fn calculate_grid_layout(area: Rect, app: &DashboardView<'_>) -> Vec<(Rect, PanelId)> {
    let mut results = Vec::new();

    // Grafana uses a 24-column grid; y/h units are arbitrary grid rows.
    let grid_cols: u16 = 24;
    let cell_w = std::cmp::max(1, area.width / grid_cols);
    // Heuristic: choose a usable cell height from terminal height (min 3 rows per h-unit)
    let cell_h = std::cmp::max(3, area.height / 24);

    // Render grid-backed panels with scroll offset
    let scroll_offset = app.document_scroll as u16 * cell_h;

    for p in app.panels {
        if let Some(g) = p.spec.grid {
            if g.x < 0 || g.y < 0 || g.w <= 0 || g.h <= 0 {
                continue;
            }
            let x = area.x.saturating_add((g.x as u16).saturating_mul(cell_w));
            let y_absolute = (g.y as u16).saturating_mul(cell_h);

            // Apply scroll offset
            if y_absolute < scroll_offset {
                // Panel is scrolled out of view at the top
                continue;
            }
            let y = area
                .y
                .saturating_add(y_absolute.saturating_sub(scroll_offset));

            let w = (g.w as u16).saturating_mul(cell_w);
            let h = (g.h as u16).saturating_mul(cell_h);

            // Skip panels that are completely below the visible area
            if y >= area.bottom() {
                continue;
            }

            // Clamp to area
            let rect = Rect {
                x,
                y,
                width: w.min(area.right().saturating_sub(x)),
                height: h.min(area.bottom().saturating_sub(y)),
            };
            if rect.width >= 8 && rect.height >= 4 {
                results.push((rect, p.id.clone()));
            }
        }
    }

    // Extras (panels without grid)
    let extras: Vec<&PanelRuntime> = app
        .panels
        .iter()
        .filter(|p| p.spec.grid.is_none())
        .collect();
    if !extras.is_empty() {
        // Place extras in a vertical stack under the grid.
        let max_y_h = app
            .panels
            .iter()
            .filter_map(|p| {
                let g = p.spec.grid?;
                Some(g.y + g.h)
            })
            .max()
            .unwrap_or(0);

        let start_y_px = area
            .y
            .saturating_add((max_y_h as u16).saturating_mul(cell_h));

        if start_y_px < area.bottom() {
            let extras_area = Rect {
                x: area.x,
                y: start_y_px,
                width: area.width,
                height: area.bottom().saturating_sub(start_y_px),
            };

            // Reuse two-column layout for extras, keeping their stable identities.
            let extra_ids: Vec<PanelId> = extras.iter().map(|panel| panel.id.clone()).collect();
            let extra_rects = calculate_two_column_layout_subset(extras_area, app, &extra_ids);
            results.extend(extra_rects);
        }
    }

    results
}

pub(crate) fn calculate_two_column_layout(
    area: Rect,
    app: &DashboardView<'_>,
) -> Vec<(Rect, PanelId)> {
    let ids = app
        .panels
        .iter()
        .map(|panel| panel.id.clone())
        .collect::<Vec<_>>();
    calculate_two_column_layout_subset(area, app, &ids)
}

pub(crate) fn calculate_two_column_layout_subset(
    area: Rect,
    app: &DashboardView<'_>,
    panel_ids: &[PanelId],
) -> Vec<(Rect, PanelId)> {
    let mut results = Vec::new();
    if panel_ids.is_empty() {
        return results;
    }

    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
        .split(area);

    let panel_height = 12u16;
    let rows_fit = (area.height / panel_height).saturating_mul(2).max(1) as usize;

    // Scroll handling
    // If we are rendering the main list (not extras), we use app.document_scroll.
    // If we are rendering extras, we might want independent scroll or just show what fits.
    // For now, use app.document_scroll only if we are rendering the full list (heuristic).
    // Or better: always use it, but clamp it.

    let start = app
        .document_scroll
        .min(panel_ids.len().saturating_sub(rows_fit));
    let end = (start + rows_fit).min(panel_ids.len());

    let visible_ids = &panel_ids[start..end];

    let mut left_ids = Vec::new();
    let mut right_ids = Vec::new();

    for (i, id) in visible_ids.iter().enumerate() {
        if i % 2 == 0 {
            left_ids.push(id.clone());
        } else {
            right_ids.push(id.clone());
        }
    }

    let left_chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints(vec![Constraint::Length(panel_height); left_ids.len()])
        .split(cols[0]);

    let right_chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints(vec![Constraint::Length(panel_height); right_ids.len()])
        .split(cols[1]);

    for (rect, id) in left_chunks.iter().zip(left_ids) {
        results.push((*rect, id));
    }
    for (rect, id) in right_chunks.iter().zip(right_ids) {
        results.push((*rect, id));
    }

    results
}

fn dashboard_inner_area(area: Rect) -> Rect {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Min(5),
            Constraint::Length(2),
        ])
        .split(area);

    chunks[1].inner(Margin {
        vertical: 1,
        horizontal: 1,
    })
}

pub(crate) fn visible_dashboard_rects(area: Rect, app: &DashboardView<'_>) -> Vec<DashboardRect> {
    let inner_area = dashboard_inner_area(area);

    if app.mode == AppMode::Fullscreen || app.mode == AppMode::FullscreenInspect {
        return crate::app::view_selected_panel_id(app)
            .map(|id| {
                let body_scroll = app
                    .layout
                    .auto_grid_settings_for_panel(&id)
                    .is_some_and(|(o, fit)| o.max_height.is_some() && fit.unwrap_or(o.fit_content))
                    && crate::app::view_panel(app, &id).is_some_and(|p| {
                        p.spec.panel_type == crate::dashboard::panel::PanelType::Table
                    });
                vec![DashboardRect {
                    id: DashboardItemId::Panel(id.clone()),
                    rect: inner_area,
                    disclosure_rect: None,
                    kind: DashboardRectKind::Panel {
                        id,
                        content_fit: body_scroll,
                        body_scroll,
                        body_offset: 0,
                    },
                }]
            })
            .unwrap_or_default();
    }

    let structurally_flat = app
        .layout
        .layout()
        .items
        .iter()
        .all(|item| matches!(item, DashboardLayoutItem::Panel(_)));
    if structurally_flat {
        let panel_rects = if app.panels.iter().any(|p| p.spec.grid.is_some()) {
            calculate_grid_layout(inner_area, app.view())
        } else {
            calculate_two_column_layout(inner_area, app.view())
        };
        return panel_rects
            .into_iter()
            .map(|(rect, id)| panel_rect(id, rect))
            .collect();
    }

    let (projected, cell_h) = projected_dashboard_rects(inner_area, app.view());

    let limit = document_scroll_limit(&projected, inner_area.height, cell_h);
    let scroll_offset = u64::try_from(app.document_scroll.min(limit))
        .unwrap_or(u64::MAX)
        .saturating_mul(u64::from(cell_h));
    projected
        .into_iter()
        .filter_map(|item| document::clip_projected_rect(item, inner_area, scroll_offset))
        .collect()
}

fn projected_dashboard_rects(
    area: Rect,
    app: &DashboardView<'_>,
) -> (Vec<document::ProjectedDashboardRect>, u16) {
    document::project_dashboard(area, app.view())
}

fn document_scroll_limit(
    items: &[document::ProjectedDashboardRect],
    viewport_height: u16,
    cell_h: u16,
) -> usize {
    let extent = items
        .iter()
        .map(|item| item.rect.y.saturating_add(item.rect.height))
        .max()
        .unwrap_or(0);
    let quantum = u64::from(cell_h.max(1));
    let limit = extent
        .saturating_sub(u64::from(viewport_height))
        .div_ceil(quantum)
        // A short final fragment must remain visible even in a tiny viewport.
        .min(extent.saturating_sub(1) / quantum);
    usize::try_from(limit).unwrap_or(usize::MAX)
}

/// Pure clamp decision: the document offset that fits `area`, if it differs
/// from the current one. The runtime owns the `AppCommand` write.
pub(crate) fn clamped_document_offset(area: Rect, view: &DashboardView<'_>) -> Option<usize> {
    if view
        .layout
        .layout()
        .items
        .iter()
        .all(|item| matches!(item, DashboardLayoutItem::Panel(_)))
    {
        return None;
    }
    let inner = dashboard_inner_area(area);
    let (items, cell_h) = projected_dashboard_rects(inner, view);
    let clamped = view
        .document_scroll
        .min(document_scroll_limit(&items, inner.height, cell_h));
    (clamped != view.document_scroll).then_some(clamped)
}

/// Pure scroll decision: where the selected item should be placed in `area`.
/// Flat panel layouts keep their grid-backed heuristic in [`AppState`]; the
/// runtime applies that offset through its scroll command path.
pub(crate) fn selected_document_offset(area: Rect, view: &DashboardView<'_>) -> Option<usize> {
    let selected = view.navigation.selected_item()?;
    if view
        .layout
        .layout()
        .items
        .iter()
        .all(|item| matches!(item, DashboardLayoutItem::Panel(_)))
    {
        return None;
    }
    let inner = dashboard_inner_area(area);
    if inner.is_empty() {
        return None;
    }
    let (items, cell_h) = projected_dashboard_rects(inner, view);
    let limit = document_scroll_limit(&items, inner.height, cell_h);
    let item = items.into_iter().find(|item| {
        item.id == selected && !matches!(item.kind, DashboardRectKind::TabEmpty { .. })
    })?;
    let cell_h = u64::from(cell_h.max(1));
    let top_delta = item.rect.y;
    let bottom_delta = item
        .rect
        .y
        .saturating_add(item.rect.height)
        .saturating_sub(u64::from(inner.height));
    let lower = usize::try_from(bottom_delta.div_ceil(cell_h)).unwrap_or(usize::MAX);
    let upper = usize::try_from(top_delta / cell_h).unwrap_or(usize::MAX);
    Some(
        if item.rect.height > u64::from(inner.height) {
            upper
        } else {
            view.document_scroll.clamp(lower, upper.max(lower))
        }
        .min(limit),
    )
}

fn panel_rect(id: PanelId, rect: Rect) -> DashboardRect {
    DashboardRect {
        id: DashboardItemId::Panel(id.clone()),
        rect,
        disclosure_rect: None,
        kind: DashboardRectKind::Panel {
            id,
            content_fit: false,
            body_scroll: false,
            body_offset: 0,
        },
    }
}

#[cfg(test)]
pub(crate) fn visible_panel_rects(area: Rect, app: &DashboardView<'_>) -> Vec<(Rect, usize)> {
    visible_dashboard_rects(area, app.view())
        .into_iter()
        .filter_map(|item| match item.kind {
            DashboardRectKind::Panel { id, .. } => {
                crate::app::view_panel_index(app.view(), &id).map(|index| (item.rect, index))
            }
            DashboardRectKind::Row { .. }
            | DashboardRectKind::Tabs { .. }
            | DashboardRectKind::TabEmpty { .. } => None,
        })
        .collect()
}

/// Determines which visible dashboard item is located at the given coordinates.
///
/// # Arguments
///
/// * `app` - The application state.
/// * `area` - The total area available for charts.
/// * `x` - The x-coordinate of the mouse event.
/// * `y` - The y-coordinate of the mouse event.
///
/// # Returns
///
/// A copy of the hit rectangle, including its disclosure target for rows.
pub(crate) fn hit_test(
    app: &DashboardView<'_>,
    area: Rect,
    x: u16,
    y: u16,
) -> Option<DashboardRect> {
    let inner_area = dashboard_inner_area(area);

    if !inner_area.contains(ratatui::layout::Position { x, y }) {
        return None;
    }

    visible_dashboard_rects(area, app.view())
        .into_iter()
        .find(|item| {
            !matches!(item.kind, DashboardRectKind::TabEmpty { .. })
                && item.rect.contains(ratatui::layout::Position { x, y })
        })
}

/// Read only: document clipping and local offsets remain distinct until rendering.
pub(crate) fn panel_render_context(
    app: &DashboardView<'_>,
    item: &DashboardRect,
) -> Option<super::panels::PanelRenderContext> {
    let DashboardRectKind::Panel {
        id,
        content_fit,
        body_scroll,
        body_offset,
    } = &item.kind
    else {
        return None;
    };
    Some(super::panels::PanelRenderContext {
        index: id.source_index(),
        content_fit: *content_fit,
        body_offset: *body_offset,
        local_body_offset: if *body_scroll {
            app.panel_scroll.offset(id)
        } else {
            0
        },
    })
}

pub(crate) struct PanelBodyViewport {
    pub(crate) id: PanelId,
    pub(crate) body_rect: Rect,
    pub(crate) metrics: PanelBodyMetrics,
}

/// Body geometry derived from the same clipped rectangles used by both
/// renderers. The scroll state consumes this without importing the UI.
pub(crate) fn panel_body_geometries(
    viewport: Rect,
    app: &DashboardView<'_>,
) -> Vec<PanelBodyGeometry> {
    panel_body_viewports(viewport, app.view())
        .into_iter()
        .filter_map(|body| {
            let panel = crate::app::view_panel(app, &body.id)?;
            Some(PanelBodyGeometry {
                id: body.id,
                identity: panel.body_identity(),
                capacity: body.metrics.capacity,
                max_local_offset: body.metrics.max_local_offset(),
            })
        })
        .collect()
}

/// Input geometry comes from the same clipped rectangles used by both renderers.
pub(crate) fn panel_body_viewports(
    viewport: Rect,
    app: &DashboardView<'_>,
) -> Vec<PanelBodyViewport> {
    visible_dashboard_rects(viewport, app.view())
        .into_iter()
        .filter_map(|item| {
            let DashboardRectKind::Panel {
                id,
                body_scroll: true,
                body_offset,
                ..
            } = item.kind
            else {
                return None;
            };
            let panel = crate::app::view_panel(app, &id)?;
            let metrics = panel_body_metrics(panel, item.rect.width, item.rect.height, body_offset);
            let inner = item.rect.inner(Margin::new(1, 1));
            let header = if panel.data.last_error.is_some() && panel.data.series.is_empty() {
                0
            } else {
                2.min(inner.height)
            };
            Some(PanelBodyViewport {
                id,
                body_rect: Rect::new(
                    inner.x,
                    inner.y.saturating_add(header),
                    inner.width,
                    metrics.capacity,
                ),
                metrics,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    mod auto_grid;
    mod bounds_scroll;
    mod content_fit;
    mod fill_screen;
    use super::*;
    use crate::app::AppState;
    fn project_fixed_auto_grid(
        x: u16,
        w: u16,
        y: u64,
        h: u16,
        options: &crate::dashboard::AutoGridOptions,
        indices: &[usize],
    ) -> super::autogrid::AutoGridProjection {
        super::autogrid::project_auto_grid(
            x,
            w,
            y,
            h,
            options,
            &crate::dashboard::test_items(indices.to_vec()),
            |_, _| None,
        )
    }

    use crate::{
        app::Theme,
        dashboard::{
            DashboardItemId, DashboardLayout, DashboardLayoutItem, DashboardRow, DashboardTab,
            DashboardTabs, RowId, TabGroupId, panel::GridUnit,
        },
        prom::PromClient,
    };
    use std::time::Duration;

    fn panel(title: &str, grid: Option<GridUnit>) -> PanelRuntime {
        let mut panel = crate::app::test_runtime(title);
        panel.spec_mut().grid = grid;
        panel
    }

    fn app_with(panels: Vec<PanelRuntime>, layout: DashboardLayout) -> crate::app::AppState {
        let mut app = AppState::new_test(
            PromClient::new("http://127.0.0.1:9".to_string()),
            Duration::from_secs(300),
            Duration::from_secs(5),
            Duration::from_secs(60),
            "Rows".to_string(),
            panels,
            0,
            Theme::default(),
            "dashed".to_string(),
        );
        app.apply_layout(layout);
        app
    }

    fn nested_row_app() -> crate::app::AppState {
        app_with(
            vec![
                panel(
                    "Visible child",
                    Some(GridUnit {
                        x: 0,
                        y: 0,
                        w: 24,
                        h: 2,
                    }),
                ),
                panel(
                    "Collapsed child",
                    Some(GridUnit {
                        x: 0,
                        y: 0,
                        w: 24,
                        h: 2,
                    }),
                ),
            ],
            DashboardLayout::new(vec![DashboardLayoutItem::Row(DashboardRow::new(
                RowId(0),
                "Expanded",
                false,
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
            ))]),
        )
    }

    #[test]
    fn row_projection_offsets_nested_grid_panels_and_collapses_subtrees() {
        let app = nested_row_app();

        let rects = visible_dashboard_rects(Rect::new(0, 0, 120, 50), &app.view());

        assert_eq!(rects.len(), 3);
        assert!(matches!(
            rects[0].kind,
            DashboardRectKind::Row {
                row_id,
                depth: 0,
                collapsed: false,
            } if row_id == RowId(0)
        ));
        assert_eq!(rects[0].rect.height, 1);
        assert!(matches!(
            &rects[1].kind,
            DashboardRectKind::Panel {
                id,
                content_fit: false,
                body_scroll: false,
                body_offset: 0,
            } if *id == PanelId::source(0)
        ));
        assert_eq!(rects[1].id, DashboardItemId::panel(0));
        assert_eq!(rects[1].rect.y, rects[0].rect.bottom());
        assert!(matches!(
            rects[2].kind,
            DashboardRectKind::Row {
                row_id,
                depth: 1,
                collapsed: true,
            } if row_id == RowId(1)
        ));
        assert_eq!(rects[2].rect.y, rects[1].rect.bottom());
        assert!(
            rects
                .iter()
                .all(|item| item.id != DashboardItemId::panel(1))
        );
    }

    #[test]
    fn hidden_header_row_is_layout_transparent() {
        let grid = GridUnit {
            x: 3,
            y: 2,
            w: 9,
            h: 2,
        };
        let hidden = app_with(
            vec![panel("Panel", Some(grid))],
            DashboardLayout::new(vec![DashboardLayoutItem::Row(DashboardRow::new(
                RowId(0),
                "Hidden",
                true,
                true,
                vec![DashboardLayoutItem::panel(0)],
            ))]),
        );
        let flat = app_with(vec![panel("Panel", Some(grid))], DashboardLayout::flat(1));

        let hidden_rects = visible_dashboard_rects(Rect::new(0, 0, 120, 50), &hidden.view());
        let flat_rects = visible_dashboard_rects(Rect::new(0, 0, 120, 50), &flat.view());

        assert_eq!(hidden_rects.len(), 1);
        assert_eq!(hidden_rects[0].id, DashboardItemId::panel(0));
        assert_eq!(hidden_rects[0].rect, flat_rects[0].rect);
        assert!(hidden_rects[0].disclosure_rect.is_none());
    }

    #[test]
    fn sibling_hidden_header_rows_flow_their_local_grid_children() {
        let grid = GridUnit {
            x: 0,
            y: 0,
            w: 24,
            h: 2,
        };
        let app = app_with(
            vec![
                panel("First child", Some(grid)),
                panel("Second child", Some(grid)),
            ],
            DashboardLayout::new(vec![
                DashboardLayoutItem::Row(DashboardRow::new(
                    RowId(0),
                    "Hidden first",
                    false,
                    true,
                    vec![DashboardLayoutItem::panel(0)],
                )),
                DashboardLayoutItem::Row(DashboardRow::new(
                    RowId(1),
                    "Hidden second",
                    false,
                    true,
                    vec![DashboardLayoutItem::panel(1)],
                )),
            ]),
        );

        let rects = visible_dashboard_rects(Rect::new(0, 0, 120, 50), &app.view());

        assert_eq!(rects.len(), 2);
        assert_eq!(rects[0].id, DashboardItemId::panel(0));
        assert_eq!(rects[1].id, DashboardItemId::panel(1));
        assert!(rects[0].rect.bottom() <= rects[1].rect.y);
    }

    #[test]
    fn tabs_project_only_active_content_below_the_bar() {
        let grid = GridUnit {
            x: 0,
            y: 0,
            w: 24,
            h: 2,
        };
        let id = TabGroupId(0);
        let app = app_with(
            vec![panel("CPU", Some(grid)), panel("Memory", Some(grid))],
            DashboardLayout::new(vec![DashboardLayoutItem::Tabs(DashboardTabs::new(
                id,
                vec![
                    DashboardTab {
                        title: "CPU".into(),
                        children: vec![DashboardLayoutItem::panel(0)],
                    },
                    DashboardTab {
                        title: "Memory".into(),
                        children: vec![DashboardLayoutItem::panel(1)],
                    },
                ],
            ))]),
        );

        let rects = visible_dashboard_rects(Rect::new(0, 0, 120, 50), &app.view());

        assert!(matches!(
            rects[0].kind,
            DashboardRectKind::Tabs {
                group_id,
                depth: 0
            } if group_id == id
        ));
        assert_eq!(rects[1].id, DashboardItemId::panel(0));
        assert!(rects[0].rect.bottom() <= rects[1].rect.y);
        assert!(
            rects
                .iter()
                .all(|item| item.id != DashboardItemId::panel(1))
        );
    }

    #[test]
    fn empty_active_tab_gets_decorative_non_hit_testable_line() {
        let id = TabGroupId(0);
        let app = app_with(
            vec![],
            DashboardLayout::new(vec![DashboardLayoutItem::Tabs(DashboardTabs::new(
                id,
                vec![DashboardTab {
                    title: "Empty".into(),
                    children: vec![],
                }],
            ))]),
        );
        let area = Rect::new(0, 0, 80, 20);
        let rects = visible_dashboard_rects(area, &app.view());
        assert_eq!(rects.len(), 2);
        assert!(
            matches!(rects[1].kind, DashboardRectKind::TabEmpty { group_id } if group_id == id)
        );
        assert!(hit_test(&app.view(), area, rects[1].rect.x, rects[1].rect.y).is_none());
    }

    #[test]
    fn row_free_projection_preserves_legacy_panel_vector_growth() {
        let mut app = app_with(vec![panel("CPU", None)], DashboardLayout::flat(1));
        app.panels.push(panel("Memory", None));
        app.panels[1].id = PanelId::source(1);

        let rects = visible_dashboard_rects(Rect::new(0, 0, 120, 50), &app.view());
        let panel_indices = rects
            .into_iter()
            .filter_map(|item| match item.kind {
                DashboardRectKind::Panel { id, .. } => {
                    crate::app::view_panel_index(&app.view(), &id)
                }
                DashboardRectKind::Row { .. }
                | DashboardRectKind::Tabs { .. }
                | DashboardRectKind::TabEmpty { .. } => None,
            })
            .collect::<Vec<_>>();

        assert_eq!(panel_indices, vec![0, 1]);
    }

    #[test]
    fn hit_test_returns_row_and_separate_disclosure_target() {
        let app = nested_row_app();
        let area = Rect::new(0, 0, 100, 40);
        let row = visible_dashboard_rects(area, &app.view())
            .into_iter()
            .find(|item| item.id == DashboardItemId::Row(RowId(0)))
            .unwrap();
        let disclosure = row.disclosure_rect.unwrap();

        let disclosure_hit = hit_test(&app.view(), area, disclosure.x, disclosure.y).unwrap();
        let header_hit = hit_test(&app.view(), area, row.rect.right() - 1, row.rect.y).unwrap();

        assert_eq!(disclosure_hit.id, DashboardItemId::Row(RowId(0)));
        assert_eq!(disclosure_hit.disclosure_rect, Some(disclosure));
        assert_eq!(header_hit.id, DashboardItemId::Row(RowId(0)));
        assert!(!disclosure.contains(Position {
            x: row.rect.right() - 1,
            y: row.rect.y,
        }));
    }
}
