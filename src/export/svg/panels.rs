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

//! Non-graph panel renderers: stat, gauge, bar gauge, table, and heatmap.

use super::graph::render_sparkline;
use super::primitives::{LineStyle, PlotRect, color_hex, draw_line, write_rect, write_text};
use super::{CELL_HEIGHT, FONT_SIZE, SMALL_FONT_SIZE};
use crate::app::{DashboardView, PanelRuntime, SeriesView};
use crate::ui;
use ratatui::style::Color;

pub(crate) fn render_stat_panel(
    app: &DashboardView<'_>,
    panel: &PanelRuntime,
    rect: PlotRect,
    out: &mut String,
) {
    let Some(series) = panel
        .data
        .series
        .iter()
        .find(|series| panel.series_visible(series))
    else {
        render_no_data(app, rect, out);
        return;
    };

    // Mirror the TUI distinction: a visible null series can show Grafana's
    // noValue fallback, but a panel with no visible series still renders No data.
    let color = series
        .value
        .map(|value| value_color(app, panel, value))
        .unwrap_or_else(|| color_hex(app.theme.text, "#e6e6e6"));
    let text = color_hex(app.theme.text, "#e6e6e6");
    write_text(
        out,
        rect.left + rect.width / 2.0,
        rect.top + 34.0,
        &panel.spec.display.format_value(series.value),
        &color,
        "middle",
        28.0,
    );
    write_text(
        out,
        rect.left + rect.width / 2.0,
        rect.top + 56.0,
        series.label(),
        &text,
        "middle",
        SMALL_FONT_SIZE,
    );

    let sparkline = PlotRect {
        left: rect.left + 8.0,
        top: rect.top + 72.0,
        width: (rect.width - 16.0).max(1.0),
        height: (rect.height - 82.0).max(1.0),
    };
    render_sparkline(series, sparkline, &color, out);
}

pub(crate) fn render_gauge_panel(
    app: &DashboardView<'_>,
    panel: &PanelRuntime,
    rect: PlotRect,
    out: &mut String,
) {
    let Some((series, value)) = first_visible_value(panel) else {
        render_no_data(app, rect, out);
        return;
    };

    let min = panel.spec.min.unwrap_or(0.0);
    let max = panel
        .spec
        .max
        .unwrap_or(if value > 100.0 { value * 1.2 } else { 100.0 });
    let ratio = value_ratio(value, min, max);
    let color = value_color(app, panel, value);
    let text = color_hex(app.theme.text, "#e6e6e6");
    let track = color_hex(Color::DarkGray, "#444444");
    let gauge = PlotRect {
        left: rect.left + 10.0,
        top: rect.top + rect.height / 2.0 - 13.0,
        width: (rect.width - 20.0).max(1.0),
        height: 26.0,
    };

    write_rect(out, gauge, &track, "none", 0.0);
    let fill = PlotRect {
        width: gauge.width * ratio,
        ..gauge
    };
    write_rect(out, fill, &color, "none", 0.0);
    write_text(
        out,
        rect.left + rect.width / 2.0,
        gauge.top - 12.0,
        series.label(),
        &text,
        "middle",
        SMALL_FONT_SIZE,
    );
    write_text(
        out,
        rect.left + rect.width / 2.0,
        gauge.top + 18.0,
        &format!(
            "{} ({:.0}%)",
            panel.spec.display.format_value(Some(value)),
            ratio * 100.0
        ),
        "#ffffff",
        "middle",
        FONT_SIZE,
    );
    write_text(
        out,
        gauge.left,
        gauge.bottom() + 17.0,
        &panel.spec.display.format_number(min),
        &text,
        "start",
        SMALL_FONT_SIZE,
    );
    write_text(
        out,
        gauge.right(),
        gauge.bottom() + 17.0,
        &panel.spec.display.format_number(max),
        &text,
        "end",
        SMALL_FONT_SIZE,
    );
}

pub(crate) fn render_bar_gauge_panel(
    app: &DashboardView<'_>,
    panel: &PanelRuntime,
    rect: PlotRect,
    out: &mut String,
) {
    let mut values = panel
        .data
        .series
        .iter()
        .filter(|series| panel.series_visible(series))
        .filter_map(|series| series.value.map(|value| (series, value)))
        .collect::<Vec<_>>();
    values.sort_by(|(_, a), (_, b)| b.partial_cmp(a).unwrap_or(std::cmp::Ordering::Equal));

    if values.is_empty() {
        render_no_data(app, rect, out);
        return;
    }

    let max_value = values
        .iter()
        .filter_map(|(_, value)| value.is_finite().then_some(*value))
        .fold(0.0_f64, f64::max)
        .max(1.0);
    let row_height = 22.0;
    let max_rows = (rect.height / row_height).floor().max(1.0) as usize;
    let label_width = (rect.width * 0.32).clamp(80.0, 180.0);
    let bar_width = (rect.width - label_width - 76.0).max(1.0);
    let text = color_hex(app.theme.text, "#e6e6e6");
    let track = color_hex(Color::DarkGray, "#444444");

    for (row, (series, value)) in values.into_iter().take(max_rows).enumerate() {
        let y = rect.top + row as f64 * row_height + 15.0;
        let ratio = (value / max_value).clamp(0.0, 1.0);
        let color = value_color(app, panel, value);
        write_text(
            out,
            rect.left + 4.0,
            y,
            series.label(),
            &text,
            "start",
            SMALL_FONT_SIZE,
        );
        let track_rect = PlotRect {
            left: rect.left + label_width,
            top: y - 12.0,
            width: bar_width,
            height: 14.0,
        };
        write_rect(out, track_rect, &track, "none", 0.0);
        write_rect(
            out,
            PlotRect {
                width: track_rect.width * ratio,
                ..track_rect
            },
            &color,
            "none",
            0.0,
        );
        write_text(
            out,
            track_rect.right() + 8.0,
            y,
            &panel.spec.display.format_value(Some(value)),
            &color,
            "start",
            SMALL_FONT_SIZE,
        );
    }
}

pub(crate) fn render_table_panel(
    app: &DashboardView<'_>,
    panel: &PanelRuntime,
    rect: PlotRect,
    context: ui::PanelRenderContext,
    out: &mut String,
) {
    if context.content_fit && (rect.width == 0.0 || rect.height == 0.0) {
        return;
    }
    let values = ui::prepare_table_rows(panel);
    if values.is_empty() {
        render_no_data(app, rect, out);
        return;
    }

    let text = color_hex(app.theme.text, "#e6e6e6");
    let title = color_hex(app.theme.title, "#00c8ff");
    let border = color_hex(app.theme.border, "#555555");
    let row_height = if context.content_fit {
        CELL_HEIGHT
    } else {
        20.0
    };
    let value_x = rect.left + rect.width * 0.7;
    let max_rows = if context.content_fit {
        ((rect.height / CELL_HEIGHT).floor().max(0.0) as usize).saturating_sub(2)
    } else {
        ((rect.height - row_height) / row_height).floor().max(1.0) as usize
    };
    let offset = if context.content_fit {
        ui::panel_body_offset(
            values.len() as u64,
            context.body_offset,
            context.local_body_offset,
            max_rows.min(u16::MAX as usize) as u16,
        ) as usize
    } else {
        0
    };

    write_text(
        out,
        rect.left + 6.0,
        rect.top + 15.0,
        "Series",
        &title,
        "start",
        SMALL_FONT_SIZE,
    );
    write_text(
        out,
        value_x,
        rect.top + 15.0,
        "Value",
        &title,
        "start",
        SMALL_FONT_SIZE,
    );
    draw_line(
        out,
        (rect.left, rect.top + row_height),
        (rect.right(), rect.top + row_height),
        LineStyle {
            color: &border,
            dash: None,
            width: 0.8,
        },
    );

    for (row, series) in values.into_iter().skip(offset).take(max_rows).enumerate() {
        let y = rect.top + row_height * (row as f64 + if context.content_fit { 3.0 } else { 2.0 })
            - 5.0;
        let value = series.value;
        let value_color = series
            .color
            .map(|color| color_hex(color, "#00ff88"))
            .unwrap_or_else(|| {
                if series.has_value {
                    color_hex(app.theme.palette[0], "#00ff88")
                } else {
                    text.clone()
                }
            });
        write_text(
            out,
            rect.left + 6.0,
            y,
            series.name,
            &text,
            "start",
            SMALL_FONT_SIZE,
        );
        write_text(
            out,
            value_x,
            y,
            &value,
            &value_color,
            "start",
            SMALL_FONT_SIZE,
        );
    }
}

pub(crate) fn render_heatmap_panel(
    app: &DashboardView<'_>,
    panel: &PanelRuntime,
    rect: PlotRect,
    out: &mut String,
) {
    let visible = panel
        .data
        .series
        .iter()
        .filter(|series| panel.series_visible(series))
        .collect::<Vec<_>>();
    if visible.is_empty() {
        render_no_data(app, rect, out);
        return;
    }

    let (mut min, mut max) = (f64::MAX, f64::MIN);
    for series in &visible {
        for (_, value) in &series.points {
            if value.is_finite() {
                min = min.min(*value);
                max = max.max(*value);
            }
        }
    }
    if !min.is_finite() || !max.is_finite() || min == max {
        render_no_data(app, rect, out);
        return;
    }

    let label_width = (rect.width * 0.24).clamp(60.0, 150.0);
    let plot_left = rect.left + label_width;
    let plot_width = (rect.width - label_width - 4.0).max(1.0);
    let rows = visible
        .len()
        .min((rect.height / 18.0).floor().max(1.0) as usize);
    let row_height = (rect.height / rows as f64).max(1.0);
    let cols = (plot_width / 10.0).floor().max(1.0) as usize;
    let cell_width = plot_width / cols as f64;
    let text = color_hex(app.theme.text, "#e6e6e6");

    for (row, series) in visible.into_iter().take(rows).enumerate() {
        let top = rect.top + row as f64 * row_height;
        write_text(
            out,
            rect.left + 4.0,
            top + row_height.min(16.0),
            series.label(),
            &text,
            "start",
            SMALL_FONT_SIZE,
        );
        if series.points.is_empty() {
            continue;
        }
        let step = (series.points.len() as f64 / cols as f64).max(1.0);
        for col in 0..cols {
            let point = ((col as f64 * step) as usize).min(series.points.len() - 1);
            let value = series.points[point].1;
            let color = if value.is_finite() {
                let normalized = ((value - min) / (max - min)).clamp(0.0, 1.0);
                color_hex(ui::value_to_heatmap_color(normalized), "#666666")
            } else {
                color_hex(Color::DarkGray, "#444444")
            };
            write_rect(
                out,
                PlotRect {
                    left: plot_left + col as f64 * cell_width,
                    top,
                    width: cell_width.max(1.0),
                    height: (row_height - 2.0).max(1.0),
                },
                &color,
                "none",
                0.0,
            );
        }
    }
}

pub(crate) fn first_visible_value(panel: &PanelRuntime) -> Option<(&SeriesView, f64)> {
    panel
        .data
        .series
        .iter()
        .filter(|series| panel.series_visible(series))
        .find_map(|series| series.value.map(|value| (series, value)))
}

pub(crate) fn value_color(app: &DashboardView<'_>, panel: &PanelRuntime, value: f64) -> String {
    color_hex(
        panel
            .get_color_for_value(value)
            .unwrap_or(app.theme.palette[0]),
        "#00ff88",
    )
}

pub(crate) fn value_ratio(value: f64, min: f64, max: f64) -> f64 {
    if !value.is_finite() || max <= min {
        return 0.0;
    }
    ((value - min) / (max - min)).clamp(0.0, 1.0)
}

pub(crate) fn render_no_data(app: &DashboardView<'_>, rect: PlotRect, out: &mut String) {
    write_text(
        out,
        rect.left + 8.0,
        rect.top + 24.0,
        "No data",
        &color_hex(app.theme.text, "#e6e6e6"),
        "start",
        FONT_SIZE,
    );
}
