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

//! Cross-layer scroll geometry: runtime owns the scroll decision, UI owns the
//! resulting rectangles. Keeping the two together here avoids a `ui → runtime`
//! test-only edge while preserving every geometry assertion.

use crate::app::AppState;
use crate::app::Theme;
use crate::dashboard::panel::GridUnit;
use crate::dashboard::{
    DashboardItemId, DashboardLayout, DashboardLayoutItem, DashboardRow, RowId,
};
use crate::prom::PromClient;
use crate::runtime::panel_scroll::scroll_selected_into_view;
use crate::ui::{hit_test, visible_dashboard_rects, visible_panel_rects};
use ratatui::layout::{Constraint, Direction, Layout, Margin, Rect};
use std::time::Duration;

fn panel(title: &str, grid: Option<GridUnit>) -> crate::app::PanelRuntime {
    let mut panel = crate::app::test_runtime(title);
    panel.spec_mut().grid = grid;
    panel
}

fn app_with(panels: Vec<crate::app::PanelRuntime>, layout: DashboardLayout) -> AppState {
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

fn auto_grid_app(options: crate::dashboard::AutoGridOptions) -> AppState {
    app_with(
        ["A", "B", "C", "D"]
            .into_iter()
            .map(|title| panel(title, None))
            .collect(),
        DashboardLayout::new(vec![DashboardLayoutItem::AutoGrid(
            crate::dashboard::DashboardAutoGrid {
                options,
                items: crate::dashboard::test_items(vec![0, 1, 2, 3]),
            },
        )]),
    )
}

fn filled_grid(panels: Vec<usize>) -> DashboardLayoutItem {
    DashboardLayoutItem::AutoGrid(crate::dashboard::DashboardAutoGrid {
        options: crate::dashboard::AutoGridOptions {
            fill_screen: true,
            ..Default::default()
        },
        items: crate::dashboard::test_items(panels),
    })
}

/// Local copy of the UI dashboard area calculation, used only to check the
/// rectangle the renderer would receive for a given viewport.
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

#[test]
fn auto_grid_large_document_scrolls_without_overlap() {
    let mut app = auto_grid_app(crate::dashboard::AutoGridOptions {
        max_columns: 1,
        min_column_width: 20,
        row_height: 70_002,
        fill_screen: false,
        ..Default::default()
    });
    app.navigation
        .set_selected_item(Some(DashboardItemId::panel(1)));
    scroll_selected_into_view(Rect::new(0, 0, 100, 24), &mut app);
    assert!(app.document_scroll > 20_000);
    let rects = visible_dashboard_rects(Rect::new(0, 0, 100, 24), &app.view());
    assert_eq!(rects.len(), 1);
    assert_eq!(rects[0].id, DashboardItemId::panel(1));
    assert_eq!(rects[0].rect, Rect::new(1, 4, 98, 17));
    assert_eq!(
        hit_test(&app.view(), Rect::new(0, 0, 100, 24), 1, 4)
            .unwrap()
            .id,
        DashboardItemId::panel(1)
    );
}

#[test]
fn auto_grid_resize_retains_selected_panel() {
    let mut app = auto_grid_app(crate::dashboard::AutoGridOptions::default());
    app.navigation
        .set_selected_item(Some(DashboardItemId::panel(3)));
    for (width, expected_y, expected_x) in [(140, 18, 1), (100, 18, 50), (40, 54, 1)] {
        let viewport = Rect::new(0, 0, width, 80);
        scroll_selected_into_view(viewport, &mut app);
        assert_eq!(
            app.navigation.selected_item(),
            Some(DashboardItemId::panel(3))
        );
        let inner = dashboard_inner_area(viewport);
        let rects = visible_dashboard_rects(viewport, &app.view());
        let selected = rects
            .iter()
            .find(|r| r.id == DashboardItemId::panel(3))
            .unwrap();
        assert_eq!(selected.rect.y, inner.y + expected_y);
        assert_eq!(selected.rect.x, expected_x);
        assert_eq!(
            hit_test(&app.view(), viewport, selected.rect.x, selected.rect.y)
                .unwrap()
                .id,
            selected.id
        );
    }
}

#[test]
fn auto_grid_sibling_after_large_extent_remains_reachable() {
    let mut app = auto_grid_app(crate::dashboard::AutoGridOptions {
        max_columns: 1,
        min_column_width: 45,
        row_height: 70_000,
        fill_screen: false,
        ..Default::default()
    });
    app.layout
        .test_layout_mut()
        .items
        .push(DashboardLayoutItem::Row(DashboardRow::new(
            RowId(0),
            "After",
            false,
            false,
            vec![],
        )));
    app.navigation
        .set_selected_item(Some(DashboardItemId::Row(RowId(0))));
    let viewport = Rect::new(0, 0, 100, 24);
    scroll_selected_into_view(viewport, &mut app);
    let rects = visible_dashboard_rects(viewport, &app.view());
    let header = rects
        .iter()
        .find(|r| r.id == DashboardItemId::Row(RowId(0)))
        .unwrap();
    assert_eq!(header.rect.height, 1);
    assert!(header.disclosure_rect.is_some());
}

#[test]
fn fill_screen_resize_reconciles_stored_scroll() {
    let mut app = app_with(
        ["A", "B", "C", "D"]
            .into_iter()
            .map(|title| panel(title, None))
            .collect(),
        DashboardLayout::new(vec![filled_grid(vec![0, 1, 2, 3])]),
    );
    app.navigation
        .set_selected_item(Some(DashboardItemId::panel(3)));
    for (viewport, scroll, want) in [
        (Rect::new(0, 0, 140, 48), 0, Rect::new(1, 25, 46, 20)),
        (Rect::new(0, 0, 40, 24), 18, Rect::new(1, 4, 38, 17)),
        (Rect::new(0, 0, 100, 48), 0, Rect::new(50, 25, 49, 20)),
    ] {
        scroll_selected_into_view(viewport, &mut app);
        assert_eq!(app.document_scroll, scroll);
        assert_eq!(
            app.navigation.selected_item(),
            Some(DashboardItemId::panel(3))
        );
        let rect = visible_panel_rects(viewport, &app.view())
            .into_iter()
            .find(|(_, i)| *i == 3)
            .unwrap()
            .0;
        assert_eq!(rect, want);
        assert_eq!(
            hit_test(&app.view(), viewport, rect.x, rect.y).unwrap().id,
            DashboardItemId::panel(3)
        );
    }
}
