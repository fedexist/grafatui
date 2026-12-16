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

//! SVG shell: root element, header/footer, row headers, and panel dispatch.

mod graph;
mod panels;
pub(crate) mod primitives;

use self::graph::render_graph_panel;
use self::panels::{
    render_bar_gauge_panel, render_gauge_panel, render_heatmap_panel, render_stat_panel,
    render_table_panel,
};
use self::primitives::{
    PlotRect, color_hex, escape_xml, scaled_rect, write_rect, write_styled_text, write_text,
};
use crate::app::{AppMode, DashboardView, PanelRuntime, QueryIntervals};
use crate::dashboard::panel::PanelType;
use crate::ui;
use ratatui::layout::Rect;
use ratatui::style::Color;
use std::fmt::Write as _;

pub(crate) const CELL_WIDTH: f64 = crate::dashboard::LOGICAL_CELL_WIDTH_PX as f64;
pub(crate) const CELL_HEIGHT: f64 = crate::dashboard::LOGICAL_CELL_HEIGHT_PX as f64;
pub(crate) const FONT_SIZE: f64 = 13.0;
pub(crate) const SMALL_FONT_SIZE: f64 = 11.0;
pub(crate) const PANEL_PADDING: f64 = 12.0;
pub(crate) const TITLE_HEIGHT: f64 = 28.0;
pub(crate) const X_LABEL_HEIGHT: f64 = 24.0;
pub(crate) const LEGEND_HEIGHT: f64 = 28.0;

pub(crate) fn render_svg_recording(
    app: &DashboardView<'_>,
    viewport: Rect,
    recording: bool,
) -> String {
    let width = f64::from(viewport.width).max(1.0) * CELL_WIDTH;
    let height = f64::from(viewport.height).max(1.0) * CELL_HEIGHT;
    let bg = color_hex(app.theme.background, "#111111");
    let text = color_hex(app.theme.text, "#e6e6e6");
    let border = color_hex(app.theme.border, "#555555");

    let mut out = String::new();
    write!(
        out,
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{width:.0}" height="{height:.0}" viewBox="0 0 {width:.0} {height:.0}">"#
    )
    .unwrap();
    write!(out, r#"<rect width="100%" height="100%" fill="{bg}"/>"#).unwrap();
    write!(
        out,
        r#"<g font-family="ui-monospace, SFMono-Regular, Menlo, Consolas, monospace" font-size="{FONT_SIZE}" fill="{text}">"#
    )
    .unwrap();
    render_header(app, &mut out, width, &text, &border);

    for item in ui::visible_dashboard_rects(viewport, app.view()) {
        let selected = app.navigation.is_selected(&item.id);
        let render_context = ui::panel_render_context(app, &item);
        match item.kind {
            ui::DashboardRectKind::Panel { id, .. } => {
                let Some(panel) = app.panels.iter().find(|panel| panel.id == id) else {
                    continue;
                };
                let panel_rect = scaled_rect(item.rect);
                render_panel(
                    app,
                    render_context.unwrap(),
                    panel,
                    panel_rect,
                    selected,
                    &mut out,
                );
            }
            ui::DashboardRectKind::Row {
                row_id,
                depth,
                collapsed,
            } => render_row_header(
                app,
                row_id,
                depth,
                collapsed,
                scaled_rect(item.rect),
                selected,
                &mut out,
            ),
            ui::DashboardRectKind::Tabs { group_id, depth } => {
                if let Some(group) = app.layout.tabs(group_id) {
                    let titles = group
                        .tabs
                        .iter()
                        .map(|tab| tab.title.clone())
                        .collect::<Vec<_>>();
                    let geometry = ui::tab_bar_geometry(item.rect, &titles, group.active, depth);
                    for segment in geometry.segments {
                        let rect = scaled_rect(segment.rect);
                        let color = color_hex(
                            if segment.active {
                                app.theme.title
                            } else {
                                app.theme.text
                            },
                            &text,
                        );
                        let weight = if segment.active {
                            r#" font-weight="bold""#
                        } else {
                            ""
                        };
                        let decoration = if selected {
                            r#" text-decoration="underline""#
                        } else {
                            ""
                        };
                        write!(
                            out,
                            r#"<text x="{:.2}" y="{:.2}" fill="{}" font-size="{:.1}" text-anchor="start"{}{}>{}</text>"#,
                            rect.left,
                            rect.top + FONT_SIZE,
                            color,
                            FONT_SIZE,
                            weight,
                            decoration,
                            escape_xml(&segment.text)
                        )
                        .unwrap();
                    }
                }
            }
            ui::DashboardRectKind::TabEmpty { .. } => {
                let rect = scaled_rect(item.rect);
                write_text(
                    &mut out,
                    rect.left + 16.0,
                    rect.top + FONT_SIZE,
                    "No supported panels in this tab",
                    &text,
                    "start",
                    FONT_SIZE,
                );
            }
        }
    }

    render_footer(app, &mut out, width, height, &text, &border, recording);
    out.push_str("</g></svg>");
    out
}

fn render_header(app: &DashboardView<'_>, out: &mut String, width: f64, text: &str, border: &str) {
    write!(
        out,
        r#"<rect x="4" y="4" width="{:.0}" height="44" fill="none" stroke="{border}"/>"#,
        width - 8.0
    )
    .unwrap();
    let title = format!(
        "{} - range={} step={} panels={}",
        app.title,
        humantime::format_duration(app.time.range()),
        humantime::format_duration(
            QueryIntervals::for_policy(
                app.time.range(),
                app.step_policy,
                app.scrape_interval,
                None,
                None,
            )
            .step
        ),
        displayed_panel_count(app)
    );
    write_text(out, width / 2.0, 31.0, &title, text, "middle", FONT_SIZE);
}

fn displayed_panel_count(app: &DashboardView<'_>) -> String {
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

fn render_row_header(
    app: &DashboardView<'_>,
    row_id: crate::dashboard::RowId,
    depth: usize,
    collapsed: bool,
    rect: PlotRect,
    selected: bool,
    out: &mut String,
) {
    let Some(row) = app.layout.row(row_id) else {
        return;
    };
    let color = color_hex(
        if selected {
            app.theme.border_selected
        } else {
            app.theme.border
        },
        "#555555",
    );
    let marker = if collapsed { '▶' } else { '▼' };
    let title = format!("{marker} {}{}", "  ".repeat(depth), row.title);
    write_rect(out, rect, "none", &color, if selected { 2.0 } else { 1.0 });
    write_styled_text(
        out,
        rect.left + 4.0,
        rect.top + (rect.height * 0.75),
        &title,
        &color,
        "start",
        FONT_SIZE,
        selected,
    );
}

fn render_footer(
    app: &DashboardView<'_>,
    out: &mut String,
    width: f64,
    height: f64,
    text: &str,
    border: &str,
    recording: bool,
) {
    write!(
        out,
        r#"<line x1="4" y1="{:.0}" x2="{:.0}" y2="{:.0}" stroke="{border}"/>"#,
        height - 30.0,
        width - 4.0,
        height - 30.0
    )
    .unwrap();
    let mode = match app.mode {
        AppMode::Normal => "NORMAL",
        AppMode::Search => "SEARCH",
        AppMode::Variables => "VARIABLES",
        AppMode::Fullscreen => "FULLSCREEN",
        AppMode::Inspect => "INSPECT",
        AppMode::FullscreenInspect => "FULLSCREEN INSPECT",
    };
    let recording = if recording { " | REC" } else { "" };
    write_text(
        out,
        10.0,
        height - 11.0,
        &format!("Mode: {mode}{recording}"),
        text,
        "start",
        SMALL_FONT_SIZE,
    );
}

pub(crate) fn render_panel(
    app: &DashboardView<'_>,
    context: ui::PanelRenderContext,
    panel: &PanelRuntime,
    rect: PlotRect,
    selected: bool,
    out: &mut String,
) {
    let theme = app.theme;
    let border = if selected {
        color_hex(theme.border_selected, "#f0d000")
    } else {
        color_hex(theme.border, "#555555")
    };
    let title = color_hex(theme.title, "#00c8ff");
    let bg = color_hex(theme.background, "#111111");

    write!(
        out,
        r#"<rect x="{:.0}" y="{:.0}" width="{:.0}" height="{:.0}" fill="{bg}" stroke="{border}"/>"#,
        rect.left, rect.top, rect.width, rect.height
    )
    .unwrap();
    let blocking_error = panel.data.last_error.is_some() && panel.data.series.is_empty();
    let fitted_error_title =
        (context.content_fit && blocking_error).then(|| format!("{} - ERROR", panel.spec.title));
    let notice = ui::data_notice(panel);
    let displayed_title = notice
        .map(|(notice, _)| format!("{} {notice}", panel.spec.title))
        .unwrap_or_else(|| panel.spec.title.clone());
    let title_color = notice.map_or(title.as_str(), |(_, level)| match level {
        ui::NoticeLevel::Error => "#ff5555",
        ui::NoticeLevel::Warning => "#d6c343",
    });
    write_text(
        out,
        rect.left + 8.0,
        rect.top + 18.0,
        fitted_error_title.as_deref().unwrap_or(&displayed_title),
        title_color,
        "start",
        FONT_SIZE,
    );

    let fitted_body = context.content_fit && panel.spec.panel_type == PanelType::Table;
    let inner = if fitted_body {
        PlotRect {
            left: rect.left + CELL_WIDTH,
            top: rect.top + CELL_HEIGHT,
            width: (rect.width - CELL_WIDTH * 2.0).max(0.0),
            height: (rect.height - CELL_HEIGHT * 2.0).max(0.0),
        }
    } else {
        PlotRect {
            left: rect.left + PANEL_PADDING,
            top: rect.top + TITLE_HEIGHT,
            width: (rect.width - PANEL_PADDING * 2.0).max(0.0),
            height: (rect.height - TITLE_HEIGHT - PANEL_PADDING).max(0.0),
        }
    };

    if let Some(err) = &panel.data.last_error
        && blocking_error
    {
        if context.content_fit {
            let width = (inner.width / CELL_WIDTH) as u16;
            let capacity = (inner.height / CELL_HEIGHT) as u16;
            let window = ui::error_body_window(
                err,
                width,
                context
                    .body_offset
                    .saturating_add(context.local_body_offset),
                capacity,
            );
            let text = color_hex(theme.text, "#e6e6e6");
            for (row, line) in window.lines.iter().enumerate() {
                write_text(
                    out,
                    inner.left,
                    inner.top + 15.0 + row as f64 * CELL_HEIGHT,
                    line,
                    &text,
                    "start",
                    FONT_SIZE,
                );
            }
            return;
        }
        write_text(
            out,
            inner.left,
            inner.top + 18.0,
            err,
            &color_hex(Color::Red, "#ff5555"),
            "start",
            FONT_SIZE,
        );
        return;
    }

    match panel.spec.panel_type {
        PanelType::Graph | PanelType::Unknown => {
            render_graph_panel(app, context.index, panel, inner, out)
        }
        PanelType::Stat => render_stat_panel(app, panel, inner, out),
        PanelType::Gauge => render_gauge_panel(app, panel, inner, out),
        PanelType::BarGauge => render_bar_gauge_panel(app, panel, inner, out),
        PanelType::Table => render_table_panel(app, panel, inner, context, out),
        PanelType::Heatmap => render_heatmap_panel(app, panel, inner, out),
    }
}
