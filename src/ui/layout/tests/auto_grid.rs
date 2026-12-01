use super::*;

#[test]
fn auto_grid_solver_reflows_at_minimum_width_breakpoints() {
    use super::project_fixed_auto_grid as project_auto_grid;
    use crate::dashboard::AutoGridOptions;
    let options = AutoGridOptions::default();
    for (width, columns) in [(44, 1), (45, 1), (89, 1), (90, 2), (134, 2), (135, 3)] {
        let projected = project_auto_grid(5, width, 7, 0, &options, &[8, 3, 6, 2]);
        assert_eq!(projected.panels[columns].rect.y, 25, "width={width}");
        assert_eq!(
            projected
                .panels
                .iter()
                .map(|p| p.id.source_index())
                .collect::<Vec<_>>(),
            vec![8, 3, 6, 2]
        );
        assert_eq!(projected.panels[0].rect.x, 5);
        assert_eq!(projected.content_height, if columns == 1 { 72 } else { 36 });
    }
    let projected = project_auto_grid(0, 136, 0, 0, &options, &[0, 1, 2, 3]);
    assert_eq!(
        projected
            .panels
            .iter()
            .take(3)
            .map(|p| (p.rect.x, p.rect.width))
            .collect::<Vec<_>>(),
        vec![(0, 46), (46, 45), (91, 45)]
    );
    assert_eq!(projected.panels[3].rect.y, 18);
}

#[test]
fn auto_grid_solver_handles_empty_small_and_large_documents() {
    use super::project_fixed_auto_grid as project_auto_grid;
    use crate::dashboard::AutoGridOptions;
    let options = AutoGridOptions {
        max_columns: 3,
        min_column_width: 20,
        row_height: 70_000,
        fill_screen: false,
        ..Default::default()
    };
    assert_eq!(
        project_auto_grid(0, 0, 0, 0, &options, &[0]).content_height,
        0
    );
    assert!(
        project_auto_grid(0, 40, 0, 0, &options, &[])
            .panels
            .is_empty()
    );
    let small = project_auto_grid(0, 1, 0, 0, &options, &[0, 1]);
    assert_eq!(small.panels[0].rect.width, 1);
    assert_eq!(small.panels[1].rect.y, 70_000);
    let large = project_auto_grid(2, 19, 70_000, 0, &options, &[0, 1, 2]);
    assert_eq!(
        large.panels.iter().map(|p| p.rect.y).collect::<Vec<_>>(),
        vec![70_000, 140_000, 210_000]
    );
    assert_eq!(large.content_height, 210_000);
    let capped = project_auto_grid(
        0,
        200,
        0,
        0,
        &AutoGridOptions {
            max_columns: 2,
            min_column_width: 20,
            row_height: 10,
            fill_screen: false,
            ..Default::default()
        },
        &[0, 1, 2],
    );
    assert_eq!(capped.panels[2].rect.y, 10);
    let fewer = project_auto_grid(0, 200, 0, 0, &options, &[0]);
    assert_eq!(fewer.panels[0].rect.width, 200);
}

#[test]
fn auto_grid_nested_projection_respects_active_and_collapsed_branches() {
    use crate::dashboard::{AutoGridOptions, DashboardAutoGrid};
    let row = RowId(0);
    let tabs = TabGroupId(0);
    let mut app = app_with(
        ["A", "B", "C"]
            .into_iter()
            .map(|title| panel(title, None))
            .collect(),
        DashboardLayout::new(vec![DashboardLayoutItem::Row(DashboardRow::new(
            row,
            "R",
            false,
            false,
            vec![DashboardLayoutItem::Tabs(DashboardTabs::new(
                tabs,
                vec![
                    DashboardTab {
                        title: "First".into(),
                        children: vec![DashboardLayoutItem::AutoGrid(DashboardAutoGrid {
                            options: AutoGridOptions::default(),
                            items: crate::dashboard::test_items(vec![0, 1]),
                        })],
                    },
                    DashboardTab {
                        title: "Second".into(),
                        children: vec![DashboardLayoutItem::AutoGrid(DashboardAutoGrid {
                            options: AutoGridOptions::default(),
                            items: crate::dashboard::test_items(vec![2]),
                        })],
                    },
                ],
            ))],
        ))]),
    );
    let viewport = Rect::new(0, 0, 140, 40);
    let visible = visible_dashboard_rects(viewport, &app.view());
    assert_eq!(
        visible.iter().map(|r| r.id.clone()).collect::<Vec<_>>(),
        vec![
            DashboardItemId::Row(row),
            DashboardItemId::Tabs(tabs),
            DashboardItemId::panel(0),
            DashboardItemId::panel(1),
        ]
    );
    assert_eq!(visible[2].rect.y, visible[1].rect.y + 1);
    app.layout.set_row_collapsed(row, true);
    assert_eq!(visible_dashboard_rects(viewport, &app.view()).len(), 1);
    app.layout.set_row_collapsed(row, false);
    app.layout.set_active_tab(tabs, 1);
    assert_eq!(
        visible_panel_rects(viewport, &app.view())
            .iter()
            .map(|(_, i)| *i)
            .collect::<Vec<_>>(),
        vec![2]
    );
    app.layout.set_active_tab(tabs, 0);
    assert_eq!(
        visible_panel_rects(viewport, &app.view())
            .iter()
            .map(|(_, i)| *i)
            .collect::<Vec<_>>(),
        vec![0, 1]
    );
}

#[test]
fn auto_grid_empty_group_does_not_move_following_sibling() {
    use crate::dashboard::{AutoGridOptions, DashboardAutoGrid};
    let app = app_with(
        vec![panel("A", None)],
        DashboardLayout::new(vec![
            DashboardLayoutItem::AutoGrid(DashboardAutoGrid {
                options: AutoGridOptions::default(),
                items: crate::dashboard::test_items(vec![]),
            }),
            DashboardLayoutItem::panel(0),
        ]),
    );
    let viewport = Rect::new(0, 0, 40, 24);
    let rects = visible_dashboard_rects(viewport, &app.view());
    assert_eq!(rects.len(), 1);
    assert_eq!(rects[0].rect.y, dashboard_inner_area(viewport).y);
}
