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

//! Graph panel rendering: axes, series, annotations, legend, and thresholds.

use super::primitives::{
    LineStyle, PlotRect, color_hex, draw_line, escape_xml, map_x, map_y, time_ticks, value_ticks,
    write_text,
};
use super::{LEGEND_HEIGHT, SMALL_FONT_SIZE, X_LABEL_HEIGHT};
use crate::annotations::{
    AnnotationCluster, AnnotationPanelContext, cluster_events_by, format_cluster_detail_lines,
};
use crate::app::Theme;
use crate::app::{DashboardView, PanelRuntime, QueryIntervals, SeriesView};
use crate::dashboard::panel::{PanelType, ThresholdMode};
use crate::ui;
use ratatui::style::Color;
use std::fmt::Write as _;

pub(crate) fn render_graph_panel(
    app: &DashboardView<'_>,
    panel_index: usize,
    panel: &PanelRuntime,
    rect: PlotRect,
    out: &mut String,
) {
    if rect.width < 120.0 || rect.height < 80.0 {
        return;
    }

    let (x_min, x_max) = app.time.time_bounds();
    let annotations_enabled = panel.spec.panel_type == PanelType::Graph;
    let has_annotations = annotations_enabled
        && !app
            .annotations
            .events_for_panel(
                AnnotationPanelContext {
                    index: panel_index,
                    title: &panel.spec.title,
                },
                [x_min, x_max],
            )
            .is_empty();
    let legend_height = if panel.data.series.is_empty() && !has_annotations {
        0.0
    } else {
        LEGEND_HEIGHT
    };
    let y_label_width = 64.0;
    let plot = PlotRect {
        left: rect.left + y_label_width,
        top: rect.top + 6.0,
        width: (rect.width - y_label_width - 8.0).max(1.0),
        height: (rect.height - X_LABEL_HEIGHT - legend_height - 10.0).max(1.0),
    };

    let x_bounds = [x_min, x_max];
    let y_bounds = ui::calculate_y_bounds(panel);
    let text = color_hex(app.theme.text, "#e6e6e6");
    let axis = color_hex(Color::Gray, "#777777");
    let grid = "#6d6d6d";
    let graph_options = panel.graph_options();

    write!(
        out,
        r#"<line x1="{:.2}" y1="{:.2}" x2="{:.2}" y2="{:.2}" stroke="{axis}"/>"#,
        plot.left,
        plot.top,
        plot.left,
        plot.bottom()
    )
    .unwrap();
    write!(
        out,
        r#"<line x1="{:.2}" y1="{:.2}" x2="{:.2}" y2="{:.2}" stroke="{axis}"/>"#,
        plot.left,
        plot.bottom(),
        plot.right(),
        plot.bottom()
    )
    .unwrap();

    for tick in value_ticks(y_bounds[0], y_bounds[1]) {
        let y = map_y(tick, y_bounds, plot);
        draw_line(
            out,
            (plot.left, y),
            (plot.right(), y),
            LineStyle {
                color: grid,
                dash: Some("3 5"),
                width: 0.7,
            },
        );
        write_text(
            out,
            plot.left - 8.0,
            y + 4.0,
            &panel.spec.display.format_number(tick),
            grid,
            "end",
            SMALL_FONT_SIZE,
        );
    }

    for tick in time_ticks(x_min, x_max) {
        let x = map_x(tick, x_bounds, plot);
        draw_line(
            out,
            (x, plot.top),
            (x, plot.bottom()),
            LineStyle {
                color: grid,
                dash: Some("3 5"),
                width: 0.7,
            },
        );
        write_text(
            out,
            x,
            plot.bottom() + 17.0,
            &ui::format_time(tick),
            grid,
            "middle",
            SMALL_FONT_SIZE,
        );
    }

    write_text(
        out,
        plot.left - 8.0,
        plot.bottom() + 4.0,
        &panel.spec.display.format_number(y_bounds[0]),
        &text,
        "end",
        SMALL_FONT_SIZE,
    );
    write_text(
        out,
        plot.left - 8.0,
        plot.top + 4.0,
        &panel.spec.display.format_number(y_bounds[1]),
        &text,
        "end",
        SMALL_FONT_SIZE,
    );
    write_text(
        out,
        plot.left,
        plot.bottom() + 17.0,
        &ui::format_time(x_min),
        &text,
        "start",
        SMALL_FONT_SIZE,
    );
    write_text(
        out,
        plot.right(),
        plot.bottom() + 17.0,
        &ui::format_time(x_max),
        &text,
        "end",
        SMALL_FONT_SIZE,
    );

    for (value, color, dashed) in threshold_lines(panel, app) {
        if value <= y_bounds[0] || value >= y_bounds[1] {
            continue;
        }
        let y = map_y(value, y_bounds, plot);
        let color = color_hex(color, "#ffaa00");
        draw_line(
            out,
            (plot.left, y),
            (plot.right(), y),
            LineStyle {
                color: &color,
                dash: dashed.then_some("6 5"),
                width: 1.2,
            },
        );
        write_text(
            out,
            plot.left - 8.0,
            y + 4.0,
            &panel.spec.display.format_number(value),
            &color,
            "end",
            SMALL_FONT_SIZE,
        );
    }

    // Area fills remain behind annotations so marker lines stay legible.
    if graph_options.draw_style == crate::dashboard::panel::GraphDrawStyle::Line
        && let Some(opacity) = graph_area_opacity(&graph_options)
    {
        for (index, series) in panel.data.series.iter().enumerate() {
            if !panel.series_visible(series) {
                continue;
            }
            let color = color_hex(series_color(panel, app.theme, index), "#00ff88");
            render_graph_area(series, plot, y_bounds, x_bounds, &color, opacity, out);
        }
    }

    let annotation_clusters = if annotations_enabled {
        render_graph_annotations(app, panel_index, panel, plot, x_bounds, out)
    } else {
        Vec::new()
    };

    // Primary data follows annotations to preserve graph-data precedence.
    for (index, series) in panel.data.series.iter().enumerate() {
        if !panel.series_visible(series) {
            continue;
        }
        let color = series_color(panel, app.theme, index);
        let color = color_hex(color, "#00ff88");

        match graph_options.draw_style {
            crate::dashboard::panel::GraphDrawStyle::Points => {
                render_graph_points(series, plot, y_bounds, x_bounds, &color, out);
            }
            crate::dashboard::panel::GraphDrawStyle::Bars => {
                render_graph_bars(series, plot, y_bounds, x_bounds, &color, out);
            }
            crate::dashboard::panel::GraphDrawStyle::Line => {
                if let Some(path) = series_path(series, x_bounds, y_bounds, plot) {
                    write!(
                        out,
                        r#"<path data-role="graph-line" d="{path}" fill="none" stroke="{color}" stroke-width="1.6" stroke-linejoin="round" stroke-linecap="round"/>"#
                    )
                    .unwrap();
                }
                if graph_options.show_points == crate::dashboard::panel::GraphPointMode::Always {
                    render_graph_points(series, plot, y_bounds, x_bounds, &color, out);
                }
            }
        }
    }

    if let Some(cursor_x) = app.time.cursor_x()
        && cursor_x >= x_min
        && cursor_x <= x_max
    {
        let x = map_x(cursor_x, x_bounds, plot);
        draw_line(
            out,
            (x, plot.top),
            (x, plot.bottom()),
            LineStyle {
                color: "#ffffff",
                dash: Some("4 4"),
                width: 1.0,
            },
        );
    }

    let active_annotation =
        active_export_annotation(&annotation_clusters, app.time.cursor_x(), x_bounds, plot);
    let legend_top = plot.bottom() + X_LABEL_HEIGHT;
    if let Some(cluster) = active_annotation {
        render_annotation_details(
            cluster,
            plot.left,
            legend_top,
            plot.width,
            &color_hex(app.theme.border_selected, "#f0d000"),
            out,
        );
    } else {
        render_legend(app, panel, plot.left, legend_top, plot.width, out);
    }
}

fn render_graph_annotations<'a>(
    app: &'a DashboardView<'a>,
    panel_index: usize,
    panel: &PanelRuntime,
    plot: PlotRect,
    x_bounds: [f64; 2],
    out: &mut String,
) -> Vec<AnnotationCluster<'a>> {
    let events = app.annotations.events_for_panel(
        AnnotationPanelContext {
            index: panel_index,
            title: &panel.spec.title,
        },
        x_bounds,
    );
    let clusters = cluster_events_by(events, |timestamp| {
        Some(map_x(timestamp, x_bounds, plot).round() as u32)
    });
    let color = color_hex(app.theme.border_selected, "#f0d000");

    for cluster in &clusters {
        let x = f64::from(cluster.coordinate);
        write!(
            out,
            r#"<line data-role="annotation-marker" x1="{x:.2}" y1="{:.2}" x2="{x:.2}" y2="{:.2}" stroke="{color}" stroke-width="1.00" stroke-dasharray="3 4"/>"#,
            plot.top,
            plot.bottom()
        )
        .unwrap();
        write!(
            out,
            r#"<text x="{x:.2}" y="{:.2}" fill="{color}" font-size="{SMALL_FONT_SIZE:.1}" text-anchor="middle" data-role="annotation-count">{}</text>"#,
            plot.top + SMALL_FONT_SIZE,
            annotation_cluster_badge(cluster.events.len())
        )
        .unwrap();
    }

    clusters
}

pub(crate) fn annotation_cluster_badge(count: usize) -> char {
    match count {
        0 => ' ',
        1 => '•',
        2..=9 => char::from_digit(count as u32, 10).unwrap(),
        _ => '+',
    }
}

fn active_export_annotation<'a>(
    clusters: &'a [AnnotationCluster<'a>],
    cursor_x: Option<f64>,
    x_bounds: [f64; 2],
    plot: PlotRect,
) -> Option<&'a AnnotationCluster<'a>> {
    let cursor_x = cursor_x?;
    if cursor_x < x_bounds[0] || cursor_x > x_bounds[1] {
        return None;
    }
    let coordinate = map_x(cursor_x, x_bounds, plot).round() as u32;
    clusters
        .iter()
        .find(|cluster| cluster.coordinate == coordinate)
}

pub(crate) fn render_annotation_details(
    cluster: &AnnotationCluster<'_>,
    left: f64,
    top: f64,
    width: f64,
    color: &str,
    out: &mut String,
) {
    let character_budget = if width.is_finite() && width > 0.0 {
        (width / SMALL_FONT_SIZE).floor() as usize
    } else {
        0
    };
    let [heading, details] = format_cluster_detail_lines(cluster, character_budget);
    for (row, line) in [heading, details].iter().enumerate() {
        write!(
            out,
            r#"<text x="{left:.2}" y="{:.2}" fill="{color}" font-size="{SMALL_FONT_SIZE:.1}" text-anchor="start" data-role="annotation-detail">{}</text>"#,
            top + 12.0 + row as f64 * 13.0,
            escape_xml(line)
        )
        .unwrap();
    }
}

pub(crate) fn render_sparkline(series: &SeriesView, rect: PlotRect, color: &str, out: &mut String) {
    if rect.width <= 0.0 || rect.height <= 0.0 || series.points.len() < 2 {
        return;
    }

    let values = series
        .points
        .iter()
        .filter_map(|(_, value)| value.is_finite().then_some(*value))
        .collect::<Vec<_>>();
    if values.len() < 2 {
        return;
    }

    let min = values.iter().copied().fold(f64::INFINITY, f64::min);
    let max = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let span = (max - min).max(f64::EPSILON);
    let step = rect.width / (values.len() - 1) as f64;
    let mut path = String::new();
    for (index, value) in values.iter().enumerate() {
        let x = rect.left + index as f64 * step;
        let y = rect.bottom() - ((*value - min) / span).clamp(0.0, 1.0) * rect.height;
        if index == 0 {
            write!(path, "M {x:.2} {y:.2}").unwrap();
        } else {
            write!(path, " L {x:.2} {y:.2}").unwrap();
        }
    }

    write!(
        out,
        r#"<path d="{path}" fill="none" stroke="{color}" stroke-width="1.4" stroke-linejoin="round" stroke-linecap="round"/>"#
    )
    .unwrap();
}

pub(crate) fn render_legend(
    app: &DashboardView<'_>,
    panel: &PanelRuntime,
    left: f64,
    top: f64,
    width: f64,
    out: &mut String,
) {
    let mut x = left;
    let mut y = top + 15.0;
    let text = color_hex(app.theme.text, "#e6e6e6");
    let cursor_values = cursor_values(panel, app);

    for (index, series) in panel
        .data
        .series
        .iter()
        .enumerate()
        .filter(|(_, s)| panel.series_visible(s))
    {
        let color = color_hex(series_color(panel, app.theme, index), "#00ff88");
        let value = cursor_values
            .get(&series.name)
            .copied()
            .or(series.value)
            .map(|value| panel.spec.display.format_value(Some(value)));
        let label = value
            .map(|value| format!("{} ({value})", series.label()))
            .unwrap_or_else(|| series.label().to_string());
        let estimated_width = (label.len() as f64 * 7.0) + 24.0;
        if x + estimated_width > left + width && x > left {
            x = left;
            y += 15.0;
        }
        write!(
            out,
            r#"<rect x="{:.2}" y="{:.2}" width="8" height="8" fill="{color}"/>"#,
            x,
            y - 8.0
        )
        .unwrap();
        write_text(out, x + 13.0, y, &label, &text, "start", SMALL_FONT_SIZE);
        x += estimated_width;
    }
}

pub(crate) fn cursor_values(
    panel: &PanelRuntime,
    app: &DashboardView<'_>,
) -> std::collections::HashMap<String, f64> {
    let mut values = std::collections::HashMap::new();
    let Some(cursor_x) = app.time.cursor_x() else {
        return values;
    };

    for series in &panel.data.series {
        let closest = series.points.iter().min_by(|a, b| {
            let da = (a.0 - cursor_x).abs();
            let db = (b.0 - cursor_x).abs();
            da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
        });
        if let Some((ts, value)) = closest
            && (ts - cursor_x).abs()
                <= QueryIntervals::for_policy(
                    app.time.range(),
                    app.step_policy,
                    app.scrape_interval,
                    None,
                    None,
                )
                .step
                .as_secs_f64()
                    * 2.0
        {
            values.insert(series.name.clone(), *value);
        }
    }
    values
}

pub(crate) fn graph_area_opacity(options: &crate::dashboard::panel::GraphOptions) -> Option<f64> {
    options
        .fill_opacity
        .filter(|value| *value > 0)
        .map(|value| f64::from(value.min(100)) / 100.0)
}

pub(crate) fn graph_area_baseline(y_bounds: [f64; 2]) -> f64 {
    if y_bounds[0] <= 0.0 && y_bounds[1] >= 0.0 {
        0.0
    } else {
        y_bounds[0]
    }
}

pub(crate) fn graph_point_in_range(x: f64, y: f64, x_bounds: [f64; 2]) -> bool {
    x.is_finite() && y.is_finite() && x >= x_bounds[0] && x <= x_bounds[1]
}

pub(crate) fn render_graph_points(
    series: &SeriesView,
    rect: PlotRect,
    y_bounds: [f64; 2],
    x_bounds: [f64; 2],
    color: &str,
    out: &mut String,
) {
    for (x, y) in &series.points {
        if !graph_point_in_range(*x, *y, x_bounds) {
            continue;
        }
        let px = map_x(*x, x_bounds, rect);
        let py = map_y(*y, y_bounds, rect);
        write!(
            out,
            r#"<circle data-role="graph-point" cx="{:.2}" cy="{:.2}" r="2.2" fill="{}" />"#,
            px, py, color
        )
        .unwrap();
    }
}

pub(crate) fn render_graph_bars(
    series: &SeriesView,
    rect: PlotRect,
    y_bounds: [f64; 2],
    x_bounds: [f64; 2],
    color: &str,
    out: &mut String,
) {
    let visible_points: Vec<_> = series
        .points
        .iter()
        .filter(|(x, y)| graph_point_in_range(*x, *y, x_bounds))
        .collect();
    if visible_points.is_empty() {
        return;
    }
    let bar_width = (rect.width / visible_points.len() as f64).max(1.0) * 0.7;
    let baseline = graph_area_baseline(y_bounds);
    let baseline_y = map_y(baseline, y_bounds, rect);

    for (x, y) in visible_points {
        let px = map_x(*x, x_bounds, rect) - bar_width / 2.0;
        let py = map_y(*y, y_bounds, rect).min(baseline_y);
        let height = (baseline_y - map_y(*y, y_bounds, rect)).abs().max(1.0);
        write!(
            out,
            r#"<rect data-role="graph-bar" x="{:.2}" y="{:.2}" width="{:.2}" height="{:.2}" fill="{}" />"#,
            px, py, bar_width, height, color
        )
        .unwrap();
    }
}

pub(crate) fn render_graph_area(
    series: &SeriesView,
    rect: PlotRect,
    y_bounds: [f64; 2],
    x_bounds: [f64; 2],
    color: &str,
    opacity: f64,
    out: &mut String,
) {
    let points: Vec<_> = series
        .points
        .iter()
        .filter(|(x, y)| graph_point_in_range(*x, *y, x_bounds))
        .collect();
    if points.len() < 2 {
        return;
    }

    let baseline = graph_area_baseline(y_bounds);
    let baseline_y = map_y(baseline, y_bounds, rect);
    let first_x = map_x(points[0].0, x_bounds, rect);
    let last_x = map_x(points[points.len() - 1].0, x_bounds, rect);

    let mut path = format!("M {:.2} {:.2}", first_x, baseline_y);
    for (x, y) in points {
        path.push_str(&format!(
            " L {:.2} {:.2}",
            map_x(*x, x_bounds, rect),
            map_y(*y, y_bounds, rect)
        ));
    }
    path.push_str(&format!(" L {:.2} {:.2} Z", last_x, baseline_y));

    write!(
        out,
        r#"<path data-role="graph-area" d="{}" fill="{}" fill-opacity="{:.2}" stroke="none" />"#,
        path, color, opacity
    )
    .unwrap();
}

pub(crate) fn series_path(
    series: &SeriesView,
    x_bounds: [f64; 2],
    y_bounds: [f64; 2],
    plot: PlotRect,
) -> Option<String> {
    let mut path = String::new();
    let mut started = false;

    for &(x_value, y_value) in &series.points {
        if !x_value.is_finite()
            || !y_value.is_finite()
            || x_value < x_bounds[0]
            || x_value > x_bounds[1]
        {
            continue;
        }
        let x = map_x(x_value, x_bounds, plot);
        let y = map_y(y_value, y_bounds, plot);
        if started {
            write!(path, " L {x:.2} {y:.2}").unwrap();
        } else {
            write!(path, "M {x:.2} {y:.2}").unwrap();
            started = true;
        }
    }

    started.then_some(path)
}

pub(crate) fn threshold_lines(
    panel: &PanelRuntime,
    app: &DashboardView<'_>,
) -> Vec<(f64, Color, bool)> {
    let Some(thresholds) = &panel.spec.thresholds else {
        return Vec::new();
    };
    thresholds
        .steps
        .iter()
        .filter_map(|step| {
            let value = step.value?;
            let value = match thresholds.mode {
                ThresholdMode::Absolute => value,
                ThresholdMode::Percentage => {
                    let min = panel.spec.min.unwrap_or(0.0);
                    let max = panel.spec.max.unwrap_or(100.0);
                    min + (value / 100.0) * (max - min)
                }
            };
            let dashed = app.threshold_marker.starts_with("dashed")
                || thresholds.style.as_deref() == Some("dashed");
            Some((value, step.color, dashed))
        })
        .collect()
}

pub(crate) fn series_color(panel: &PanelRuntime, theme: &Theme, index: usize) -> Color {
    if panel.data.series.len() > theme.palette.len() {
        ui::get_hash_color(&panel.data.series[index].name)
    } else {
        theme.palette[index % theme.palette.len()]
    }
}
