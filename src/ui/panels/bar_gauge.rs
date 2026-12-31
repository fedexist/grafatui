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
    widgets::{Bar, BarChart, BarGroup, Block, Borders, Paragraph},
};

pub(super) fn render_bar_gauge(
    frame: &mut Frame,
    area: Rect,
    p: &PanelRuntime,
    app: &DashboardView<'_>,
) {
    let theme = app.theme;

    let mut max_label_len = 3;

    let scale = 1000.0;

    let mut valid_series = p.bar_gauge_series();

    // Truncate based on area width
    let max_bars = (area.width / 4).saturating_sub(1).max(1) as usize;
    valid_series.truncate(max_bars);

    let mut bars = Vec::with_capacity(valid_series.len());

    let mut missing_labels = Vec::new();
    for (index, s) in valid_series.into_iter().enumerate() {
        let v = s.finite_value();
        let text_value = p.spec.display.format_value(s.value);
        if v.is_none() {
            missing_labels.push((index, text_value.clone()));
        }
        max_label_len = max_label_len.max(s.label().len()).max(text_value.len());
        let color = v
            .and_then(|v| p.get_color_for_value(v))
            .unwrap_or(theme.palette[0]);
        let bar = Bar::default()
            .value((v.unwrap_or_default() * scale) as u64)
            .text_value(text_value)
            .label(Line::from(s.label()))
            .style(Style::default().fg(color))
            .value_style(Style::default().fg(theme.text).bg(color));
        bars.push(bar);
    }

    if bars.is_empty() {
        let para = Paragraph::new("No data").style(Style::default().fg(theme.text));
        frame.render_widget(para, area);
        return;
    }

    let bar_width = (area.width / bars.len() as u16)
        .saturating_sub(1)
        .min(max_label_len as u16)
        .max(3);

    let bar_group = BarGroup::default().bars(&bars);

    let bar_chart = BarChart::default()
        .block(Block::default().borders(Borders::NONE))
        .data(bar_group)
        .bar_width(bar_width)
        .bar_gap(1);

    frame.render_widget(bar_chart, area);

    // Ratatui omits text on zero-height bars. Keep the track empty and draw
    // the mapped value above the series name.
    if area.height >= 2 {
        for (index, text) in missing_labels {
            let x = area.x + index as u16 * (bar_width + 1);
            let rect = Rect::new(x, area.bottom() - 2, bar_width, 1).intersection(area);
            frame.render_widget(Paragraph::new(text).centered().fg(theme.text), rect);
        }
    }
}
