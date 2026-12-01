use super::*;

#[test]
fn duplicate_panel_identity_follows_same_value_instances_through_reorder() {
    use crate::app::panel_scroll::{PanelBodyIdentity, PanelBodyScroll};
    let mut app = repeated_app(&["a", "a", "b"]);
    assert_eq!(
        app.panels
            .iter()
            .map(|p| p.spec.title.as_str())
            .collect::<Vec<_>>(),
        vec!["Load A", "Load A", "Load B", "Summary"]
    );
    let first_a = app.panels[0].id.clone();
    let second_a = app.panels[1].id.clone();
    assert_ne!(first_a, second_a);
    for (panel, value) in app.panels.iter_mut().take(2).zip([1.0, 2.0]) {
        panel.data.series = vec![SeriesView {
            query_index: 0,
            name: "same".into(),
            display_name: None,
            value: Some(value),
            points: vec![(1000., value)],
        }];
    }
    app.panels[0].view.set_series_visible(0, "same", false);
    app.panel_scroll.insert_body(
        first_a.clone(),
        PanelBodyScroll {
            identity: PanelBodyIdentity::Table,
            offset: 3,
        },
    );
    app.panel_scroll.insert_body(
        second_a.clone(),
        PanelBodyScroll {
            identity: PanelBodyIdentity::Table,
            offset: 7,
        },
    );
    app.navigation
        .set_selected_item(Some(DashboardItemId::Panel(second_a.clone())));

    app.variables.select(
        0,
        "node",
        vec!["b".into(), "a".into(), "a".into()],
        vec!["B".into(), "A".into(), "A".into()],
    );
    app.reconcile_dynamic();

    assert_eq!(
        app.panels
            .iter()
            .map(|p| p.spec.title.as_str())
            .collect::<Vec<_>>(),
        vec!["Load B", "Load A", "Load A", "Summary"]
    );
    assert_eq!(app.panels[1].id, first_a);
    assert_eq!(app.panels[2].id, second_a);
    assert_eq!(app.selected_panel_id(), Some(second_a.clone()));
    assert_eq!(app.selected_panel_index(), Some(2));
    assert_eq!(app.panels[1].data.series[0].value, Some(1.0));
    assert_eq!(app.panels[2].data.series[0].value, Some(2.0));
    assert!(!app.panels[1].series_visible(&app.panels[1].data.series[0]));
    assert!(app.panels[2].series_visible(&app.panels[2].data.series[0]));
    assert_eq!(app.panel_scroll.offset(&first_a), 3);
    assert_eq!(app.panel_scroll.offset(&second_a), 7);
}

#[test]
fn repeat_reorder_preserves_duplicate_identity_focus_data_and_body_offset() {
    use crate::app::panel_scroll::{PanelBodyIdentity, PanelBodyScroll};
    let mut app = repeated_app(&["a", "b"]);
    assert_eq!(
        app.panels
            .iter()
            .map(|p| p.spec.title.as_str())
            .collect::<Vec<_>>(),
        vec!["Load A", "Load B", "Summary"]
    );
    let selected = app.panels[1].id.clone();
    app.navigation
        .set_selected_item(Some(DashboardItemId::Panel(selected.clone())));
    app.panels[1].data.series = vec![SeriesView {
        query_index: 0,
        name: "kept".into(),
        display_name: None,
        value: Some(9.0),
        points: vec![(1000., 9.)],
    }];
    let data = app.data_mut();
    data.panel_scroll.insert_body(
        data.panels[1].id.clone(),
        PanelBodyScroll {
            identity: PanelBodyIdentity::Table,
            offset: 7,
        },
    );
    app.variables.select(
        0,
        "node",
        vec!["b".into(), "a".into(), "b".into()],
        vec!["B".into(), "A".into(), "B".into()],
    );
    app.reconcile_dynamic();
    assert_eq!(
        app.panels
            .iter()
            .map(|p| p.spec.title.as_str())
            .collect::<Vec<_>>(),
        vec!["Load B", "Load A", "Load B", "Summary"]
    );
    assert_eq!(
        app.navigation.selected_item(),
        Some(DashboardItemId::Panel(selected.clone()))
    );
    assert_eq!(app.panels[0].data.series[0].value, Some(9.));
    assert!(app.panels[2].data.series.is_empty());
    assert_eq!(app.panel_scroll.offset(&selected), 7);
    assert!(!app.panel_scroll.contains(&app.panels[2].id));
    app.variables
        .select(0, "node", vec!["b".into()], vec!["B".into()]);
    app.reconcile_dynamic();
    assert_eq!(app.panels.len(), 2);
    assert_eq!(
        app.navigation.selected_item(),
        Some(DashboardItemId::Panel(selected))
    );
    assert_eq!(app.panel_scroll.len(), 1);
}
#[test]
fn repeat_all_and_empty_options_use_concrete_values_and_placeholder() {
    let mut app = repeated_app_with(node_declarations(
        &["$__all"],
        &[("a", "A"), ("b", "B")],
        true,
        None,
    ));
    app.reconcile_dynamic();
    assert_eq!(
        app.panels
            .iter()
            .map(|p| p.spec.title.as_str())
            .collect::<Vec<_>>(),
        vec!["Load A", "Load B", "Summary"]
    );
    app.variables.clear_options(0, "node");
    app.reconcile_dynamic();
    assert_eq!(app.panels[0].spec.title, "Load All");
    assert_eq!(app.panels.len(), 2);
    app.variables.clear_scope_variables(0);
    app.reconcile_dynamic();
    assert_eq!(app.panels[0].spec.title, "Load ");
}
#[tokio::test]
async fn repeat_queries_use_instance_values_without_leaking_to_dashboard() {
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpListener,
    };
    let mut app = repeated_app(&["a", "b"]);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    app.prometheus =
        crate::prom::PromClient::new(format!("http://{}", listener.local_addr().unwrap()));
    let server = tokio::spawn(async move {
        let mut queries = Vec::new();
        for _ in 0..3 {
            let (mut s, _) = listener.accept().await.unwrap();
            let mut buf = [0; 4096];
            let n = s.read(&mut buf).await.unwrap();
            let req = String::from_utf8_lossy(&buf[..n]);
            let url = reqwest::Url::parse(&format!(
                "http://localhost{}",
                req.split_whitespace().nth(1).unwrap()
            ))
            .unwrap();
            queries.push(
                url.query_pairs()
                    .find(|(k, _)| k == "query")
                    .unwrap()
                    .1
                    .to_string(),
            );
            let body = r#"{"status":"success","data":{"resultType":"matrix","result":[]}}"#;
            s.write_all(format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nContent-Type: application/json\r\nConnection: close\r\n\r\n{}",body.len(),body).as_bytes()).await.unwrap();
        }
        queries
    });
    tokio::time::timeout(Duration::from_secs(3), app.refresh())
        .await
        .unwrap()
        .unwrap();
    let mut queries = tokio::time::timeout(Duration::from_secs(3), server)
        .await
        .unwrap()
        .unwrap();
    queries.sort();
    assert_eq!(
        queries,
        vec![
            "up",
            "up{node=\"a\",region=\"west\"}[15s]",
            "up{node=\"b\",region=\"west\"}[15s]"
        ]
    );
    assert_eq!(app.variables.lookup(0, "node").unwrap().values, ["a", "b"]);
}
