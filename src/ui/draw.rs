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

use super::RenderResult;
use super::layout::{DashboardRectKind, centered_rect, visible_dashboard_rects};
use super::panels::render_panel;
mod picker;
use crate::app::{AppMode, DashboardView, PanelRuntime};
use crate::{app::Theme, dashboard::DashboardRow};
use humantime::format_duration;
use ratatui::{
    prelude::*,
    widgets::{Block, Borders, Clear, List, ListItem, Paragraph, Wrap},
};

#[cfg(test)]
pub(crate) fn draw_ui(frame: &mut Frame, view: &DashboardView<'_>) -> RenderResult {
    draw_ui_with_tabs(frame, view, None, None, false)
}

pub(super) fn draw_ui_with_tabs(
    frame: &mut Frame,
    view: &DashboardView<'_>,
    tabs: Option<(&[String], usize)>,
    status: Option<&str>,
    recording: bool,
) -> RenderResult {
    let frame_area = frame.area();
    if let Some((titles, active)) = tabs {
        let tab_area = Rect::new(frame_area.x, frame_area.y, frame_area.width, 1);
        let geometry = super::tab_bar_geometry(tab_area, titles, Some(active), 0);
        super::render_tab_bar(frame, &geometry, view.theme, true);
    }
    let size = super::dashboard_viewport(frame_area, tabs.is_some());

    // Layout: title bar, charts area, footer
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Min(5),
            Constraint::Length(2),
        ])
        .split(size);

    // Title
    let title_text = if tabs.is_some() {
        format!("{} — {}", view.title, format_duration(view.time.range()))
    } else {
        format!(
            "{} — range={} step={}  panels={}  {}(r refresh, +/- range, [] pan, 0 live, q quit)",
            view.title,
            format_duration(view.time.range()),
            format_duration(crate::app::view_default_intervals(view).step),
            normal_panel_count(view),
            if crate::app::view_is_live(view) {
                ""
            } else {
                "⏸ PAUSED "
            }
        )
    };
    let title_block = Block::default()
        .borders(Borders::ALL)
        .title(Line::from(title_text).alignment(Alignment::Center));
    frame.render_widget(title_block, chunks[0]);

    // Charts area: use Grafana grid if any panel has it, else fallback to 2-column flow
    let area = chunks[1];
    let charts_block = Block::default().borders(Borders::ALL);
    frame.render_widget(charts_block, area);
    let mut selected_rendered_cluster = None;
    for item in visible_dashboard_rects(size, view.view()) {
        let render_context = super::panel_render_context(view, &item);
        match item.kind {
            DashboardRectKind::Panel { id, .. } => {
                if let Some(panel) = crate::app::view_panel(view, &id) {
                    let is_selected = crate::app::view_is_selected(view, &item.id);
                    let rendered_cluster = render_panel(
                        frame,
                        item.rect,
                        render_context.unwrap(),
                        panel,
                        view,
                        is_selected,
                        view.time.cursor_x(),
                    );
                    if is_selected {
                        selected_rendered_cluster = rendered_cluster;
                    }
                }
            }
            DashboardRectKind::Row { row_id, depth, .. } => {
                if let Some(row) = view.layout.row(row_id) {
                    render_row_header(
                        frame,
                        item.rect,
                        row,
                        depth,
                        crate::app::view_is_selected(view, &item.id),
                        view.theme,
                    );
                }
            }
            DashboardRectKind::Tabs { group_id, depth } => {
                if let Some(group) = view.layout.tabs(group_id) {
                    let titles = group
                        .tabs
                        .iter()
                        .map(|tab| tab.title.clone())
                        .collect::<Vec<_>>();
                    let geometry = super::tab_bar_geometry(item.rect, &titles, group.active, depth);
                    super::render_tab_bar(
                        frame,
                        &geometry,
                        view.theme,
                        crate::app::view_is_selected(view, &item.id),
                    );
                }
            }
            DashboardRectKind::TabEmpty { .. } => frame.render_widget(
                Line::styled(
                    "  No supported panels in this tab",
                    Style::default().fg(view.theme.text),
                ),
                item.rect,
            ),
        }
    }
    // Footer / Status bar
    let errors = view
        .panels
        .iter()
        .filter(|p| p.data.last_error.is_some())
        .count();
    let panel_count_display =
        if view.mode == AppMode::Fullscreen || view.mode == AppMode::FullscreenInspect {
            "1 (Fullscreen)".to_string()
        } else {
            normal_panel_count(view)
        };

    let mode_display = match view.mode {
        AppMode::Normal => "NORMAL",
        AppMode::Search => "SEARCH",
        AppMode::Variables => "VARIABLES",
        AppMode::Fullscreen => "FULLSCREEN",
        AppMode::Inspect => "INSPECT",
        AppMode::FullscreenInspect => "FULLSCREEN INSPECT",
    };

    let navigation_hint = if tabs.is_some() {
        "Tab/Shift+Tab dashboards, ↑/↓ navigate"
    } else if view.navigation.selected_tab_group_id().is_some() {
        "←/→ switch tab, Enter enter, ↑/↓ navigate"
    } else {
        "↑/↓ navigate"
    };
    let body_hint = if view.mode != AppMode::Search
        && view.annotation_modal.is_none()
        && super::panel_body_viewports(size, view).iter().any(|b| {
            crate::app::view_selected_panel_id(view).as_ref() == Some(&b.id)
                && b.metrics.capacity > 0
                && b.metrics.max_local_offset() > 0
        }) {
        "Ctrl+↑/↓ PgUp/PgDn Home/End body | "
    } else {
        ""
    };
    let summary = if tabs.is_some() {
        format!(
            "Mode: {}{} | range={} step={} | panels={} | keys: V variables, Tab/Shift+Tab, ↑/↓, r, +/-, q",
            mode_display,
            if recording { " REC" } else { "" },
            format_duration(view.time.range()),
            format_duration(crate::app::view_default_intervals(view).step),
            panel_count_display,
        )
    } else {
        format!(
            "{body_hint}Mode: {}{} | Prom: {} | range={} step={:?} refresh={} | grid={} | panels={} (skipped {}) errors={} | keys: V variables, {navigation_hint}, r refresh, e export, Ctrl+E record, +/- range, q quit, ? debug:{}",
            mode_display,
            if recording { " REC" } else { "" },
            view.prometheus.base,
            format_duration(view.time.range()),
            crate::app::view_default_intervals(view).step,
            format_duration(view.refresh_every),
            if view.view_options.autogrid_enabled() {
                "on"
            } else {
                "off"
            },
            panel_count_display,
            view.skipped_panels,
            errors,
            if view.view_options.debug_bar() {
                "on"
            } else {
                "off"
            }
        )
    };

    let detail = build_footer_detail(view, status);

    // Statuses such as export results come first: the summary alone usually
    // fills the two footer lines, which would hide them.
    let text = if detail.is_empty() {
        Text::from(summary)
    } else {
        let detail = if let Some(warning) = crate::app::view_variable_warning(view)
            && let Some(rest) = detail.strip_prefix(&warning)
        {
            Line::from(vec![
                Span::styled(
                    warning,
                    Style::default()
                        .fg(Color::Yellow)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::raw(rest.to_string()),
            ])
        } else {
            Line::raw(detail)
        };
        Text::from(vec![detail, Line::raw(summary)])
    };
    let footer = Paragraph::new(text).wrap(Wrap { trim: true });
    frame.render_widget(footer, chunks[2]);

    if view.mode == AppMode::Variables {
        picker::draw(frame, view, size);
    }

    // Search Popup
    if view.mode == AppMode::Search {
        let area = centered_rect(60, 20, size);
        let block = Block::default()
            .title(" Search Dashboard ")
            .borders(Borders::ALL)
            .border_style(Style::default().fg(view.theme.border_selected));
        frame.render_widget(Clear, area); // Clear background
        frame.render_widget(block, area);

        let inner_area = area.inner(Margin {
            vertical: 1,
            horizontal: 1,
        });
        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Length(1), Constraint::Min(1)])
            .split(inner_area);

        // Input
        let document = crate::app::view_search_document(view);
        let input = Paragraph::new(format!("> {}", view.search.query()))
            .style(Style::default().fg(view.theme.text));
        frame.render_widget(input, chunks[0]);

        // Results
        let results: Vec<ListItem> = view
            .search
            .results(&document)
            .into_iter()
            .filter_map(|id| {
                let item = document.item(&id)?;
                let text = match id {
                    crate::dashboard::DashboardItemId::Row(row_id) => {
                        let row = view.layout.row(row_id)?;
                        let marker = if row.collapsed { '▶' } else { '▼' };
                        format!("{marker} {}", item.label)
                    }
                    crate::dashboard::DashboardItemId::Panel(_) => {
                        format!("• {}", item.label)
                    }
                    crate::dashboard::DashboardItemId::Tabs(_) => {
                        format!("▰ {}", item.label)
                    }
                };
                Some(ListItem::new(text))
            })
            .collect();
        let list = List::new(results)
            .highlight_style(
                Style::default()
                    .fg(view.theme.title)
                    .add_modifier(Modifier::BOLD)
                    .bg(view.theme.background), // Optional: add background to make it pop more?
            )
            .highlight_symbol(">> ");

        let mut list_state = ratatui::widgets::ListState::default();
        list_state.select(view.search.selected_position(&document));
        frame.render_stateful_widget(list, chunks[1], &mut list_state);
    }

    super::render_annotation_modal(frame, view);

    RenderResult {
        selected_annotation_cluster: selected_rendered_cluster,
    }
}

fn normal_panel_count(app: &DashboardView<'_>) -> String {
    let total = app.panels.len();
    let visible = if app
        .layout
        .layout()
        .items
        .iter()
        .all(|item| matches!(item, crate::dashboard::DashboardLayoutItem::Panel(_)))
    {
        total
    } else {
        app.layout.visible_panel_ids().len()
    };
    if visible == total {
        total.to_string()
    } else {
        format!("{visible}/{total}")
    }
}

pub(crate) fn render_row_header(
    frame: &mut Frame,
    rect: Rect,
    row: &DashboardRow,
    depth: usize,
    selected: bool,
    theme: &Theme,
) {
    let marker = if row.collapsed { '▶' } else { '▼' };
    let text = format!("{marker} {}{}", "  ".repeat(depth), row.title);
    let style = Style::default()
        .fg(if selected {
            theme.border_selected
        } else {
            theme.border
        })
        .add_modifier(if selected {
            Modifier::BOLD
        } else {
            Modifier::empty()
        });
    frame.render_widget(Paragraph::new(text).style(style), rect);
}

fn build_footer_detail(app: &DashboardView<'_>, status: Option<&str>) -> String {
    let mut parts = Vec::new();

    if let Some(warning) = crate::app::view_variable_warning(app) {
        parts.push(warning);
    }

    if let Some(notice) = selected_panel_notice(app) {
        parts.push(notice);
    }

    if matches!(app.mode, AppMode::Inspect | AppMode::FullscreenInspect)
        && let Some(cx) = app.time.cursor_x()
    {
        let cursor_time = chrono::DateTime::from_timestamp(cx as i64, 0)
            .map(|dt| dt.format("%H:%M:%S").to_string())
            .unwrap_or_default();
        parts.push(format!("Cursor: {cursor_time}"));
    }

    if let Some(status) = app.annotations.footer_status() {
        parts.push(format!("Annotations: {status}"));
    }

    if let Some(status) = status {
        parts.push(status.to_owned());
    }

    if app.view_options.debug_bar() {
        // Choose a debug panel: if we have grid, pick the top-left grid panel; otherwise pick the first panel
        let debug_panel: Option<&PanelRuntime> = if app.panels.iter().any(|p| p.spec.grid.is_some())
        {
            app.panels
                .iter()
                .filter(|p| p.spec.grid.is_some())
                .min_by_key(|p| {
                    let g = p.spec.grid.unwrap();
                    (g.y, g.x)
                })
        } else {
            app.panels.first()
        };

        if let Some(p) = debug_panel {
            let url = p.data.last_url.as_deref().unwrap_or("-");
            parts.push(format!(
                "last panel: {} | samples={} | url={}",
                p.spec.title, p.data.last_samples, url
            ));
        }
    }

    parts.join(" | ")
}

fn selected_panel_notice(app: &DashboardView<'_>) -> Option<String> {
    let panel =
        crate::app::view_panel(app.view(), &crate::app::view_selected_panel_id(app.view())?)?;
    let mut messages = Vec::new();
    if !panel.data.series.is_empty()
        && let Some(error) = &panel.data.last_error
    {
        messages.extend(error.lines().map(ToString::to_string));
    }
    messages.extend(
        panel
            .data
            .notices
            .warnings
            .iter()
            .map(|warning| format!("warning: {warning}")),
    );
    let first = messages.first()?;
    let more = match messages.len() {
        0 | 1 => String::new(),
        count => format!(" (+{} more)", count - 1),
    };
    Some(format!("{}: {first}{more}", panel.spec.title))
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::{
        app::Theme,
        app::{AppState, SeriesView},
        dashboard::panel::PanelType,
        prom::PromClient,
    };
    use ratatui::{Terminal, backend::TestBackend};
    fn test_app() -> AppState {
        AppState::new_test(
            PromClient::new("http://localhost:9090".to_string()),
            std::time::Duration::from_secs(300),
            std::time::Duration::from_secs(5),
            std::time::Duration::from_secs(1),
            "Test".to_string(),
            vec![],
            0,
            Theme::default(),
            "dashed-line".to_string(),
        )
    }

    fn graph_panel(title: &str) -> PanelRuntime {
        crate::app::test_runtime(title)
    }

    fn graph_panel_with_data(title: &str) -> PanelRuntime {
        let mut panel = graph_panel(title);
        panel.spec_mut().exprs = vec!["up".to_string()];
        panel.data.series = vec![SeriesView {
            query_index: 0,
            name: "api".to_string(),
            display_name: None,
            value: Some(2.0),
            points: vec![(1_700_000_000.0, 1.0), (1_700_000_060.0, 2.0)],
        }];
        panel.data.last_samples = 2;
        panel
    }

    #[test]
    fn imported_table_uses_display_label_in_buffer() {
        use crate::dashboard::DashboardLayout;

        let mut app = test_app();
        let mut panel = graph_panel("Table");
        panel.spec_mut().panel_type = PanelType::Table;
        panel.data.series = vec![SeriesView {
            query_index: 0,
            name: "old-series-title".into(),
            display_name: Some("Display label".into()),
            value: Some(42.0),
            points: vec![],
        }];
        assert_eq!(panel.data.series[0].name, "old-series-title");
        assert_eq!(panel.data.series[0].label(), "Display label");
        app.panels = vec![panel];
        app.reindex_panels_for_test();
        app.apply_layout(DashboardLayout::flat(1));
        let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();

        terminal
            .draw(|frame| {
                let _ = draw_ui(frame, &app.view());
            })
            .unwrap();

        let text = terminal_text(&terminal);
        assert!(text.contains("Display label"), "{text}");
        assert!(!text.contains("old-series-title"), "{text}");
        if let Ok(directory) = std::env::var("GRAFATUI_DISPLAY_NAME_CAPTURE_DIR") {
            let path = std::path::PathBuf::from(directory).join("table-80x24");
            std::fs::create_dir_all(&path).unwrap();
            capture_buffer(&terminal, &path.join("table-80x24.json"));
        }
    }

    #[test]
    fn imported_stat_shows_label_without_changing_unconfigured_stat() {
        let mut app = test_app();
        let mut panel = graph_panel("Stat");
        panel.spec_mut().panel_type = PanelType::Stat;
        panel.data.series = vec![SeriesView {
            query_index: 0,
            name: "old-series-title".into(),
            display_name: Some("CPU usage".into()),
            value: Some(42.0),
            points: vec![],
        }];
        assert_eq!(panel.data.series[0].name, "old-series-title");
        assert_eq!(panel.data.series[0].label(), "CPU usage");
        assert!(panel.series_visible_at(0));
        app.panels = vec![panel];
        app.reindex_panels_for_test();
        let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
        let render = |terminal: &mut Terminal<TestBackend>, app: &DashboardView<'_>| {
            terminal
                .draw(|frame| {
                    super::super::panels::render_panel(
                        frame,
                        Rect::new(0, 0, 80, 24),
                        super::super::panels::PanelRenderContext::default(),
                        &app.panels[0],
                        app,
                        false,
                        None,
                    );
                })
                .unwrap();
        };

        render(&mut terminal, &app.view());
        let text = terminal_text(&terminal);
        assert!(text.contains("42.00"), "{text}");
        assert!(text.contains("CPU usage"), "{text}");
        assert!(!text.contains("old-series-title"), "{text}");
        if let Ok(directory) = std::env::var("GRAFATUI_DISPLAY_NAME_CAPTURE_DIR") {
            let path = std::path::PathBuf::from(directory).join("stat-80x24");
            std::fs::create_dir_all(&path).unwrap();
            capture_buffer(&terminal, &path.join("stat-80x24.json"));
        }

        app.panels[0].data.series[0].display_name = None;
        render(&mut terminal, &app.view());
        let baseline = terminal_text(&terminal);
        assert!(baseline.contains("42.00"), "{baseline}");
        assert!(!baseline.contains("old-series-title"), "{baseline}");
        assert!(!baseline.contains("CPU usage"), "{baseline}");
    }

    #[test]
    fn duplicate_graph_display_labels_stay_in_narrow_buffer() {
        use crate::dashboard::DashboardLayout;

        let mut app = test_app();
        let mut panel = graph_panel("Graph");
        panel.data.series = ["first-internal", "second-internal"]
            .into_iter()
            .enumerate()
            .map(|(index, name)| SeriesView {
                query_index: index,
                name: name.into(),
                display_name: Some("Display label".into()),
                value: Some(index as f64 + 1.0),
                points: vec![(1_700_000_000.0, index as f64 + 1.0)],
            })
            .collect();
        assert_ne!(panel.data.series[0].name, panel.data.series[1].name);
        assert!(panel.series_visibility().iter().all(|visible| *visible));
        app.panels = vec![panel];
        app.reindex_panels_for_test();
        app.apply_layout(DashboardLayout::flat(1));
        app.time.set_view_end_ts(1_700_000_060);
        let mut terminal = Terminal::new(TestBackend::new(40, 16)).unwrap();

        terminal
            .draw(|frame| {
                super::super::panels::render_panel(
                    frame,
                    Rect::new(0, 0, 40, 16),
                    super::super::panels::PanelRenderContext::default(),
                    &app.panels[0],
                    &app.view(),
                    false,
                    None,
                );
            })
            .unwrap();

        let text = terminal_text(&terminal);
        assert_eq!(text.matches("Display").count(), 2, "{text}");
        assert_eq!(text.matches("label").count(), 2, "{text}");
        assert!(!text.contains("first-internal"), "{text}");
        assert!(!text.contains("second-internal"), "{text}");
        assert_eq!(terminal.backend().buffer().area, Rect::new(0, 0, 40, 16));
        let legend_colors = terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .filter(|cell| cell.symbol() == "■")
            .map(|cell| cell.fg)
            .collect::<Vec<_>>();
        assert_eq!(legend_colors.len(), 2);
        assert_ne!(legend_colors[0], legend_colors[1]);
        if let Ok(directory) = std::env::var("GRAFATUI_DISPLAY_NAME_CAPTURE_DIR") {
            let path = std::path::PathBuf::from(directory).join("graph-40x16");
            std::fs::create_dir_all(&path).unwrap();
            capture_buffer(&terminal, &path.join("graph-40x16.json"));
        }
    }

    #[test]
    fn stale_panel_keeps_chart_and_explains_failure() {
        let mut app = test_app();
        let mut panel = graph_panel_with_data("Requests");
        panel.data.last_error = Some("query_range failed for `up`: bad expression".to_string());
        panel.data.notices.stale_queries = 1;
        app.panels = vec![panel];
        app.reindex_panels_for_test();
        app.apply_layout(crate::dashboard::DashboardLayout::flat(1));
        app.time.set_view_end_ts(1_700_000_060);
        assert_eq!(app.panels[0].data.notices.stale_queries, 1);
        assert!(app.panels[0].data.last_error.is_some());
        assert_eq!(app.panels[0].data.series.len(), 1);

        let text = last_good_contract_capture(&app, 120, 40, "stale-total");

        assert!(text.contains("Requests ⚠ stale: queries failed"), "{text}");
        assert!(text.contains("api"), "{text}");
        assert!(!text.contains("ERROR"), "{text}");
        assert!(
            text.contains("Requests: query_range failed for `up`: bad expression"),
            "{text}"
        );
    }

    #[test]
    fn warning_panel_keeps_chart_and_explains_warning() {
        let mut app = test_app();
        let mut panel = graph_panel_with_data("Requests");
        panel.data.notices.warnings = vec![
            "partial response".to_string(),
            "metric might not be a counter".to_string(),
        ];
        app.panels = vec![panel];
        app.reindex_panels_for_test();
        app.apply_layout(crate::dashboard::DashboardLayout::flat(1));
        app.time.set_view_end_ts(1_700_000_060);
        assert_eq!(app.panels[0].data.notices.warnings.len(), 2);
        assert!(app.panels[0].data.last_error.is_none());

        let text = last_good_contract_capture(&app, 100, 30, "warning");

        assert!(text.contains("Requests ⚠ warning"), "{text}");
        assert!(text.contains("api"), "{text}");
        assert!(
            text.contains("Requests: warning: partial response (+1 more)"),
            "{text}"
        );

        app.panels[0].data.notices = Default::default();
        let recovered = last_good_contract_capture(&app, 100, 30, "warning-cleared");
        assert!(!recovered.contains("⚠ warning"), "{recovered}");
        assert!(!recovered.contains("partial response"), "{recovered}");
    }

    #[test]
    fn variable_failure_keeps_dashboard_data_and_warns_in_footer() {
        let mut app = test_app();
        let mut runtime = crate::app::variables::VariableRuntime::from_declarations(
            app.layout.variable_declarations(),
            std::collections::HashMap::from([("instance".to_string(), "node-a".to_string())]),
            std::collections::HashMap::new(),
        );
        runtime.apply_report(crate::app::variables::VariableReport {
            queried: vec![],
            errors: vec![("instance".to_string(), "request timed out".to_string())],
        });
        app.variables = runtime;
        app.panels = vec![graph_panel_with_data("Requests")];
        app.reindex_panels_for_test();
        app.apply_layout(crate::dashboard::DashboardLayout::flat(1));
        app.time.set_view_end_ts(1_700_000_060);
        let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();

        terminal
            .draw(|frame| {
                let _ = draw_ui(frame, &app.view());
            })
            .unwrap();

        let text = terminal_text(&terminal);
        assert_eq!(app.variables.classic_value("instance"), Some("node-a"));
        assert_eq!(app.panels[0].data.series.len(), 1);
        assert!(text.contains("api"), "{text}");
        assert!(
            text.contains("Variable instance failed: request timed out"),
            "{text}"
        );
        assert!(!text.contains("old cluster failure"), "{text}");
        let warning_cell = terminal.backend().buffer().cell((0, 22)).unwrap();
        assert_eq!(warning_cell.symbol(), "V");
        assert_eq!(warning_cell.fg, Color::Yellow);
        assert!(warning_cell.modifier.contains(Modifier::BOLD));

        if let Ok(root) = std::env::var("GRAFATUI_VARIABLE_WARNING_CAPTURE_DIR") {
            let directory = std::path::PathBuf::from(root);
            std::fs::create_dir_all(&directory).unwrap();
            capture_buffer(&terminal, &directory.join("footer-warning-80x24.json"));
        }
    }

    #[test]
    fn partial_panel_marks_only_the_failed_query_as_stale() {
        let mut app = test_app();
        let mut panel = graph_panel_with_data("Requests");
        panel.spec_mut().exprs.push("errors".to_string());
        panel.data.series.push(SeriesView {
            query_index: 1,
            name: "errors".to_string(),
            display_name: None,
            value: Some(1.0),
            points: vec![(1_700_000_000.0, 1.0), (1_700_000_060.0, 1.0)],
        });
        panel.data.last_error = Some("query_range failed for `errors`: bad expression".to_string());
        panel.data.notices.stale_queries = 1;
        app.panels = vec![panel];
        app.reindex_panels_for_test();
        app.apply_layout(crate::dashboard::DashboardLayout::flat(1));
        app.time.set_view_end_ts(1_700_000_060);
        assert_eq!(app.panels[0].data.notices.stale_queries, 1);
        assert_eq!(app.panels[0].data.series.len(), 2);

        let text = last_good_contract_capture(&app, 120, 40, "stale-partial");

        assert!(text.contains("Requests ⚠ partial: stale query"), "{text}");
        assert!(text.contains("api"), "{text}");
        assert!(text.contains("errors"), "{text}");
        assert!(!text.contains("ERROR"), "{text}");
    }

    fn nested_row_app() -> AppState {
        use crate::dashboard::{
            DashboardItemId, DashboardLayout, DashboardLayoutItem, DashboardRow, RowId,
        };

        let mut app = test_app();
        app.panels = vec![graph_panel("Visible child"), graph_panel("Collapsed child")];
        app.reindex_panels_for_test();
        app.apply_layout(DashboardLayout::new(vec![DashboardLayoutItem::Row(
            DashboardRow::new(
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
            ),
        )]));
        app.navigation
            .set_selected_item(Some(DashboardItemId::Row(RowId(0))));
        app
    }

    #[test]
    fn tabs_render_active_marker_focus_and_only_active_panel() {
        use crate::dashboard::{
            DashboardItemId, DashboardLayout, DashboardLayoutItem, DashboardTab, DashboardTabs,
            TabGroupId,
        };

        let id = TabGroupId(0);
        let mut app = test_app();
        app.time.set_view_end_ts(1_783_080_000);
        app.panels = vec![graph_panel("CPU panel"), graph_panel("Memory panel")];
        app.reindex_panels_for_test();
        app.apply_layout(DashboardLayout::new(vec![DashboardLayoutItem::Tabs(
            DashboardTabs::new(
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
            ),
        )]));
        app.navigation
            .set_selected_item(Some(DashboardItemId::Tabs(id)));
        let mut terminal = Terminal::new(TestBackend::new(100, 40)).unwrap();

        terminal
            .draw(|frame| {
                let _ = draw_ui(frame, &app.view());
            })
            .unwrap();
        let text = terminal_text(&terminal);

        assert!(text.contains("* CPU Memory"));
        assert!(text.contains("CPU panel"));
        assert!(!text.contains("Memory panel"));
        let bar = visible_dashboard_rects(Rect::new(0, 0, 100, 40), &app.view())
            .into_iter()
            .find(|item| item.id == DashboardItemId::Tabs(id))
            .unwrap();
        let active_cell = terminal
            .backend()
            .buffer()
            .cell((bar.rect.x, bar.rect.y))
            .unwrap();
        assert!(active_cell.modifier.contains(Modifier::BOLD));
        assert!(active_cell.modifier.contains(Modifier::UNDERLINED));

        if let Ok(directory) = std::env::var("GRAFATUI_TABS_CAPTURE_DIR") {
            let directory = std::path::PathBuf::from(directory).join("tabs-switch");
            std::fs::create_dir_all(&directory).unwrap();
            capture_buffer(&terminal, &directory.join("initial-100x40.json"));

            app.layout.set_active_tab(id, 1);
            app.navigation
                .set_selected_item(Some(DashboardItemId::Tabs(id)));
            terminal
                .draw(|frame| {
                    let _ = draw_ui(frame, &app.view());
                })
                .unwrap();
            let switched = terminal_text(&terminal);
            assert!(switched.contains("CPU * Memory"));
            assert!(switched.contains("Memory panel"));
            assert!(!switched.contains("CPU panel"));
            capture_buffer(&terminal, &directory.join("switched-100x40.json"));

            app.enter_selected_tab();
            terminal
                .draw(|frame| {
                    let _ = draw_ui(frame, &app.view());
                })
                .unwrap();
            assert_eq!(
                app.navigation.selected_item(),
                Some(DashboardItemId::panel(1))
            );
            capture_buffer(&terminal, &directory.join("entered-100x40.json"));
        }
    }

    fn last_good_contract_capture(app: &AppState, width: u16, height: u16, name: &str) -> String {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal
            .draw(|frame| {
                let _ = draw_ui(frame, &app.view());
            })
            .unwrap();
        if let Ok(root) = std::env::var("GRAFATUI_LAST_GOOD_CAPTURE_DIR") {
            let directory = std::path::PathBuf::from(root).join(name);
            std::fs::create_dir_all(&directory).unwrap();
            capture_buffer(
                &terminal,
                &directory.join(format!("{name}-{width}x{height}.json")),
            );
        }
        terminal_text(&terminal)
    }

    pub(crate) fn capture_buffer(terminal: &Terminal<TestBackend>, path: &std::path::Path) {
        let buffer = terminal.backend().buffer();
        let cells = (0..buffer.area.height)
            .flat_map(|y| {
                (0..buffer.area.width).map(move |x| {
                    let cell = buffer.cell((x, y)).unwrap();
                    let modifiers = [
                        (Modifier::BOLD, "bold"),
                        (Modifier::DIM, "dim"),
                        (Modifier::ITALIC, "italic"),
                        (Modifier::UNDERLINED, "underlined"),
                        (Modifier::REVERSED, "reversed"),
                        (Modifier::CROSSED_OUT, "crossed_out"),
                    ]
                    .into_iter()
                    .filter_map(|(flag, name)| cell.modifier.contains(flag).then_some(name))
                    .collect::<Vec<_>>();
                    serde_json::json!({
                        "x": x,
                        "y": y,
                        "symbol": cell.symbol(),
                        "fg": test_color_hex(cell.fg, "#d0d0d0"),
                        "bg": test_color_hex(cell.bg, "#101010"),
                        "modifiers": modifiers,
                    })
                })
            })
            .collect::<Vec<_>>();
        let capture = serde_json::json!({
            "version": 1,
            "width": buffer.area.width,
            "height": buffer.area.height,
            "cell_width": 8,
            "cell_height": 16,
            "default_fg": "#d0d0d0",
            "default_bg": "#101010",
            "cells": cells,
            "cursor": serde_json::Value::Null,
        });
        std::fs::write(path, serde_json::to_vec_pretty(&capture).unwrap()).unwrap();
    }

    fn test_color_hex(color: Color, reset: &str) -> String {
        let (red, green, blue) = match color {
            Color::Reset => return reset.to_owned(),
            Color::Black => (0, 0, 0),
            Color::Red => (128, 0, 0),
            Color::Green => (0, 128, 0),
            Color::Yellow => (128, 128, 0),
            Color::Blue => (0, 0, 128),
            Color::Magenta => (128, 0, 128),
            Color::Cyan => (0, 128, 128),
            Color::Gray => (192, 192, 192),
            Color::DarkGray => (128, 128, 128),
            Color::LightRed => (255, 0, 0),
            Color::LightGreen => (0, 255, 0),
            Color::LightYellow => (255, 255, 0),
            Color::LightBlue => (0, 0, 255),
            Color::LightMagenta => (255, 0, 255),
            Color::LightCyan => (0, 255, 255),
            Color::White => (255, 255, 255),
            Color::Rgb(red, green, blue) => (red, green, blue),
            Color::Indexed(index) if index < 16 => {
                const ANSI: [(u8, u8, u8); 16] = [
                    (0, 0, 0),
                    (128, 0, 0),
                    (0, 128, 0),
                    (128, 128, 0),
                    (0, 0, 128),
                    (128, 0, 128),
                    (0, 128, 128),
                    (192, 192, 192),
                    (128, 128, 128),
                    (255, 0, 0),
                    (0, 255, 0),
                    (255, 255, 0),
                    (0, 0, 255),
                    (255, 0, 255),
                    (0, 255, 255),
                    (255, 255, 255),
                ];
                ANSI[usize::from(index)]
            }
            Color::Indexed(index @ 16..=231) => {
                const LEVELS: [u8; 6] = [0, 95, 135, 175, 215, 255];
                let cube = index - 16;
                (
                    LEVELS[usize::from(cube / 36)],
                    LEVELS[usize::from((cube / 6) % 6)],
                    LEVELS[usize::from(cube % 6)],
                )
            }
            Color::Indexed(index) => {
                let gray = 8 + (index - 232) * 10;
                (gray, gray, gray)
            }
        };
        format!("#{red:02x}{green:02x}{blue:02x}")
    }

    fn terminal_text(terminal: &Terminal<TestBackend>) -> String {
        let buffer = terminal.backend().buffer();
        let area = buffer.area;
        (area.y..area.bottom())
            .map(|y| {
                (area.x..area.right())
                    .map(|x| buffer.cell((x, y)).unwrap().symbol())
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn rect_text(terminal: &Terminal<TestBackend>, rect: Rect) -> String {
        let buffer = terminal.backend().buffer();
        (rect.y..rect.bottom())
            .map(|y| {
                (rect.x..rect.right())
                    .map(|x| buffer.cell((x, y)).unwrap().symbol())
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn rows_render_disclosures_indentation_selection_and_visible_count() {
        let app = nested_row_app();
        let row_rects =
            super::super::layout::visible_dashboard_rects(Rect::new(0, 0, 100, 40), &app.view());
        let expanded = row_rects[0].rect;
        let nested = row_rects[2].rect;
        let mut terminal = Terminal::new(TestBackend::new(100, 40)).unwrap();

        terminal
            .draw(|frame| {
                let _ = draw_ui(frame, &app.view());
            })
            .unwrap();

        let text = terminal_text(&terminal);
        assert!(text.contains("▼ Expanded"));
        assert!(text.contains("▶   Nested"));
        assert!(text.contains("Visible child"));
        assert!(!text.contains("Collapsed child"));
        assert!(text.contains("panels=1/2"));
        assert_eq!(
            terminal
                .backend()
                .buffer()
                .cell((expanded.x, expanded.y))
                .unwrap()
                .fg,
            app.theme.border_selected
        );
        assert_eq!(
            terminal
                .backend()
                .buffer()
                .cell((nested.x, nested.y))
                .unwrap()
                .fg,
            app.theme.border
        );
    }

    #[test]
    fn row_free_dashboard_uses_legacy_count_without_fraction() {
        let mut app = test_app();
        app.panels = vec![graph_panel("CPU"), graph_panel("Memory")];
        app.reindex_panels_for_test();
        app.apply_layout(crate::dashboard::DashboardLayout::flat(2));
        let mut terminal = Terminal::new(TestBackend::new(100, 40)).unwrap();

        terminal
            .draw(|frame| {
                let _ = draw_ui(frame, &app.view());
            })
            .unwrap();

        let text = terminal_text(&terminal);
        assert!(text.contains("panels=2"));
        assert!(!text.contains("panels=2/2"));
        assert!(!text.contains('▼'));
        assert!(!text.contains('▶'));
    }

    #[test]
    fn exact_value_mapping_formats_value_panels_and_graph_legend() {
        for panel_type in [
            PanelType::Gauge,
            PanelType::BarGauge,
            PanelType::Table,
            PanelType::Graph,
        ] {
            let mut app = test_app();
            let mut panel = graph_panel("Service health");
            panel.spec_mut().panel_type = panel_type;
            panel.spec_mut().display.value_mappings = vec![crate::dashboard::panel::ValueMapping {
                matcher: crate::dashboard::panel::MappingMatch::Range(1.0..=1.0),
                text: "Healthy".to_string(),
            }];
            panel.data.series = vec![SeriesView {
                query_index: 0,
                name: "up".to_string(),
                display_name: None,
                value: Some(1.0),
                points: vec![(1_700_000_000.0, 1.0)],
            }];
            app.panels = vec![panel];
            app.reindex_panels_for_test();
            app.apply_layout(crate::dashboard::DashboardLayout::flat(1));

            let mut terminal = Terminal::new(TestBackend::new(100, 30)).unwrap();
            terminal
                .draw(|frame| {
                    let _ = draw_ui(frame, &app.view());
                })
                .unwrap();

            let text = terminal_text(&terminal);
            assert!(text.contains("Healthy"), "{panel_type:?}: {text}");
            assert_eq!(app.panels[0].data.series[0].value, Some(1.0));
        }
    }

    #[test]
    fn special_values_distinguish_null_nan_and_empty_panels() {
        let dashboard = crate::grafana::load_grafana_dashboard(std::path::Path::new(
            "tests/fixtures/grafana/special_values.json",
        ))
        .unwrap();
        let display = &dashboard.spec.panels[0].display;
        for kind in [
            PanelType::Stat,
            PanelType::Gauge,
            PanelType::BarGauge,
            PanelType::Table,
            PanelType::Graph,
        ] {
            for (value, expected) in [
                (None, "Offline"),
                (Some(f64::NAN), "Invalid"),
                (None, "No data"),
            ] {
                if expected == "No data" && !matches!(kind, PanelType::Stat | PanelType::Gauge) {
                    continue;
                }

                let mut app = test_app();
                app.time.set_view_end_ts(1_700_000_060);
                let mut panel = graph_panel("Service health");
                panel.spec_mut().panel_type = kind;
                panel.spec_mut().display = display.clone();
                if expected != "No data" {
                    panel.data.series = vec![SeriesView {
                        query_index: 0,
                        name: "up".into(),
                        display_name: None,
                        value,
                        points: vec![(1_700_000_000.0, 1.0)],
                    }];
                }
                app.panels = vec![panel];
                app.reindex_panels_for_test();
                app.apply_layout(crate::dashboard::DashboardLayout::flat(1));
                let series = &app.panels[0].data.series;
                match expected {
                    "No data" => assert!(series.is_empty()),
                    "Offline" => assert!(series[0].value.is_none()),
                    _ => assert!(series[0].value.is_some_and(f64::is_nan)),
                }
                for (width, height) in [(80, 24), (44, 12)] {
                    if width == 44 && kind != PanelType::BarGauge {
                        continue;
                    }
                    let text = last_good_contract_capture(
                        &app,
                        width,
                        height,
                        &format!("{kind:?}-{expected}"),
                    );
                    assert!(
                        text.contains("Service health") && text.contains(expected),
                        "{kind:?}: {text}"
                    );
                    assert!(
                        !text.contains("Fallback")
                            && !text.contains("NaN")
                            && !text.contains("Zero"),
                        "{text}"
                    );
                }
            }
        }
    }

    #[test]
    fn summary_panels_display_reduced_scalar_instead_of_latest_point() {
        for panel_type in [PanelType::Stat, PanelType::Gauge, PanelType::BarGauge] {
            let mut app = test_app();
            let mut panel = graph_panel("Summary CPU");
            panel.spec_mut().panel_type = panel_type;
            panel.spec_mut().min = Some(0.0);
            panel.spec_mut().max = Some(10.0);
            panel.data.series = vec![SeriesView {
                query_index: 0,
                name: "cpu".to_string(),
                display_name: None,
                value: Some(4.0),
                points: vec![
                    (1_700_000_000.0, 1.0),
                    (1_700_000_060.0, 3.0),
                    (1_700_000_120.0, 8.0),
                ],
            }];
            app.panels = vec![panel];
            app.reindex_panels_for_test();
            app.apply_layout(crate::dashboard::DashboardLayout::flat(1));
            for (width, height) in [(80, 24), (60, 20)] {
                let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
                terminal
                    .draw(|frame| {
                        let _ = draw_ui(frame, &app.view());
                    })
                    .unwrap();
                let text = terminal_text(&terminal);
                assert!(text.contains("Summary CPU"), "{panel_type:?}: {text}");
                assert!(text.contains("4.00"), "{panel_type:?}: {text}");
                assert!(!text.contains("8.00"), "{panel_type:?}: {text}");
                if panel_type == PanelType::Gauge
                    && let Ok(root) = std::env::var("GRAFATUI_REDUCE_CAPTURE_DIR")
                {
                    let directory = std::path::PathBuf::from(root);
                    std::fs::create_dir_all(&directory).unwrap();
                    capture_buffer(
                        &terminal,
                        &directory.join(format!("gauge-{width}x{height}.json")),
                    );
                }
            }
        }
    }

    #[test]
    fn gauge_uses_no_value_for_visible_null_samples() {
        let render = |value: Option<f64>,
                      has_visible_series: bool,
                      no_value: Option<&str>,
                      min: f64,
                      viewport: (u16, u16)| {
            let mut app = test_app();
            let mut panel = graph_panel("Cache health");
            panel.spec_mut().panel_type = PanelType::Gauge;
            panel.spec_mut().min = Some(min);
            panel.spec_mut().max = Some(100.0);
            panel.spec_mut().display.no_value = no_value.map(str::to_owned);
            if has_visible_series {
                panel.data.series = vec![SeriesView {
                    query_index: 0,
                    name: "cache_hit_ratio".to_string(),
                    display_name: None,
                    value,
                    points: vec![],
                }];
            }
            app.panels = vec![panel];
            app.reindex_panels_for_test();
            app.apply_layout(crate::dashboard::DashboardLayout::flat(1));
            if has_visible_series {
                assert_eq!(app.panels[0].data.series[0].value, value);
            }

            let mut terminal = Terminal::new(TestBackend::new(viewport.0, viewport.1)).unwrap();
            terminal
                .draw(|frame| {
                    let _ = draw_ui(frame, &app.view());
                })
                .unwrap();
            if value.is_none() {
                let cell = terminal.backend().buffer().cell((3, 7)).unwrap();
                assert_eq!(cell.bg, app.view().theme.background);
            }
            (terminal_text(&terminal), terminal)
        };
        let capture = |terminal: &Terminal<TestBackend>, name: &str, viewport: (u16, u16)| {
            if let Ok(root) = std::env::var("GRAFATUI_GAUGE_NO_VALUE_CAPTURE_DIR") {
                let directory = std::path::PathBuf::from(root);
                std::fs::create_dir_all(&directory).unwrap();
                capture_buffer(
                    terminal,
                    &directory.join(format!("{name}-{}x{}.json", viewport.0, viewport.1)),
                );
            }
        };

        let (configured, terminal) = render(None, true, Some("n/a"), 0.0, (80, 24));
        assert!(configured.contains("n/a (cache_hit_ratio)"), "{configured}");
        assert!(
            !configured.contains("0.00 (cache_hit_ratio)"),
            "{configured}"
        );
        assert_eq!(
            terminal.backend().buffer().cell((3, 7)).unwrap().symbol(),
            " ",
            "a null value must leave the gauge fill empty"
        );
        capture(&terminal, "gauge-null-configured", (80, 24));

        let (negative_minimum, terminal) = render(None, true, Some("n/a"), -100.0, (80, 24));
        assert!(negative_minimum.contains("n/a (cache_hit_ratio)"));
        assert_eq!(
            terminal.backend().buffer().cell((3, 7)).unwrap().symbol(),
            " ",
            "a null value must leave the gauge empty even with a negative minimum"
        );
        capture(&terminal, "gauge-null-negative-min", (80, 24));

        let (default, terminal) = render(None, true, None, 0.0, (80, 24));
        assert!(default.contains("- (cache_hit_ratio)"), "{default}");
        assert!(!default.contains("0.00 (cache_hit_ratio)"), "{default}");
        capture(&terminal, "gauge-null-default", (80, 24));

        let (numeric, terminal) = render(Some(42.5), true, Some("n/a"), 0.0, (80, 24));
        assert!(numeric.contains("42.50 (cache_hit_ratio)"), "{numeric}");
        assert_eq!(
            terminal.backend().buffer().cell((3, 7)).unwrap().symbol(),
            "█",
            "a numeric gauge value should retain its proportional fill"
        );
        capture(&terminal, "gauge-numeric", (80, 24));

        let (no_series, terminal) = render(None, false, Some("n/a"), 0.0, (80, 24));
        assert!(
            no_series.contains("No data") && !no_series.contains("0.00"),
            "{no_series}"
        );
        capture(&terminal, "gauge-no-series", (80, 24));

        let (narrow, terminal) = render(None, true, Some("n/a"), 0.0, (60, 20));
        assert!(narrow.contains("n/a (cache_hit_ratio)"), "{narrow}");
        capture(&terminal, "gauge-null-narrow", (60, 20));
    }

    #[test]
    fn structurally_flat_layout_growth_uses_rendered_panel_count() {
        let mut app = test_app();
        app.panels = vec![graph_panel("CPU")];
        app.reindex_panels_for_test();
        app.apply_layout(crate::dashboard::DashboardLayout::flat(1));
        app.panels.push(graph_panel("Memory"));
        app.panels[1].id = crate::dashboard::PanelId::source(1);
        let mut terminal = Terminal::new(TestBackend::new(120, 40)).unwrap();

        terminal
            .draw(|frame| {
                let _ = draw_ui(frame, &app.view());
            })
            .unwrap();

        let text = terminal_text(&terminal);
        assert!(text.contains("panels=2"));
        assert!(!text.contains("panels=1/2"));
        assert!(text.contains("CPU"));
        assert!(text.contains("Memory"));
    }

    #[test]
    fn row_search_overlay_renders_visible_row_candidate_at_narrow_viewport() {
        let mut app = nested_row_app();
        app.mode = AppMode::Search;
        app.search.open();
        for character in "Expanded".chars() {
            app.search.edit(character);
        }
        let size = Rect::new(0, 0, 72, 24);
        let overlay = centered_rect(60, 20, size);
        let mut terminal = Terminal::new(TestBackend::new(size.width, size.height)).unwrap();

        terminal
            .draw(|frame| {
                let _ = draw_ui(frame, &app.view());
            })
            .unwrap();

        let text = rect_text(&terminal, overlay);
        assert!(text.contains("Search Dashboard"));
        assert!(text.contains("> Expanded"));
        assert!(text.contains("▼ Expanded"));
    }

    #[test]
    fn draw_caches_only_selected_panels_active_filtered_cluster() {
        let mut cpu_deploy = crate::annotations::test_event_at(50.0, "cpu deploy");
        cpu_deploy.tags = vec!["deploy".to_string()];
        cpu_deploy.target = crate::annotations::AnnotationTarget::PanelTitles(
            ["CPU".to_string()].into_iter().collect(),
        );
        let mut cpu_incident = crate::annotations::test_event_at(50.0, "cpu incident");
        cpu_incident.tags = vec!["incident".to_string()];
        cpu_incident.target = crate::annotations::AnnotationTarget::PanelTitles(
            ["CPU".to_string()].into_iter().collect(),
        );
        let mut memory_incident = crate::annotations::test_event_at(50.0, "memory incident");
        memory_incident.tags = vec!["incident".to_string()];
        memory_incident.target = crate::annotations::AnnotationTarget::PanelTitles(
            ["Memory".to_string()].into_iter().collect(),
        );
        let mut app = test_app();
        app.panels = vec![graph_panel("CPU"), graph_panel("Memory")];
        app.reindex_panels_for_test();
        app.apply_layout(crate::dashboard::DashboardLayout::flat(app.panels.len()));
        app.time.set_view_end_ts(100);
        app.time.set_range(std::time::Duration::from_secs(100));
        app.mode = AppMode::Inspect;
        app.time.set_cursor(50.0);
        app.annotations = crate::annotations::AnnotationState::from_events_for_test(vec![
            cpu_deploy,
            cpu_incident,
            memory_incident,
        ]);
        app.annotations
            .set_filter(crate::annotations::TagFilter::from_selected([
                "deploy".to_string()
            ]));
        let mut terminal = Terminal::new(TestBackend::new(120, 30)).unwrap();

        let mut result = RenderResult::default();
        terminal
            .draw(|frame| result = draw_ui(frame, &app.view()))
            .unwrap();
        assert_eq!(
            result
                .selected_annotation_cluster
                .as_ref()
                .unwrap()
                .iter()
                .map(|event| event.text.as_str())
                .collect::<Vec<_>>(),
            vec!["cpu deploy"]
        );

        app.navigation
            .set_selected_item(Some(crate::dashboard::DashboardItemId::panel(1)));
        terminal
            .draw(|frame| result = draw_ui(frame, &app.view()))
            .unwrap();
        assert!(result.selected_annotation_cluster.is_none());

        let mut memory_deploy = crate::annotations::test_event_at(50.0, "memory deploy");
        memory_deploy.tags = vec!["deploy".to_string()];
        memory_deploy.target = crate::annotations::AnnotationTarget::PanelTitles(
            ["Memory".to_string()].into_iter().collect(),
        );
        app.annotations =
            crate::annotations::AnnotationState::from_events_for_test(vec![memory_deploy]);
        app.panels[1].spec_mut().panel_type = crate::dashboard::panel::PanelType::Unknown;
        terminal
            .draw(|frame| result = draw_ui(frame, &app.view()))
            .unwrap();
        assert!(result.selected_annotation_cluster.is_none());
    }

    #[test]
    fn footer_composes_annotation_warning_with_export_and_inspect_status() {
        let mut app = test_app();
        let status = Some("Exported frame.svg");
        app.mode = AppMode::Inspect;
        app.time.set_cursor(1_700_000_000.0);
        app.annotations =
            crate::annotations::AnnotationState::warning_for_test("events.jsonl:2: invalid time");

        let detail = build_footer_detail(&app.view(), status);

        assert!(detail.contains("Cursor:"));
        assert!(detail.contains("Annotations: events.jsonl:2: invalid time"));
        assert!(detail.contains("Exported frame.svg"));
    }

    #[test]
    fn footer_composes_annotation_warning_with_sorted_filter_summary() {
        let mut event = crate::annotations::test_event_at(10.0, "deploy");
        event.target = crate::annotations::AnnotationTarget::PanelTitles(
            ["CPU".to_string()].into_iter().collect(),
        );
        let mut app = test_app();
        app.annotations = crate::annotations::AnnotationState::from_events_for_test(vec![event]);
        app.annotations
            .reconcile_targets(&["CPU".to_string(), "CPU".to_string()]);
        app.annotations
            .set_filter(crate::annotations::TagFilter::from_selected([
                "incident".to_string(),
                "deploy".to_string(),
            ]));

        assert_eq!(
            build_footer_detail(&app.view(), None),
            "Annotations: target \"CPU\" matches 2 graph/timeseries panels; applied to all | tags deploy|incident"
        );
    }

    #[test]
    fn footer_omits_annotation_status_when_disabled() {
        let app = test_app();
        assert!(!build_footer_detail(&app.view(), None).contains("Annotations:"));
    }
}
