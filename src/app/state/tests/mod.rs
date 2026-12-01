//! Behavioral test suites for `AppState`.
//!
//! Shared fixtures live here; each submodule owns one concern so the
//! aggregate source stays focused on production behavior.

use super::*;
use crate::annotations::{
    AnnotationProvider, AnnotationRefreshContext, AnnotationSnapshot, ProviderFuture, ProviderPoll,
};
use crate::dashboard::panel::{
    GraphAxisPlacement, GraphDrawStyle, GraphOptions, GraphPointMode, GraphStackingMode,
    PanelOptions, QueryMode, QueryResolution, SummaryCalc,
};
use crate::dashboard::{
    DashboardItemId, DashboardLayout, DashboardLayoutItem, DashboardRow, RowId,
};
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::Notify;

mod annotation;
mod navigation;
mod panel;
mod refresh;

fn temp_annotation_path(name: &str) -> std::path::PathBuf {
    let suffix = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    std::env::temp_dir().join(format!(
        "grafatui-app-{name}-{}-{suffix}.jsonl",
        std::process::id()
    ))
}

fn create_test_app() -> AppState {
    AppState::new_test(
        prom::PromClient::new("http://localhost:9090".to_string()),
        Duration::from_secs(3600),
        Duration::from_secs(60),
        Duration::from_millis(1000),
        "Test".to_string(),
        vec![],
        0,
        Theme::default(),
        "dashed".to_string(),
    )
}

/// Builds an explicit completion whose data would be visible if applied.
fn explicit_refresh_data(app: &AppState) -> super::super::refresh::RefreshCompletion {
    use super::super::refresh::{RefreshCompletion, RefreshPanelData};
    use crate::app::panel::{DataNotices, SeriesView};
    let panels = app
        .panels
        .iter()
        .enumerate()
        .map(|(index, panel)| RefreshPanelData {
            id: panel.id.clone(),
            spec: panel.spec.clone(),
            data: if index == 0 {
                crate::app::panel::PanelData {
                    series: vec![SeriesView {
                        query_index: 0,
                        name: "injected".into(),
                        display_name: None,
                        value: Some(42.0),
                        points: vec![(1.0, 2.0)],
                    }],
                    last_error: Some("injected error".into()),
                    notices: DataNotices::default(),
                    last_url: Some("http://injected".into()),
                    last_samples: 1,
                }
            } else {
                panel.data.clone()
            },
        })
        .collect();
    RefreshCompletion {
        panels,
        variables: app.variables.clone(),
        variable_report: Default::default(),
        dynamic: app.dynamic.clone(),
        layout: app.layout.clone(),
        annotation: None,
        view_end_ts: 1,
        completed_at: Instant::now(),
        error: None,
    }
}

/// Installs variable declarations and the runtime constructed from them.
fn install_variables(
    app: &mut AppState,
    declarations: crate::dashboard::VariableDeclarations,
    initial_values: HashMap<String, String>,
) {
    app.install_variables(declarations, initial_values, HashMap::new());
}

/// Installs classic (flat) query variables with no startup values.
fn install_classic_variables(app: &mut AppState, classic: Vec<crate::dashboard::QueryVariable>) {
    install_variables(
        app,
        crate::dashboard::VariableDeclarations {
            classic,
            ..Default::default()
        },
        HashMap::new(),
    );
}

fn test_panel(title: &str, panel_type: PanelType) -> PanelRuntime {
    let mut panel = crate::app::test_runtime(title);
    panel.spec_mut().panel_type = panel_type;
    panel
}

fn row_test_layout(parent_collapsed: bool) -> DashboardLayout {
    DashboardLayout::new(vec![DashboardLayoutItem::Row(DashboardRow::new(
        RowId(0),
        "Parent",
        parent_collapsed,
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
    ))])
}

fn row_test_app() -> AppState {
    let mut app = create_test_app();
    app.panels = vec![
        test_panel("Visible", PanelType::Graph),
        test_panel("Nested hidden", PanelType::Graph),
    ];
    app.reindex_panels_for_test();
    app.apply_layout(row_test_layout(false));
    app
}

/// Serves Prometheus API requests from `respond` until the test ends,
/// recording each request target.
async fn mock_prometheus(
    respond: fn(&str) -> &'static str,
) -> (String, Arc<std::sync::Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let requests = Arc::new(std::sync::Mutex::new(Vec::new()));
    let recorded = Arc::clone(&requests);
    tokio::spawn(async move {
        loop {
            let (mut socket, _) = listener.accept().await.unwrap();
            let recorded = Arc::clone(&recorded);
            tokio::spawn(async move {
                let mut request = Vec::new();
                let mut chunk = [0_u8; 1024];
                while !request.windows(4).any(|window| window == b"\r\n\r\n") {
                    let read = socket.read(&mut chunk).await.unwrap();
                    if read == 0 {
                        return;
                    }
                    request.extend_from_slice(&chunk[..read]);
                }
                let request = String::from_utf8_lossy(&request);
                let target = request.split_whitespace().nth(1).unwrap_or("").to_string();
                let body = respond(&target);
                recorded.lock().unwrap().push(target);
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body,
                );
                socket.write_all(response.as_bytes()).await.unwrap();
            });
        }
    });
    (format!("http://{address}"), requests)
}

fn successful_matrix(_: &str) -> &'static str {
    r#"{"status":"success","data":{"resultType":"matrix","result":[{"metric":{"job":"api"},"values":[[1700000000,"1"],[1700000060,"2"]]}]}}"#
}

fn reduction_matrix(_: &str) -> &'static str {
    r#"{"status":"success","data":{"resultType":"matrix","result":[{"metric":{},"values":[[1700000000,"2"],[1700000060,"4"],[1700000120,"NaN"]]}]}}"#
}

fn variable_values(target: &str) -> &'static str {
    if target.starts_with("/api/v1/label/") {
        r#"{"status":"success","data":["api"]}"#
    } else {
        r#"{"status":"success","data":{"resultType":"matrix","result":[]}}"#
    }
}

fn rejected_query(_: &str) -> &'static str {
    r#"{"status":"error","errorType":"bad_data","error":"bad expression"}"#
}

fn initial_two_query_results(target: &str) -> &'static str {
    if target.contains("query=first") {
        r#"{"status":"success","data":{"resultType":"matrix","result":[{"metric":{},"values":[[1700000000,"1"]]}]}}"#
    } else {
        r#"{"status":"success","data":{"resultType":"matrix","result":[{"metric":{},"values":[[1700000000,"2"]]}]}}"#
    }
}

fn partial_two_query_results(target: &str) -> &'static str {
    if target.contains("query=first") {
        r#"{"status":"success","data":{"resultType":"matrix","result":[{"metric":{},"values":[[1700000060,"10"]]}]}}"#
    } else {
        rejected_query(target)
    }
}

fn warning_matrix(_: &str) -> &'static str {
    r#"{"status":"success","data":{"resultType":"matrix","result":[{"metric":{},"values":[[1700000000,"1"]]}]},"warnings":["partial response"]}"#
}

fn clean_matrix(_: &str) -> &'static str {
    r#"{"status":"success","data":{"resultType":"matrix","result":[{"metric":{},"values":[[1700000060,"2"]]}]}}"#
}

fn two_display_series(_: &str) -> &'static str {
    r#"{"status":"success","data":{"resultType":"matrix","result":[{"metric":{"instance":"a"},"values":[[1700000000,"1"]]},{"metric":{"instance":"b"},"values":[[1700000000,"2"]]}]}}"#
}

fn range_panel(title: &str, exprs: &[&str]) -> PanelRuntime {
    let mut panel = test_panel(title, PanelType::Graph);
    panel.spec_mut().exprs = exprs.iter().map(|expr| expr.to_string()).collect();
    panel.spec_mut().legends = vec![None; exprs.len()];
    panel.spec_mut().query_modes = vec![QueryMode::Range; exprs.len()];
    panel
}
