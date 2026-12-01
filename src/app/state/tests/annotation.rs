//! annotation behavior tests for `AppState`.

use super::*;

#[tokio::test]
async fn refresh_reconciles_annotations_against_visible_graph_panels_only() {
    let path = temp_annotation_path("visible-target-reconciliation");
    let time = chrono::Utc::now().to_rfc3339();
    std::fs::write(
        &path,
        format!("{{\"time\":\"{time}\",\"text\":\"cpu\",\"panel_titles\":[\"CPU\"]}}\n"),
    )
    .unwrap();
    let mut app = create_test_app();
    app.panels = vec![
        test_panel("CPU", PanelType::Graph),
        test_panel("CPU", PanelType::Graph),
    ];
    app.reindex_panels_for_test();
    app.apply_layout(DashboardLayout::new(vec![
        DashboardLayoutItem::panel(0),
        DashboardLayoutItem::Row(DashboardRow::new(
            RowId(0),
            "Hidden duplicate",
            true,
            false,
            vec![DashboardLayoutItem::panel(1)],
        )),
    ]));
    app.annotations = crate::annotations::AnnotationState::from_path(Some(path.clone()));

    app.refresh().await.unwrap();

    assert_eq!(app.annotations.footer_status(), None);
    std::fs::remove_file(path).unwrap();
}

#[tokio::test]
async fn collapsing_a_row_reconciles_unchanged_annotation_targets() {
    let mut event = crate::annotations::test_event_at(50.0, "cpu");
    event.target = crate::annotations::AnnotationTarget::PanelTitles(
        ["CPU".to_string()].into_iter().collect(),
    );
    let mut app = create_test_app();
    app.panels = vec![
        test_panel("CPU", PanelType::Graph),
        test_panel("CPU", PanelType::Graph),
    ];
    app.reindex_panels_for_test();
    app.apply_layout(DashboardLayout::new(vec![
        DashboardLayoutItem::panel(0),
        DashboardLayoutItem::Row(DashboardRow::new(
            RowId(0),
            "Collapsible",
            false,
            false,
            vec![DashboardLayoutItem::panel(1)],
        )),
    ]));
    app.annotations = crate::annotations::AnnotationState::from_events_for_test(vec![event]);
    app.annotations
        .reconcile_targets(&["CPU".to_string(), "CPU".to_string()]);
    assert!(app.annotations.footer_status().is_some());
    app.navigation
        .set_selected_item(Some(DashboardItemId::Row(RowId(0))));

    app.set_selected_row_collapsed(true).await.unwrap();

    assert_eq!(app.annotations.footer_status(), None);
}

#[tokio::test]
async fn reload_preserves_open_cluster_modal() {
    let path = temp_annotation_path("open-cluster-reload");
    std::fs::write(
        &path,
        "{\"time\":\"2026-07-23T14:30:00Z\",\"text\":\"initial\"}\n",
    )
    .unwrap();
    let mut app = create_test_app();
    app.annotations = crate::annotations::AnnotationState::from_path(Some(path.clone()));
    app.refresh().await.unwrap();
    app.open_annotation_cluster(app.annotations.snapshot().unwrap().events().to_vec());

    std::fs::write(
        &path,
        "{\"time\":\"2026-07-23T14:31:00Z\",\"text\":\"replacement event\"}\n",
    )
    .unwrap();
    app.refresh().await.unwrap();

    assert_eq!(
        app.annotations.snapshot().unwrap().events()[0].text,
        "replacement event"
    );
    let Some(crate::annotations::AnnotationModal::Cluster(modal)) = app.annotation_modal.as_ref()
    else {
        panic!("cluster modal should remain open");
    };
    assert_eq!(modal.events()[0].text, "initial");
    std::fs::remove_file(path).unwrap();
}

#[tokio::test]
async fn refresh_reconciles_annotation_targets() {
    let path = temp_annotation_path("target-reconciliation");
    std::fs::write(
        &path,
        concat!(
            r#"{"time":"2026-08-11T14:30:00Z","text":"cpu","panel_titles":["CPU"]}"#,
            "\n",
            r#"{"time":"2026-08-11T14:31:00Z","text":"stat","panel_titles":["OnlyStat"]}"#,
            "\n",
            r#"{"time":"2026-08-11T14:32:00Z","text":"missing","panel_titles":["Missing"]}"#,
            "\n",
        ),
    )
    .unwrap();
    let mut app = create_test_app();
    app.panels = vec![
        test_panel("CPU", PanelType::Graph),
        test_panel("CPU", PanelType::Graph),
        test_panel("OnlyStat", PanelType::Stat),
    ];
    app.reindex_panels_for_test();
    app.apply_layout(DashboardLayout::flat(app.panels.len()));
    app.annotations = crate::annotations::AnnotationState::from_path(Some(path.clone()));

    app.refresh().await.unwrap();

    assert_eq!(
        app.annotations.footer_status(),
        Some(
            "target \"CPU\" matches 2 graph/timeseries panels; applied to all (+2 more)"
                .to_string()
        )
    );
    std::fs::remove_file(path).unwrap();
}
