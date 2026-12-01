//! Grafana source adapter.
//!
//! Reads Classic and V2 dashboard documents in JSON or YAML, reports
//! source-path diagnostics, and converts them into a normalized
//! `dashboard::DashboardSpec`. The adapter owns source parsing only; dashboard
//! definitions live in `crate::dashboard` and no application, UI, export, or
//! runtime state crosses this boundary.

mod classic;
mod diagnostics;
mod document;
mod import;
mod model;
mod result;
mod v2;

#[cfg(test)]
mod tests;

pub(crate) use diagnostics::variable_diagnostics;
pub(crate) use document::load_grafana_dashboard;
pub(crate) use result::{ImportDiagnostic, ImportedDashboard};

/// Parses a Grafana color name or `#rrggbb` value into a terminal color.
pub(crate) fn parse_grafana_color(c: &str) -> ratatui::style::Color {
    use ratatui::style::Color;

    if c.starts_with('#') && c.len() >= 7 {
        let r = u8::from_str_radix(&c[1..3], 16).unwrap_or(0);
        let g = u8::from_str_radix(&c[3..5], 16).unwrap_or(0);
        let b = u8::from_str_radix(&c[5..7], 16).unwrap_or(0);
        return Color::Rgb(r, g, b);
    }

    match c.to_lowercase().as_str() {
        "green" | "dark-green" => Color::Green,
        "super-light-green" | "light-green" => Color::LightGreen,
        "yellow" | "dark-yellow" => Color::Yellow,
        "super-light-yellow" | "light-yellow" => Color::LightYellow,
        "red" | "dark-red" => Color::Red,
        "super-light-red" | "light-red" => Color::LightRed,
        "blue" | "dark-blue" => Color::Blue,
        "super-light-blue" | "light-blue" => Color::LightBlue,
        "purple" | "dark-purple" => Color::Magenta,
        "super-light-purple" | "light-purple" => Color::LightMagenta,
        "orange" | "dark-orange" => Color::Rgb(255, 165, 0),
        "light-orange" => Color::Rgb(255, 200, 100),
        "cyan" => Color::Cyan,
        "gray" | "grey" => Color::Gray,
        "dark-gray" | "dark-grey" => Color::DarkGray,
        "white" => Color::White,
        "black" => Color::Black,
        _ => Color::Reset,
    }
}
