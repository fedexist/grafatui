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

use crate::app::{DashboardView, PanelRuntime};
use ratatui::{
    prelude::*,
    widgets::{Block, Borders, Gauge},
};

pub(super) fn render_gauge(
    frame: &mut Frame,
    area: Rect,
    p: &PanelRuntime,
    app: &DashboardView<'_>,
) {
    let theme = app.theme;

    let series = p.gauge_series();
    let value = series.and_then(|s| s.finite_value());
    let label = match series {
        Some(s) => format!("{} ({})", p.spec.display.format_value(s.value), s.label()),
        None => "No data".to_owned(),
    };

    let min = p.spec.min.unwrap_or(0.0);
    let max = p
        .spec
        .max
        .unwrap_or_else(|| value.filter(|v| *v > 100.0).map_or(100.0, |v| v * 1.2));
    let style = match value {
        Some(v) => Style::default()
            .fg(p.get_color_for_value(v).unwrap_or(theme.palette[0]))
            .bg(Color::DarkGray),
        None => Style::default().fg(theme.text).bg(theme.background),
    };
    let ratio = value
        .filter(|_| max > min)
        .map_or(0.0, |v| ((v - min) / (max - min)).clamp(0.0, 1.0));

    let gauge = Gauge::default()
        .block(Block::default().borders(Borders::NONE))
        .gauge_style(style)
        .ratio(ratio)
        .label(label);

    frame.render_widget(gauge, area);
}
