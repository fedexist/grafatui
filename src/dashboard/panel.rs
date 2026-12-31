use ratatui::style::Color;

/// Visualization types supported by Grafatui.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum PanelType {
    Graph,
    Gauge,
    BarGauge,
    Table,
    Stat,
    Heatmap,
    Unknown,
}

/// Renderer-specific options carried by a generic panel.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) enum PanelOptions {
    #[default]
    None,
    Graph(GraphOptions),
    Summary(SummaryCalc),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum SummaryCalc {
    Last,
    LastNotNull,
    Min,
    Max,
    Mean,
    Sum,
}

/// Graph/timeseries rendering options imported from Grafana.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct GraphOptions {
    pub(crate) draw_style: GraphDrawStyle,
    pub(crate) show_points: GraphPointMode,
    pub(crate) fill_opacity: Option<u8>,
    pub(crate) axis_placement: GraphAxisPlacement,
    pub(crate) line_interpolation: Option<String>,
    pub(crate) stacking: GraphStackingMode,
}

impl Default for GraphOptions {
    fn default() -> Self {
        Self {
            draw_style: GraphDrawStyle::Line,
            show_points: GraphPointMode::Auto,
            fill_opacity: None,
            axis_placement: GraphAxisPlacement::Visible,
            line_interpolation: None,
            stacking: GraphStackingMode::Off,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum GraphDrawStyle {
    Line,
    Points,
    Bars,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum GraphPointMode {
    Auto,
    Always,
    Never,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum GraphAxisPlacement {
    Visible,
    Hidden,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum GraphStackingMode {
    Off,
    Normal,
    Percent,
}

/// Prometheus endpoint mode for a target query.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum QueryMode {
    Range,
    Instant,
}

/// Grafana query options that set how finely a panel's range queries sample.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct QueryResolution {
    /// Panel min interval (Grafana `interval`), which may reference a variable.
    pub(crate) min_interval: Option<String>,
    /// Panel `maxDataPoints`.
    pub(crate) max_data_points: Option<u32>,
    /// Per-target min step (`targets[].interval`). Parallel to exprs.
    pub(crate) target_min_intervals: Vec<Option<String>>,
}

/// Grid positioning unit (Grafana style).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct GridUnit {
    pub(crate) x: i32,
    pub(crate) y: i32,
    pub(crate) w: i32,
    pub(crate) h: i32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum ThresholdMode {
    Absolute,
    Percentage,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ThresholdStep {
    pub(crate) value: Option<f64>,
    pub(crate) color: Color,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Thresholds {
    pub(crate) mode: ThresholdMode,
    pub(crate) steps: Vec<ThresholdStep>,
    pub(crate) style: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum MappingMatch {
    Range(std::ops::RangeInclusive<f64>),
    Null,
    NaN,
    NullAndNaN,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ValueMapping {
    pub(crate) matcher: MappingMatch,
    pub(crate) text: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct DisplayFormat {
    pub(crate) unit: Option<String>,
    pub(crate) decimals: Option<usize>,
    pub(crate) no_value: Option<String>,
    pub(crate) value_mappings: Vec<ValueMapping>,
}

impl DisplayFormat {
    pub(crate) fn mapped_text(&self, value: Option<f64>) -> Option<&str> {
        self.value_mappings
            .iter()
            .find(|mapping| match &mapping.matcher {
                MappingMatch::Range(range) => value.is_some_and(|v| range.contains(&v)),
                MappingMatch::Null => value.is_none(),
                MappingMatch::NaN => value.is_some_and(f64::is_nan),
                MappingMatch::NullAndNaN => value.is_none_or(f64::is_nan),
            })
            .map(|mapping| mapping.text.as_str())
    }

    pub(crate) fn format_value(&self, value: Option<f64>) -> String {
        if let Some(text) = self.mapped_text(value) {
            return text.to_owned();
        }
        match value {
            Some(v) if v.is_nan() => "NaN".to_owned(),
            Some(v) => self.format_number(v),
            None => self.no_value.clone().unwrap_or_else(|| "-".to_owned()),
        }
    }

    /// Legends omit missing values unless the dashboard maps them explicitly.
    pub(crate) fn legend_value(&self, value: Option<f64>) -> Option<String> {
        match value {
            Some(_) => Some(self.format_value(value)),
            None => self.mapped_text(None).map(str::to_owned),
        }
    }

    pub(crate) fn format_number(&self, value: f64) -> String {
        let unit = self.unit.as_deref().unwrap_or_default().trim();
        if let Some(data) = format_data(value, self.decimals, unit) {
            return data;
        }
        match unit.to_ascii_lowercase().as_str() {
            "ns" => format_suffix(value, self.decimals, "ns"),
            "µs" | "us" => format_suffix(value, self.decimals, "µs"),
            "s" | "seconds" => format_duration_seconds(value, self.decimals),
            "ms" => format_suffix(value, self.decimals, "ms"),
            "percent" => format_suffix(value, self.decimals, "%"),
            // Grafana's percentunit stores ratios as 0.0-1.0, so scale to the
            // user-facing percent text dashboards expect.
            "percentunit" => format_suffix(value * 100.0, self.decimals, "%"),
            "ops" => format_rate(value, self.decimals, " ops/s"),
            "reqps" | "rps" => format_rate(value, self.decimals, " req/s"),
            _ => format_si_with_decimals(value, self.decimals),
        }
    }
}

fn format_si_with_decimals(val: f64, decimals: Option<usize>) -> String {
    let abs = val.abs();
    let decimals = decimals.unwrap_or(2);
    if abs >= 1e9 {
        format!("{:.*}G", decimals, val / 1e9)
    } else if abs >= 1e6 {
        format!("{:.*}M", decimals, val / 1e6)
    } else if abs >= 1e3 {
        format!("{:.*}k", decimals, val / 1e3)
    } else {
        format!("{:.*}", decimals, val)
    }
}

fn format_suffix(value: f64, decimals: Option<usize>, suffix: &str) -> String {
    format!("{:.*}{suffix}", decimals.unwrap_or(2), value)
}

fn format_rate(value: f64, decimals: Option<usize>, suffix: &str) -> String {
    format!("{}{suffix}", format_si_with_decimals(value, decimals))
}

// Grafana unit IDs are case-sensitive: Bps is bytes, bps is bits.
fn format_data(mut value: f64, decimals: Option<usize>, unit: &str) -> Option<String> {
    let (binary, mut index, suffix) = match unit {
        "bytes" => (true, 0, "B"),
        "bits" => (true, 0, "b"),
        "decbytes" => (false, 0, "B"),
        "decbits" => (false, 0, "b"),
        "kbytes" | "deckbytes" => (unit == "kbytes", 1, "B"),
        "mbytes" | "decmbytes" => (unit == "mbytes", 2, "B"),
        "gbytes" | "decgbytes" => (unit == "gbytes", 3, "B"),
        "tbytes" | "dectbytes" => (unit == "tbytes", 4, "B"),
        "binBps" => (true, 0, "B/s"),
        "binbps" => (true, 0, "b/s"),
        "Bps" | "bytes/sec" | "bytes/s" => (false, 0, "B/s"),
        "bps" => (false, 0, "b/s"),
        _ => return None,
    };
    let (base, prefixes) = if binary {
        (1024., ["", "Ki", "Mi", "Gi", "Ti", "Pi", "Ei"])
    } else {
        (1000., ["", "k", "M", "G", "T", "P", "E"])
    };
    while value.abs() >= base && index + 1 < prefixes.len() {
        value /= base;
        index += 1;
    }
    Some(format!(
        "{:.*}{}{suffix}",
        decimals.unwrap_or(2),
        value,
        prefixes[index]
    ))
}

fn format_duration_seconds(value: f64, decimals: Option<usize>) -> String {
    let abs = value.abs();
    if abs >= 86_400.0 {
        format_suffix(value / 86_400.0, decimals, "d")
    } else if abs >= 3_600.0 {
        format_suffix(value / 3_600.0, decimals, "h")
    } else if abs >= 60.0 {
        format_suffix(value / 60.0, decimals, "m")
    } else {
        format_suffix(value, decimals, "s")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_display_format_uses_si_for_missing_and_unknown_units() {
        let default = DisplayFormat::default();
        assert_eq!(default.format_number(1_500.0), "1.50k");

        let unknown = DisplayFormat {
            unit: Some("widgets".to_string()),
            decimals: None,
            no_value: None,
            value_mappings: vec![],
        };
        assert_eq!(unknown.format_number(1_500.0), "1.50k");
    }

    #[test]
    fn test_display_format_scales_bytes_and_bits() {
        let bytes = DisplayFormat {
            unit: Some("bytes".to_string()),
            decimals: None,
            no_value: None,
            value_mappings: vec![],
        };
        assert_eq!(bytes.format_number(1_536.0), "1.50KiB");

        let bits = DisplayFormat {
            unit: Some("bits".to_string()),
            decimals: Some(1),
            no_value: None,
            value_mappings: vec![],
        };
        assert_eq!(bits.format_number(1_536.0), "1.5Kib");
    }

    #[test]
    fn grafana_data_units_preserve_case_and_scale() {
        for (unit, input, expected) in [
            ("Bps", 1000., "1.0kB/s"),
            ("bps", 1000., "1.0kb/s"),
            ("binBps", 1024., "1.0KiB/s"),
            ("binbps", -1024., "-1.0Kib/s"),
            ("bytes", 1000., "1000.0B"),
            ("decbytes", 1000., "1.0kB"),
            ("decbits", 1e6, "1.0Mb"),
            ("mbytes", 2., "2.0MiB"),
            ("mbytes", 1024., "1.0GiB"),
            ("decmbytes", 1000., "1.0GB"),
            ("µs", 20., "20.0µs"),
            ("ns", 10., "10.0ns"),
        ] {
            let display = DisplayFormat {
                unit: Some(unit.into()),
                decimals: Some(1),
                ..Default::default()
            };
            assert_eq!(display.format_number(input), expected, "{unit}");
        }
    }

    #[test]
    fn test_display_format_percent_and_percentunit() {
        let percent = DisplayFormat {
            unit: Some("percent".to_string()),
            decimals: Some(1),
            no_value: None,
            value_mappings: vec![],
        };
        assert_eq!(percent.format_number(42.42), "42.4%");

        let percent_unit = DisplayFormat {
            unit: Some("percentunit".to_string()),
            decimals: Some(0),
            no_value: None,
            value_mappings: vec![],
        };
        assert_eq!(percent_unit.format_number(0.4242), "42%");
    }

    #[test]
    fn test_display_format_decimals_no_value_and_rates() {
        let rate = DisplayFormat {
            unit: Some("reqps".to_string()),
            decimals: Some(0),
            no_value: Some("n/a".to_string()),
            value_mappings: vec![],
        };
        assert_eq!(rate.format_number(1234.56), "1k req/s");
        assert_eq!(rate.format_value(None), "n/a");

        let default = DisplayFormat::default();
        assert_eq!(default.format_value(None), "-");
    }
}
