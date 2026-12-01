//! navigation behavior tests for `AppState`.

use super::*;

#[tokio::test]
async fn navigation_uses_visible_items_and_preserves_nested_state() {
    let mut app = row_test_app();
    assert_eq!(
        app.navigation.selected_item(),
        Some(DashboardItemId::Row(RowId(0)))
    );

    app.select_next_item();
    assert_eq!(app.selected_panel_index(), Some(0));
    app.select_previous_item();
    app.toggle_selected_row().await.unwrap();

    assert!(app.visible_panel_indices().is_empty());
    assert_eq!(
        app.navigation.selected_item(),
        Some(DashboardItemId::Row(RowId(0)))
    );

    app.toggle_selected_row().await.unwrap();
    assert!(app.layout.row(RowId(1)).unwrap().collapsed);
    assert_eq!(app.visible_panel_indices(), vec![0]);
}

#[test]
fn fullscreen_navigation_skips_visible_row_items() {
    let mut app = create_test_app();
    app.panels = vec![
        test_panel("First", PanelType::Graph),
        test_panel("Second", PanelType::Graph),
    ];
    app.reindex_panels_for_test();
    app.apply_layout(DashboardLayout::new(vec![DashboardLayoutItem::Row(
        DashboardRow::new(
            RowId(0),
            "Parent",
            false,
            false,
            vec![
                DashboardLayoutItem::panel(0),
                DashboardLayoutItem::Row(DashboardRow::new(
                    RowId(1),
                    "Nested",
                    false,
                    false,
                    vec![DashboardLayoutItem::panel(1)],
                )),
            ],
        ),
    )]));
    app.navigation
        .set_selected_item(Some(DashboardItemId::panel(0)));

    app.select_next_panel();

    assert_eq!(
        app.navigation.selected_item(),
        Some(DashboardItemId::panel(1))
    );
    app.select_previous_panel();
    assert_eq!(
        app.navigation.selected_item(),
        Some(DashboardItemId::panel(0))
    );
}

#[test]
fn empty_dashboard_has_no_selection_and_navigation_is_safe() {
    let mut app = create_test_app();

    assert_eq!(app.navigation.selected_item(), None);
    assert_eq!(app.selected_panel_index(), None);
    app.select_previous_item();
    app.select_next_item();

    assert_eq!(app.navigation.selected_item(), None);
}

#[test]
fn test_select_panel_navigation_is_bounded() {
    let prom = prom::PromClient::new("http://localhost:9090".to_string());
    let mut app = AppState::new_test(
        prom,
        Duration::from_secs(3600),
        Duration::from_secs(60),
        Duration::from_millis(1000),
        "Test".to_string(),
        crate::app::default_queries(vec![
            "up".to_string(),
            "process_cpu_seconds_total".to_string(),
        ]),
        0,
        Theme::default(),
        "dashed".to_string(),
    );

    app.select_previous_panel();
    assert_eq!(app.selected_panel_index(), Some(0));

    app.select_next_panel();
    assert_eq!(app.selected_panel_index(), Some(1));

    app.select_next_panel();
    assert_eq!(app.selected_panel_index(), Some(1));

    app.select_previous_panel();
    assert_eq!(app.selected_panel_index(), Some(0));
}
