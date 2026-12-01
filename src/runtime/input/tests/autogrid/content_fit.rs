use super::*;
use crate::ui::measure_panel_content;

#[test]
fn content_fit_measurement_matches_table_body() {
    let mut app = auto_grid_test_app();
    let p = &mut app.panels[0];
    p.spec_mut().panel_type = PanelType::Table;
    for (n, h) in [(0, 3), (1, 5), (3, 7), (20, 24)] {
        p.data.series = (1..=n)
            .map(|i| SeriesView {
                query_index: 0,
                name: format!("row{i:02}"),
                display_name: None,
                value: Some(i as f64),
                points: vec![],
            })
            .collect();
        assert_eq!(measure_panel_content(p, 40), Some(h));
    }
    for w in [1, 2] {
        assert_eq!(measure_panel_content(p, w), Some(2));
    }
    p.data.series.truncate(3);
    p.set_series_visible(0, false);
    p.set_series_visible(2, false);
    p.data.series[1].value = None;
    p.spec_mut().display.no_value = Some("missing".into());
    assert_eq!(measure_panel_content(p, 3), Some(5));
    let rows = crate::ui::prepare_table_rows(p);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].name, "row02");
    assert_eq!(rows[0].value, "missing");
    p.data.series.clear();
    for err in ["first\nsecond", "averylongwordwithnospaces", "Unicode 水é"] {
        p.data.last_error = Some(err.into());
        assert_eq!(
            measure_panel_content(p, 40),
            Some(if err.contains("\n") { 4 } else { 3 })
        );
    }
    for kind in [
        PanelType::Graph,
        PanelType::Unknown,
        PanelType::Stat,
        PanelType::Gauge,
        PanelType::BarGauge,
        PanelType::Heatmap,
    ] {
        p.spec_mut().panel_type = kind;
        p.data.last_error = None;
        assert_eq!(measure_panel_content(p, 40), None);
        p.data.series.clear();
        assert_eq!(measure_panel_content(p, 40), None);
        p.data.last_error = Some("bad".into());
        assert_eq!(measure_panel_content(p, 40), None);
    }
}

fn content_fit_render(
    app: &mut AppState,
    size: Size,
    label: &str,
    titles: &[&str],
) -> ratatui::buffer::Buffer {
    let buffer = auto_grid_render(app, size, label, titles);
    for item in
        crate::ui::visible_dashboard_rects(Rect::new(0, 0, size.width, size.height), &app.view())
    {
        match item.kind {
            crate::ui::DashboardRectKind::Row { collapsed, .. } => {
                let cell = buffer.cell((item.rect.x, item.rect.y)).unwrap();
                assert_eq!(cell.symbol(), if collapsed { "▶" } else { "▼" });
                if app.navigation.selected_item() == Some(item.id) {
                    assert_eq!(cell.fg, app.theme.border_selected);
                    assert!(cell.modifier.contains(ratatui::style::Modifier::BOLD));
                }
            }
            crate::ui::DashboardRectKind::Tabs { .. }
                if app.navigation.selected_item() == Some(item.id) =>
            {
                assert!((item.rect.x..item.rect.right()).any(|x| {
                    buffer
                        .cell((x, item.rect.y))
                        .unwrap()
                        .modifier
                        .contains(ratatui::style::Modifier::UNDERLINED)
                }));
            }
            _ => {}
        }
    }
    buffer
}

fn buffer_text(buffer: &ratatui::buffer::Buffer) -> String {
    buffer.content.iter().map(|cell| cell.symbol()).collect()
}

#[test]
fn content_fit_measurement_real_buffers_keep_rows_and_errors() {
    use crate::dashboard::{AutoGridOptions, DashboardAutoGrid, test_items};
    for (n, h) in [(0, 3), (1, 5), (3, 7), (20, 24)] {
        let mut app = auto_grid_test_app();
        app.panels.truncate(1);
        app.panels[0].spec_mut().panel_type = PanelType::Table;
        app.panels[0].data.series = (1..=n)
            .map(|i| SeriesView {
                query_index: 0,
                name: format!("row{i:02}"),
                display_name: None,
                value: Some(i as f64),
                points: vec![],
            })
            .collect();
        app.apply_layout(DashboardLayout::new(vec![DashboardLayoutItem::AutoGrid(
            DashboardAutoGrid {
                options: AutoGridOptions {
                    row_height: h,
                    ..Default::default()
                },
                items: test_items(vec![0]),
            },
        )]));
        assert_eq!(
            measure_panel_content(&app.panels[0], 40),
            Some(u64::from(h))
        );
        let buffer = content_fit_render(
            &mut app,
            Size::new(40, 40),
            &format!("content-fit-measure-{n}"),
            &["A"],
        );
        let text = buffer_text(&buffer);
        if n == 0 {
            assert!(text.contains("No data"));
        } else {
            assert!(text.contains("Series"));
            assert!(text.contains(&format!("row{n:02}")));
        }
    }
    let mut app = auto_grid_test_app();
    app.panels[0].spec_mut().panel_type = PanelType::Table;
    app.panels[0].data.series.clear();
    app.panels[0].data.last_error = Some("first line\nsecond line Unicode 水é".into());
    assert_eq!(measure_panel_content(&app.panels[0], 40), Some(4));
    let buffer = content_fit_render(
        &mut app,
        Size::new(40, 24),
        "content-fit-error-baseline",
        &["A"],
    );
    assert!(buffer_text(&buffer).contains("ERROR"));
    assert!(buffer_text(&buffer).contains("first line"));
}

pub(super) fn content_fit_app() -> AppState {
    use crate::dashboard::{AutoGridOptions, DashboardAutoGrid, test_items};
    let mut app = auto_grid_test_app();
    for (index, n) in [(0, 3), (1, 20), (3, 0)] {
        app.panels[index].spec_mut().panel_type = PanelType::Table;
        app.panels[index].data.series = content_rows(n);
    }
    app.apply_layout(DashboardLayout::new(vec![DashboardLayoutItem::AutoGrid(
        DashboardAutoGrid {
            options: AutoGridOptions {
                fit_content: true,
                min_height: Some(0),
                match_row_heights: false,
                ..Default::default()
            },
            items: test_items(vec![0, 1, 2, 3]),
        },
    )]));
    app
}

fn content_rows(n: usize) -> Vec<SeriesView> {
    (1..=n)
        .map(|i| SeriesView {
            query_index: 0,
            name: format!("row{i:02}"),
            display_name: None,
            value: Some(i as f64),
            points: vec![],
        })
        .collect()
}

#[test]
fn content_fit_projector_respects_matching_and_fill() {
    let mut app = content_fit_app();
    for (width, height, matching, fill, want) in [
        (
            100,
            48,
            false,
            false,
            vec![
                (1, 4, 49, 7),
                (50, 4, 49, 24),
                (1, 28, 49, 17),
                (50, 28, 49, 3),
            ],
        ),
        (
            100,
            48,
            true,
            false,
            vec![
                (1, 4, 49, 24),
                (50, 4, 49, 24),
                (1, 28, 49, 17),
                (50, 28, 49, 17),
            ],
        ),
        (
            140,
            48,
            false,
            false,
            vec![
                (1, 4, 46, 7),
                (47, 4, 46, 24),
                (93, 4, 46, 18),
                (1, 28, 46, 3),
            ],
        ),
        (
            140,
            60,
            true,
            true,
            vec![
                (1, 4, 46, 30),
                (47, 4, 46, 30),
                (93, 4, 46, 30),
                (1, 34, 46, 23),
            ],
        ),
        (
            140,
            60,
            false,
            true,
            vec![
                (1, 4, 46, 7),
                (47, 4, 46, 24),
                (93, 4, 46, 18),
                (1, 34, 46, 3),
            ],
        ),
    ] {
        let DashboardLayoutItem::AutoGrid(ref mut group) = app.layout.test_layout_mut().items[0]
        else {
            panic!()
        };
        group.options.match_row_heights = matching;
        group.options.fill_screen = fill;
        let area = Rect::new(0, 0, width, height);
        let actual = crate::ui::visible_dashboard_rects(area, &app.view())
            .iter()
            .map(|r| (r.rect.x, r.rect.y, r.rect.width, r.rect.height))
            .collect::<Vec<_>>();
        assert_eq!(
            actual, want,
            "{width}x{height} matching={matching} fill={fill}"
        );
        assert_eq!(
            app.navigation.selected_item(),
            Some(DashboardItemId::panel(0))
        );
        content_fit_render(
            &mut app,
            Size::new(width, height),
            &format!("content-fit-mixed-{width}x{height}-{matching}-{fill}"),
            &["A", "B", "C", "D"],
        );
    }
    let mut app = content_fit_app();
    assert_eq!(
        crate::ui::hit_test(&app.view(), Rect::new(0, 0, 100, 48), 51, 36),
        None
    );
    let buffer = content_fit_render(
        &mut app,
        Size::new(100, 48),
        "content-fit-gap",
        &["A", "B", "C", "D"],
    );
    assert!(buffer_text(&buffer).contains("row20"));
}

#[tokio::test]
async fn content_fit_scroll_reveals_last_row() {
    let mut app = content_fit_app();
    app.panels.truncate(1);
    app.panels[0].data.series = content_rows(20);
    let DashboardLayoutItem::AutoGrid(ref mut group) = app.layout.test_layout_mut().items[0] else {
        panic!()
    };
    group.items.truncate(1);
    let size = Size::new(100, 24);
    let buffer = content_fit_render(&mut app, size, "content-fit-home", &["A"]);
    assert!(buffer_text(&buffer).contains("row01"));
    assert!(!buffer_text(&buffer).contains("row20"));
    handle_key(key(KeyCode::End), size, &mut app).await.unwrap();
    assert_eq!(app.document_scroll, 3);
    let buffer = content_fit_render(&mut app, size, "content-fit-end", &["A"]);
    assert!(buffer_text(&buffer).contains("row20"));
    assert!(!buffer_text(&buffer).contains("row01"));
    handle_key(key(KeyCode::Home), size, &mut app)
        .await
        .unwrap();
    assert_eq!(app.document_scroll, 0);
    let buffer = content_fit_render(&mut app, size, "content-fit-home-restored", &["A"]);
    assert!(buffer_text(&buffer).contains("row01"));
}

#[tokio::test]
async fn content_fit_nested_keyboard_buffers_follow_rows_and_tabs() {
    use crate::dashboard::{AutoGridOptions, DashboardAutoGrid};
    let mut app = content_fit_app();
    app.panels.truncate(3);
    let row = RowId(0);
    let tabs = TabGroupId(0);
    let grid = |panels| {
        DashboardLayoutItem::AutoGrid(DashboardAutoGrid {
            options: AutoGridOptions {
                fit_content: true,
                min_height: Some(0),
                match_row_heights: false,
                ..Default::default()
            },
            items: crate::dashboard::test_items(panels),
        })
    };
    app.apply_layout(DashboardLayout::new(vec![DashboardLayoutItem::Row(
        DashboardRow::new(
            row,
            "R",
            false,
            false,
            vec![DashboardLayoutItem::Tabs(DashboardTabs::new(
                tabs,
                vec![
                    DashboardTab {
                        title: "First".into(),
                        children: vec![grid(vec![0, 1])],
                    },
                    DashboardTab {
                        title: "Second".into(),
                        children: vec![grid(vec![2])],
                    },
                ],
            ))],
        ),
    )]));
    let size = Size::new(140, 48);
    assert_eq!(app.visible_panel_indices(), vec![0, 1]);
    content_fit_render(&mut app, size, "content-fit-nested-initial", &["A", "B"]);
    handle_key(key(KeyCode::Enter), size, &mut app)
        .await
        .unwrap();
    assert!(app.visible_panel_indices().is_empty());
    content_fit_render(&mut app, size, "content-fit-nested-collapsed", &[]);
    handle_key(key(KeyCode::Enter), size, &mut app)
        .await
        .unwrap();
    assert_eq!(app.visible_panel_indices(), vec![0, 1]);
    content_fit_render(&mut app, size, "content-fit-nested-expanded", &["A", "B"]);
    handle_key(key(KeyCode::Down), size, &mut app)
        .await
        .unwrap();
    assert_eq!(
        app.navigation.selected_item(),
        Some(DashboardItemId::Tabs(tabs))
    );
    content_fit_render(
        &mut app,
        size,
        "content-fit-nested-tabs-focused",
        &["A", "B"],
    );
    handle_key(key(KeyCode::Right), size, &mut app)
        .await
        .unwrap();
    assert_eq!(app.visible_panel_indices(), vec![2]);
    content_fit_render(&mut app, size, "content-fit-nested-second", &["C"]);
    handle_key(key(KeyCode::Left), size, &mut app)
        .await
        .unwrap();
    assert_eq!(app.visible_panel_indices(), vec![0, 1]);
    content_fit_render(&mut app, size, "content-fit-nested-first", &["A", "B"]);
}

#[tokio::test]
async fn content_fit_gap_click_errors_shrink_and_tiny_buffers() {
    let mut app = content_fit_app();
    let size = Size::new(100, 48);
    handle_mouse(
        MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: 51,
            row: 36,
            modifiers: KeyModifiers::NONE,
        },
        size,
        &mut app,
    )
    .await
    .unwrap();
    assert_eq!(
        app.navigation.selected_item(),
        Some(DashboardItemId::panel(0))
    );
    for error in [Some("first line\nsecond 水é".to_owned()), None] {
        app.panels[1].data.series = if error.is_some() {
            vec![]
        } else {
            content_rows(20)
        };
        app.panels[1].data.last_error = error.clone();
        let item = crate::ui::visible_dashboard_rects(Rect::new(0, 0, 100, 48), &app.view())
            .into_iter()
            .find(|r| r.id == DashboardItemId::panel(1))
            .unwrap();
        assert_eq!(item.rect.height, if error.is_some() { 4 } else { 24 });
        content_fit_render(
            &mut app,
            size,
            if error.is_some() {
                "content-fit-refresh-error"
            } else {
                "content-fit-refresh-recovered"
            },
            &["A", "B", "C", "D"],
        );
    }
    app.panels.truncate(1);
    app.panels[0].data.series = content_rows(1);
    let DashboardLayoutItem::AutoGrid(ref mut group) = app.layout.test_layout_mut().items[0] else {
        panic!()
    };
    group.items.truncate(1);
    app.document_scroll = 70_000;
    crate::runtime::panel_scroll::clamp_dashboard_scroll(Rect::new(0, 0, 100, 24), &mut app);
    assert_eq!(app.document_scroll, 0);
    let buffer = content_fit_render(
        &mut app,
        Size::new(100, 24),
        "content-fit-shrink-clamped",
        &["A"],
    );
    assert!(buffer_text(&buffer).contains("row01"));
    assert!(!buffer_text(&buffer).contains("row02"));
    for (w, h) in [(3, 8), (1, 1), (0, 0)] {
        crate::runtime::panel_scroll::clamp_dashboard_scroll(Rect::new(0, 0, w, h), &mut app);
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(w, h)).unwrap();
        terminal
            .draw(|f| {
                crate::ui::draw_ui(f, &app.view());
            })
            .unwrap();
        let buffer = terminal.backend().buffer();
        assert_eq!(buffer.area, Rect::new(0, 0, w, h));
        assert!(!buffer_text(buffer).contains("row01"));
    }
}

#[tokio::test]
async fn content_fit_mouse_collapse_bounds_document_scroll() {
    let mut app = content_fit_app();
    let children = app.layout.layout().items.to_vec();
    app.apply_layout(DashboardLayout::new(vec![DashboardLayoutItem::Row(
        DashboardRow::new(RowId(0), "R", false, false, children),
    )]));
    let size = Size::new(100, 24);
    // Header remains visible at zero while content is long; collapse changes the limit.
    handle_mouse(
        MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: 1,
            row: 4,
            modifiers: KeyModifiers::NONE,
        },
        size,
        &mut app,
    )
    .await
    .unwrap();
    assert!(app.visible_panel_indices().is_empty());
    assert_eq!(app.document_scroll, 0);
    content_fit_render(&mut app, size, "content-fit-mouse-collapsed", &[]);
    app = crate::runtime::workspace::test_support::loaded_fixture(app);
    app = crate::runtime::workspace::test_support::complete_event(
        app,
        crossterm::event::Event::Mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: 1,
            row: 4,
            modifiers: KeyModifiers::NONE,
        }),
        Rect::new(0, 0, size.width, size.height),
    )
    .await;
    assert_eq!(app.visible_panel_indices(), vec![0, 1, 2, 3]);
    assert_eq!(
        app.navigation.selected_item(),
        Some(DashboardItemId::Row(RowId(0)))
    );
    content_fit_render(
        &mut app,
        size,
        "content-fit-mouse-expanded",
        &["A", "B", "C", "D"],
    );
}

#[tokio::test]
async fn content_fit_mouse_tab_switch_clamps_shorter_content() {
    use crate::dashboard::{AutoGridOptions, DashboardAutoGrid, test_items};
    let mut app = content_fit_app();
    let grid = |indices| {
        DashboardLayoutItem::AutoGrid(DashboardAutoGrid {
            options: AutoGridOptions {
                fit_content: true,
                min_height: Some(0),
                match_row_heights: false,
                ..Default::default()
            },
            items: test_items(indices),
        })
    };
    app.apply_layout(DashboardLayout::new(vec![
        grid(vec![1]),
        DashboardLayoutItem::Tabs(DashboardTabs::new(
            TabGroupId(0),
            vec![
                DashboardTab {
                    title: "First".into(),
                    children: vec![grid(vec![1])],
                },
                DashboardTab {
                    title: "Second".into(),
                    children: vec![],
                },
            ],
        )),
    ]));
    app.document_scroll = 7;
    let size = Size::new(100, 24);
    let header = crate::ui::visible_dashboard_rects(Rect::new(0, 0, 100, 24), &app.view())
        .into_iter()
        .find(|r| matches!(r.kind, crate::ui::DashboardRectKind::Tabs { .. }))
        .unwrap();
    handle_mouse(
        MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: 13,
            row: header.rect.y,
            modifiers: KeyModifiers::NONE,
        },
        size,
        &mut app,
    )
    .await
    .unwrap();
    assert_eq!(app.layout.tabs(TabGroupId(0)).unwrap().active, Some(1));
    assert_eq!(app.document_scroll, 3);
    assert_eq!(
        app.navigation.selected_item(),
        Some(DashboardItemId::Tabs(TabGroupId(0)))
    );
    content_fit_render(&mut app, size, "content-fit-tab-shortened", &["B"]);
}

#[test]
fn content_fit_hidden_header_and_formatted_table_buffer() {
    use crate::dashboard::panel::{ThresholdMode, ThresholdStep, Thresholds};
    use ratatui::style::{Color, Modifier};
    let mut app = content_fit_app();
    app.panels.truncate(1);
    let DashboardLayoutItem::AutoGrid(ref mut group) = app.layout.test_layout_mut().items[0] else {
        panic!()
    };
    group.items.truncate(1);
    app.panels[0].set_series_visible(0, false);
    app.panels[0].data.series[1].value = None;
    app.panels[0].spec_mut().display.no_value = Some("missing".into());
    app.panels[0].spec_mut().thresholds = Some(Thresholds {
        mode: ThresholdMode::Absolute,
        steps: vec![ThresholdStep {
            value: None,
            color: Color::Red,
        }],
        style: None,
    });
    let children = app.layout.layout().items.to_vec();
    app.apply_layout(DashboardLayout::new(vec![DashboardLayoutItem::Row(
        DashboardRow::new(RowId(0), "Hidden", true, true, children),
    )]));
    assert_eq!(app.visible_panel_indices(), vec![0]);
    assert_eq!(
        app.navigation.selected_item(),
        Some(DashboardItemId::panel(0))
    );
    let buffer = content_fit_render(
        &mut app,
        Size::new(100, 24),
        "content-fit-hidden-formatted",
        &["A"],
    );
    let text = buffer_text(&buffer);
    assert!(!text.contains("Hidden"));
    assert!(!text.contains("row01"));
    assert!(text.contains("row02"));
    assert!(text.contains("missing"));
    assert!(text.contains("row03"));
    assert_eq!(buffer.cell((2, 5)).unwrap().fg, app.theme.title);
    assert!(
        buffer
            .cell((2, 5))
            .unwrap()
            .modifier
            .contains(Modifier::BOLD)
    );
    assert!(
        buffer
            .content
            .iter()
            .any(|c| c.symbol() == "3" && c.fg == Color::Red)
    );
    for width in [3, 6, 10, 40] {
        assert_eq!(measure_panel_content(&app.panels[0], width), Some(6));
    }
}

#[test]
fn bounds_scroll_measurement_fits_table_errors_only() {
    let mut app = auto_grid_test_app();
    let p = &mut app.panels[0];
    p.spec_mut().panel_type = PanelType::Table;
    p.data.series.clear();
    p.data.last_error = Some("one two three four".into());
    assert_eq!(measure_panel_content(p, 10), Some(5));
    assert_eq!(measure_panel_content(p, 20), Some(3));
    assert_eq!(measure_panel_content(p, 2), Some(2));
    p.data.last_error = Some(String::new());
    assert_eq!(measure_panel_content(p, 20), Some(3));
    for kind in [
        PanelType::Graph,
        PanelType::Unknown,
        PanelType::Stat,
        PanelType::Gauge,
        PanelType::BarGauge,
        PanelType::Heatmap,
    ] {
        p.spec_mut().panel_type = kind;
        assert_eq!(measure_panel_content(p, 10), None);
    }
}
