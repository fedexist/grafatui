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

//! Dynamic-dashboard tests that render, capture SVG or translate input. Those
//! responsibilities live above `app`, so this coverage belongs to the runtime
//! layer; the pure reconciliation tests stay with `app::dynamic`.

use crate::app::Theme;
use crate::app::{AppMode, AppState, SeriesView, default_queries};
use crate::dashboard::panel::{PanelOptions, PanelType};
use crate::dashboard::{
    AutoGridBehavior, AutoGridOptions, DashboardAutoGrid, DashboardItemId, DashboardLayout,
    DashboardLayoutItem, DashboardModel, DashboardSpec, SavedSelection, VariableDeclaration,
    VariableDeclarations, VariableOption, VariableScope, test_items,
};
use std::collections::HashMap;
use std::time::Duration;

fn node_declarations(
    values: &[&str],
    options: &[(&str, &str)],
    all: bool,
    query: Option<crate::dashboard::QueryVariable>,
) -> VariableDeclarations {
    let node = VariableDeclaration {
        picker: None,
        name: "node".into(),
        all,
        all_value: Some(".*".into()),
        repeatable: true,
        query,
        saved: SavedSelection {
            values: values.iter().map(|v| v.to_string()).collect(),
            texts: values.iter().map(|v| v.to_uppercase()).collect(),
            options: options
                .iter()
                .map(|(value, text)| VariableOption {
                    value: value.to_string(),
                    text: text.to_string(),
                })
                .collect(),
        },
    };
    VariableDeclarations {
        scopes: vec![VariableScope {
            parent: None,
            variables: vec![node],
        }],
        panel_scopes: vec![0, 0],
        classic: vec![],
    }
}

fn repeated_app(values: &[&str]) -> AppState {
    repeated_app_with(node_declarations(
        values,
        &[("a", "A"), ("b", "B")],
        false,
        None,
    ))
}

fn repeated_app_with(declarations: VariableDeclarations) -> AppState {
    let mut panels = default_queries(vec![
        "up{node=\"$node\",region=\"$region\"}[$__interval]".into(),
        "up".into(),
    ]);
    panels[0].spec_mut().title = "Load $node".into();
    panels[0].spec_mut().legends = vec![Some("{{instance}}".into())];
    panels[0].spec_mut().panel_type = PanelType::Table;
    panels[0].spec_mut().options = PanelOptions::None;
    panels[1].spec_mut().title = "Summary".into();
    let mut app = AppState::new_test(
        crate::prom::PromClient::new("http://127.0.0.1:1".into()),
        Duration::from_secs(300),
        Duration::from_secs(15),
        Duration::from_secs(30),
        "Dynamic".into(),
        panels,
        0,
        Theme::from_str("default"),
        "dashed-line".into(),
    );
    app.theme.border_selected = ratatui::style::Color::Cyan;
    let runtime = crate::app::variables::VariableRuntime::from_declarations(
        &declarations,
        HashMap::from([("region".to_string(), "west".to_string())]),
        HashMap::new(),
    );
    app.layout.set_variable_declarations(declarations);
    app.variables = runtime;
    let mut grid = DashboardAutoGrid {
        options: AutoGridOptions {
            fit_content: true,
            min_height: Some(0),
            max_height: Some(10),
            min_column_width: 20,
            ..Default::default()
        },
        items: test_items(vec![0, 1]),
    };
    grid.items[0].behavior = AutoGridBehavior {
        repeat: Some("node".into()),
        ..Default::default()
    };
    app.apply_layout(DashboardLayout::new(vec![DashboardLayoutItem::AutoGrid(
        grid,
    )]));
    app.configure_dynamic();
    app.time.set_view_end_ts(1_783_080_000);
    app
}

fn buffer_text(buffer: &ratatui::buffer::Buffer) -> String {
    (0..buffer.area.height)
        .map(|y| {
            (0..buffer.area.width)
                .map(|x| buffer[(x, y)].symbol())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn draw(app: &mut AppState, w: u16, h: u16) -> ratatui::buffer::Buffer {
    let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(w, h)).unwrap();
    terminal
        .draw(|f| {
            crate::ui::draw_ui(f, &app.view());
        })
        .unwrap();
    terminal.backend().buffer().clone()
}

#[tokio::test]
async fn conditions_hidden_data_instances_refresh_and_return() {
    use crate::dashboard::{Condition, Conditions, Operator};
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpListener,
    };
    let mut app = repeated_app(&["a", "b"]);
    app.dynamic
        .as_mut()
        .unwrap()
        .test_behaviors_mut()
        .get_mut(&0)
        .unwrap()
        .conditions = Some(Conditions {
        show: true,
        all: false,
        items: vec![
            Condition::Variable {
                name: "node".into(),
                operator: Operator::Equals,
                value: "a".into(),
            },
            Condition::Data(true),
        ],
    });
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    app.prometheus =
        crate::prom::PromClient::new(format!("http://{}", listener.local_addr().unwrap()));
    let server = tokio::spawn(async move {
        let mut queries = Vec::new();
        for n in 0..6 {
            let (mut s, _) = listener.accept().await.unwrap();
            let mut buf = [0; 4096];
            let count = s.read(&mut buf).await.unwrap();
            let req = String::from_utf8_lossy(&buf[..count]);
            let url = reqwest::Url::parse(&format!(
                "http://localhost{}",
                req.split_whitespace().nth(1).unwrap()
            ))
            .unwrap();
            let query = url
                .query_pairs()
                .find(|(k, _)| k == "query")
                .unwrap()
                .1
                .to_string();
            let data = if query.contains("node=\"a\"") || (n >= 3 && query.contains("node=\"b\"")) {
                serde_json::json!([{"metric":{"instance":if query.contains("node=\"a\""){"a-data"}else{"b-data"}},"values":[[1000,"9"]]}])
            } else {
                serde_json::json!([])
            };
            let body=serde_json::json!({"status":"success","data":{"resultType":"matrix","result":data}}).to_string();
            s.write_all(format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nContent-Type: application/json\r\nConnection: close\r\n\r\n{}",body.len(),body).as_bytes()).await.unwrap();
            queries.push(query);
        }
        queries
    });
    let data = app.data_mut();
    data.navigation
        .set_selected_item(Some(DashboardItemId::Panel(data.panels[1].id.clone())));
    tokio::time::timeout(Duration::from_secs(3), app.refresh())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(app.visible_panel_indices(), vec![0, 2]);
    assert_eq!(app.selected_panel_index(), Some(0));
    app.time.set_view_end_ts(1_783_080_000);
    let hidden = draw(&mut app, 120, 32);
    assert!(buffer_text(&hidden).contains("Load A"));
    assert!(!buffer_text(&hidden).contains("Load B"));
    assert!(
        !crate::export::render_svg(&app.view(), ratatui::layout::Rect::new(0, 0, 120, 32))
            .contains("Load B")
    );
    app.time.set_time_offset(Duration::from_secs(60)); // Use a distinct query window even while capture exports take time.
    tokio::time::timeout(Duration::from_secs(3), app.refresh())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        app.visible_panel_indices(),
        vec![0, 1, 2],
        "instances: {:?}; queries: {:?}",
        app.dynamic.as_ref().unwrap().test_instances_debug(),
        app.panels
            .iter()
            .map(|p| (&p.data.last_url, &p.data.last_error))
            .collect::<Vec<_>>()
    );
    assert_eq!(app.selected_panel_index(), Some(0));
    app.time.set_view_end_ts(1_783_080_000);
    let restored = draw(&mut app, 120, 32);
    assert!(buffer_text(&restored).contains("Load B"));
    assert!(buffer_text(&restored).contains("b-data"));
    let queries = tokio::time::timeout(Duration::from_secs(3), server)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        queries.iter().filter(|q| q.contains("node=\"b\"")).count(),
        2
    );
}

#[test]
fn conditions_parent_activation_and_hidden_only_tab_preserve_query_policy() {
    use crate::dashboard::{
        Condition, Conditions, DashboardRow, DashboardTab, DashboardTabs, RowId, TabGroupId,
    };
    let mut app = repeated_app(&["a", "b"]);
    let mut dynamic = app.dynamic.take().unwrap();
    dynamic.test_behaviors_mut().get_mut(&0).unwrap().conditions = Some(Conditions {
        show: true,
        all: true,
        items: vec![Condition::Data(true)],
    });
    let mut grid = dynamic.test_layout_mut().test_layout_mut().items.remove(0);
    if let DashboardLayoutItem::AutoGrid(g) = &mut grid {
        g.items.pop();
    }
    app.panels = dynamic.test_reinstall_layout(DashboardModel::from_spec(DashboardSpec {
        layout: DashboardLayout::new(vec![DashboardLayoutItem::Row(DashboardRow::new(
            RowId(0),
            "Outer",
            false,
            false,
            vec![DashboardLayoutItem::Tabs(DashboardTabs::new(
                TabGroupId(0),
                vec![
                    DashboardTab {
                        title: "Repeats".into(),
                        children: vec![grid],
                    },
                    DashboardTab {
                        title: "Summary".into(),
                        children: vec![DashboardLayoutItem::panel(1)],
                    },
                ],
            ))],
        ))]),
        ..Default::default()
    }));
    app.reindex_panels_for_test();
    *app.layout.test_layout_mut() = dynamic.test_layout_mut().layout().clone();
    app.dynamic = Some(dynamic);
    app.reconcile_dynamic();
    assert_eq!(app.query_eligible_indices(), vec![0, 1]);
    app.dynamic.as_mut().unwrap().mark_query_result(0, false);
    app.dynamic.as_mut().unwrap().mark_query_result(1, false);
    app.evaluate_dynamic_visibility();
    assert!(app.visible_panel_indices().is_empty());
    assert_eq!(app.query_eligible_indices(), vec![0, 1]);
    let inactive_data = draw(&mut app, 120, 32);
    assert!(!buffer_text(&inactive_data).contains("Load"));
    app.layout.set_active_tab(TabGroupId(0), 1);
    let active = app.reconcile_dynamic();
    assert_eq!(active, vec![2]);
    assert_eq!(app.query_eligible_indices(), vec![2]);
    assert_eq!(app.visible_panel_indices(), vec![2]);
    let summary_tab = draw(&mut app, 120, 32);
    assert!(buffer_text(&summary_tab).contains("Summary"));
    assert!(!buffer_text(&summary_tab).contains("Load"));
    app.layout.set_row_collapsed(RowId(0), true);
    app.reconcile_dynamic();
    assert!(app.query_eligible_indices().is_empty());
    assert_eq!(app.panels.len(), 3);
    let collapsed = draw(&mut app, 120, 32);
    assert!(buffer_text(&collapsed).contains("Outer"));
    assert!(!buffer_text(&collapsed).contains("Repeats"));
    app.layout.set_row_collapsed(RowId(0), false);
    app.layout.set_active_tab(TabGroupId(0), 0);
    let active = app.reconcile_dynamic();
    assert_eq!(active, vec![0, 1]);
    assert_eq!(app.query_eligible_indices(), vec![0, 1]);
    assert!(app.visible_panel_indices().is_empty());
}

#[test]
fn conditions_range_reconciles_empty_grid_fullscreen_and_search() {
    use crate::dashboard::{Condition, Conditions};
    let mut app = repeated_app(&["a", "b"]);
    let condition = Conditions {
        show: true,
        all: true,
        items: vec![Condition::TimeRange("5m".into())],
    };
    let dynamic = app.dynamic.as_mut().unwrap();
    dynamic.test_behaviors_mut().get_mut(&0).unwrap().conditions = Some(condition.clone());
    dynamic.test_behaviors_insert(
        1,
        AutoGridBehavior {
            conditions: Some(condition),
            ..Default::default()
        },
    );
    app.reconcile_dynamic();
    assert_eq!(app.visible_panel_indices(), vec![0, 1, 2]);
    let equality = draw(&mut app, 120, 32);
    assert!(buffer_text(&equality).contains("Load A"));
    assert!(buffer_text(&equality).contains("Load B"));
    app.mode = AppMode::FullscreenInspect;
    app.time.set_range(Duration::from_secs(301));
    app.evaluate_dynamic_visibility();
    assert!(app.visible_panel_indices().is_empty());
    assert_eq!(app.navigation.selected_item(), None);
    assert_eq!(app.mode, AppMode::Inspect);
    let empty = draw(&mut app, 120, 32);
    assert!(!buffer_text(&empty).contains("Load A"));
    assert!(!buffer_text(&empty).contains("Load B"));
    assert!(!buffer_text(&empty).contains("Summary"));
    app.mode = AppMode::Search;
    app.search.open();
    for character in "Load".chars() {
        app.search.edit(character);
    }
    app.time.set_range(Duration::from_secs(300));
    app.evaluate_dynamic_visibility();
    let expected = app
        .panels
        .iter()
        .take(2)
        .map(|panel| DashboardItemId::Panel(panel.id.clone()))
        .collect::<Vec<_>>();
    assert_eq!(app.search_results(), expected);
    app.time.set_range(Duration::from_secs(301));
    app.evaluate_dynamic_visibility();
    assert!(app.search_results().is_empty());
    assert_eq!(app.mode, AppMode::Search);
}

#[test]
fn search_projection_rebuilds_after_dynamic_visibility_change() {
    use crate::dashboard::{Condition, Conditions};
    let mut app = repeated_app(&["a", "b"]);
    let condition = Conditions {
        show: true,
        all: true,
        items: vec![Condition::TimeRange("5m".into())],
    };
    let dynamic = app.dynamic.as_mut().unwrap();
    dynamic.test_behaviors_mut().get_mut(&0).unwrap().conditions = Some(condition.clone());
    dynamic.test_behaviors_insert(
        1,
        AutoGridBehavior {
            conditions: Some(condition),
            ..Default::default()
        },
    );
    app.reconcile_dynamic();
    app.search.open();
    for character in "Load".chars() {
        app.search.edit(character);
    }
    assert_eq!(app.search_results().len(), 2);
    let _ = app.take_document_change();

    app.time.set_range(Duration::from_secs(301));
    app.evaluate_dynamic_visibility();

    assert!(app.search_results().is_empty());
    assert!(app.take_document_change().is_some());
    assert_eq!(app.search.query(), "Load");
}

#[tokio::test]
async fn repeat_buffers_follow_reconciliation_and_resize() {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    use ratatui::layout::{Rect, Size};
    let mut app = repeated_app(&["a", "b"]);
    app.time.set_view_end_ts(1_783_080_000);
    for (index, panel) in app.panels.iter_mut().take(2).enumerate() {
        panel.data.series = (1..=20)
            .map(|n| SeriesView {
                query_index: 0,
                name: format!("{}-row{n:02}", if index == 0 { "a" } else { "b" }),
                display_name: None,
                value: Some(n as f64),
                points: vec![],
            })
            .collect();
    }
    let initial = draw(&mut app, 120, 32);
    assert!(buffer_text(&initial).contains("Load A"));
    assert!(buffer_text(&initial).contains("Load B"));
    crate::runtime::input::handle_key(
        KeyEvent::new(KeyCode::Down, KeyModifiers::NONE),
        Size::new(120, 32),
        &mut app,
    )
    .await
    .unwrap();
    let selected_id = app.panels[1].id.clone();
    assert_eq!(
        app.navigation.selected_item(),
        Some(DashboardItemId::Panel(selected_id.clone()))
    );
    let focused = draw(&mut app, 120, 32);
    let selected = crate::ui::visible_dashboard_rects(Rect::new(0, 0, 120, 32), &app.view())
        .into_iter()
        .find(|r| r.id == DashboardItemId::Panel(selected_id.clone()))
        .unwrap();
    assert_eq!(
        focused[(selected.rect.x, selected.rect.y)].fg,
        ratatui::style::Color::Cyan
    );
    crate::runtime::input::handle_key(
        KeyEvent::new(KeyCode::Down, KeyModifiers::CONTROL),
        Size::new(120, 32),
        &mut app,
    )
    .await
    .unwrap();
    assert_eq!(app.panel_scroll.offset(&app.panels[1].id), 1);
    let scrolled = draw(&mut app, 120, 32);
    assert!(!buffer_text(&scrolled).contains("b-row01"));
    assert!(buffer_text(&scrolled).contains("b-row02"));
    app.variables.select(
        0,
        "node",
        vec!["b".into(), "a".into()],
        vec!["B".into(), "A".into()],
    );
    app.reconcile_dynamic();
    assert_eq!(app.selected_panel_index(), Some(0));
    assert_eq!(app.panel_scroll.offset(&app.panels[0].id), 1);
    let reordered = draw(&mut app, 120, 32);
    assert!(buffer_text(&reordered).contains("b-row02"));
    app.variables
        .select(0, "node", vec!["b".into()], vec!["B".into()]);
    app.reconcile_dynamic();
    let removed = draw(&mut app, 120, 32);
    assert!(!buffer_text(&removed).contains("Load A"));
    let narrow = draw(&mut app, 40, 20);
    assert!(buffer_text(&narrow).contains("Load B"));
    assert!(!buffer_text(&narrow).contains("Load A"));
    let svg = crate::export::render_svg(&app.view(), Rect::new(0, 0, 40, 20));
    assert!(svg.contains("Load B"));
    assert!(!svg.contains("Load A"));
}

#[test]
fn repeat_recording_tracks_instance_changes_and_noops() {
    let mut app = repeated_app(&["a", "b"]);
    let dir =
        std::env::temp_dir().join(format!("grafatui-dynamic-recording-{}", std::process::id()));
    let mut session = crate::export::ExportSession::new(crate::export::ExportOptions {
        dir: dir.clone(),
        ..Default::default()
    });
    let area = ratatui::layout::Rect::new(0, 0, 120, 32);
    crate::export::toggle_recording(&app.view(), &mut session, area).unwrap();
    assert_eq!(session.recording_frames().len(), 1);
    app.reconcile_dynamic();
    crate::export::capture_recording_frame(&app.view(), &mut session, area).unwrap();
    assert_eq!(session.recording_frames().len(), 1);
    app.variables
        .select(0, "node", vec!["b".into()], vec!["B".into()]);
    app.reconcile_dynamic();
    crate::export::capture_recording_frame(&app.view(), &mut session, area).unwrap();
    assert_eq!(session.recording_frames().len(), 2);
    crate::export::stop_recording(
        &mut session,
        crate::export::RecordingCompletionReason::Stopped,
    )
    .unwrap();
    std::fs::remove_dir_all(dir).unwrap();
}
