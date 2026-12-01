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

//! Low-level SVG primitives: geometry, text, colors, escaping, and ticks.

use super::{CELL_HEIGHT, CELL_WIDTH};
use ratatui::layout::Rect;
use ratatui::style::Color;
use std::fmt::Write as _;

#[derive(Clone, Copy)]
pub(crate) struct PlotRect {
    pub(crate) left: f64,
    pub(crate) top: f64,
    pub(crate) width: f64,
    pub(crate) height: f64,
}

pub(crate) struct LineStyle<'a> {
    pub(crate) color: &'a str,
    pub(crate) dash: Option<&'a str>,
    pub(crate) width: f64,
}

impl PlotRect {
    pub(crate) fn right(self) -> f64 {
        self.left + self.width
    }

    pub(crate) fn bottom(self) -> f64 {
        self.top + self.height
    }
}
pub(crate) fn draw_line(
    out: &mut String,
    start: (f64, f64),
    end: (f64, f64),
    style: LineStyle<'_>,
) {
    let (x1, y1) = start;
    let (x2, y2) = end;
    write!(
        out,
        r#"<line x1="{x1:.2}" y1="{y1:.2}" x2="{x2:.2}" y2="{y2:.2}" stroke="{}" stroke-width="{:.2}""#,
        style.color,
        style.width
    )
    .unwrap();
    if let Some(dash) = style.dash {
        write!(out, r#" stroke-dasharray="{dash}""#).unwrap();
    }
    out.push_str("/>");
}

pub(crate) fn write_text(
    out: &mut String,
    x: f64,
    y: f64,
    text: &str,
    color: &str,
    anchor: &str,
    size: f64,
) {
    write!(
        out,
        r#"<text x="{x:.2}" y="{y:.2}" fill="{color}" font-size="{size:.1}" text-anchor="{anchor}">{}</text>"#,
        escape_xml(text)
    )
    .unwrap();
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn write_styled_text(
    out: &mut String,
    x: f64,
    y: f64,
    text: &str,
    color: &str,
    anchor: &str,
    size: f64,
    bold: bool,
) {
    let weight = if bold { r#" font-weight="bold""# } else { "" };
    write!(
        out,
        r#"<text x="{x:.2}" y="{y:.2}" fill="{color}" font-size="{size:.1}" text-anchor="{anchor}"{weight}>{}</text>"#,
        escape_xml(text)
    )
    .unwrap();
}

pub(crate) fn write_rect(
    out: &mut String,
    rect: PlotRect,
    fill: &str,
    stroke: &str,
    stroke_width: f64,
) {
    write!(
        out,
        r#"<rect x="{:.2}" y="{:.2}" width="{:.2}" height="{:.2}" fill="{fill}" stroke="{stroke}" stroke-width="{stroke_width:.2}"/>"#,
        rect.left, rect.top, rect.width, rect.height
    )
    .unwrap();
}

pub(crate) fn scaled_rect(rect: Rect) -> PlotRect {
    PlotRect {
        left: f64::from(rect.x) * CELL_WIDTH,
        top: f64::from(rect.y) * CELL_HEIGHT,
        width: f64::from(rect.width) * CELL_WIDTH,
        height: f64::from(rect.height) * CELL_HEIGHT,
    }
}

pub(crate) fn map_x(value: f64, bounds: [f64; 2], plot: PlotRect) -> f64 {
    let span = (bounds[1] - bounds[0]).max(f64::EPSILON);
    plot.left + ((value - bounds[0]) / span).clamp(0.0, 1.0) * plot.width
}

pub(crate) fn map_y(value: f64, bounds: [f64; 2], plot: PlotRect) -> f64 {
    let span = (bounds[1] - bounds[0]).max(f64::EPSILON);
    plot.bottom() - ((value - bounds[0]) / span).clamp(0.0, 1.0) * plot.height
}

pub(crate) fn value_ticks(min: f64, max: f64) -> Vec<f64> {
    if !min.is_finite() || !max.is_finite() || max <= min {
        return Vec::new();
    }

    let step = nice_step((max - min) / 3.0);
    let mut tick = (min / step).ceil() * step;
    let mut ticks = Vec::new();

    while tick < max {
        if tick > min {
            ticks.push(tick);
        }
        tick += step;
    }
    ticks
}

pub(crate) fn nice_step(raw: f64) -> f64 {
    let exponent = raw.abs().log10().floor();
    let base = 10f64.powf(exponent);
    let fraction = raw / base;
    let nice = if fraction <= 1.0 {
        1.0
    } else if fraction <= 2.0 {
        2.0
    } else if fraction <= 5.0 {
        5.0
    } else {
        10.0
    };
    nice * base
}

pub(crate) fn time_ticks(start: f64, end: f64) -> Vec<f64> {
    if !start.is_finite() || !end.is_finite() || end <= start {
        return Vec::new();
    }

    let range = end - start;
    let step = if range <= 10.0 * 60.0 {
        60.0
    } else if range <= 90.0 * 60.0 {
        30.0 * 60.0
    } else if range <= 6.0 * 3600.0 {
        3600.0
    } else if range <= 24.0 * 3600.0 {
        6.0 * 3600.0
    } else {
        24.0 * 3600.0
    };

    let mut tick = (start / step).ceil() * step;
    let mut ticks = Vec::new();
    while tick < end {
        if tick > start {
            ticks.push(tick);
        }
        tick += step;
    }
    ticks
}

pub(crate) fn color_hex(color: Color, reset: &str) -> String {
    match color {
        Color::Reset => reset.to_string(),
        Color::Black => "#000000".to_string(),
        Color::Red => "#cc3333".to_string(),
        Color::Green => "#33cc66".to_string(),
        Color::Yellow => "#d6c343".to_string(),
        Color::Blue => "#4f83ff".to_string(),
        Color::Magenta => "#cc66cc".to_string(),
        Color::Cyan => "#33c8cc".to_string(),
        Color::Gray => "#a0a0a0".to_string(),
        Color::DarkGray => "#666666".to_string(),
        Color::LightRed => "#ff6666".to_string(),
        Color::LightGreen => "#66ff99".to_string(),
        Color::LightYellow => "#fff06a".to_string(),
        Color::LightBlue => "#7aa2ff".to_string(),
        Color::LightMagenta => "#ff8cff".to_string(),
        Color::LightCyan => "#66ffff".to_string(),
        Color::White => "#f5f5f5".to_string(),
        Color::Rgb(r, g, b) => format!("#{r:02x}{g:02x}{b:02x}"),
        Color::Indexed(value) => indexed_color_hex(value).to_string(),
    }
}

pub(crate) fn indexed_color_hex(value: u8) -> &'static str {
    const ANSI: [&str; 16] = [
        "#000000", "#cc3333", "#33cc66", "#d6c343", "#4f83ff", "#cc66cc", "#33c8cc", "#d0d0d0",
        "#666666", "#ff6666", "#66ff99", "#fff06a", "#7aa2ff", "#ff8cff", "#66ffff", "#f5f5f5",
    ];
    ANSI.get(value as usize).copied().unwrap_or("#a0a0a0")
}

pub(crate) fn escape_xml(input: &str) -> String {
    let mut escaped = String::with_capacity(input.len());
    for character in input.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&apos;"),
            character if is_valid_xml_1_0_character(character) => escaped.push(character),
            _ => escaped.push(char::REPLACEMENT_CHARACTER),
        }
    }
    escaped
}

pub(crate) fn is_valid_xml_1_0_character(character: char) -> bool {
    matches!(
        character,
        '\u{9}'
            | '\u{a}'
            | '\u{d}'
            | '\u{20}'..='\u{d7ff}'
            | '\u{e000}'..='\u{fffd}'
            | '\u{10000}'..='\u{10ffff}'
    )
}
