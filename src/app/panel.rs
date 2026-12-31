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

//! Runtime panel state: the immutable [`crate::dashboard::PanelSpec`] plus the
//! data fetched for it and the presentation preferences applied on top.

use crate::app::query::template::substitute_variables;
use crate::app::query::{QueryIntervals, StepPolicy};
use crate::dashboard::PanelId;
use crate::dashboard::PanelSpec;
use crate::dashboard::panel::{
    GraphOptions, PanelOptions, PanelType, QueryMode, SummaryCalc, ThresholdMode,
};
use ratatui::style::Color;
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

/// Fetched query results and their diagnostics for one panel.
#[derive(Debug, Clone, Default)]
pub(crate) struct PanelData {
    /// Current time-series data for this panel.
    pub(crate) series: Vec<SeriesView>,
    /// Last error message, if any.
    pub(crate) last_error: Option<String>,
    /// Freshness and Prometheus diagnostics for the displayed data.
    pub(crate) notices: DataNotices,
    /// Last query URL used (for debugging).
    pub(crate) last_url: Option<String>,
    /// Total number of samples in the current view.
    pub(crate) last_samples: usize,
}

/// Presentation preferences that are not part of the panel definition.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct PanelViewState {
    /// Y-axis scaling mode.
    pub(crate) y_axis_mode: YAxisMode,
    /// Series explicitly hidden by the user. Identity is the query index plus
    /// the stable series name, so visibility follows data refresh and order.
    hidden_series: HashSet<SeriesIdentity>,
}

/// Stable identity of one series inside a panel.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct SeriesIdentity {
    pub(crate) query_index: usize,
    pub(crate) name: String,
}

impl SeriesIdentity {
    pub(crate) fn of(series: &SeriesView) -> Self {
        Self {
            query_index: series.query_index,
            name: series.name.clone(),
        }
    }
}

impl PanelViewState {
    pub(crate) fn series_visible(&self, series: &SeriesView) -> bool {
        !self.hidden_series.contains(&SeriesIdentity::of(series))
    }

    pub(crate) fn set_series_visible(&mut self, query_index: usize, name: &str, visible: bool) {
        let identity = SeriesIdentity {
            query_index,
            name: name.to_string(),
        };
        if visible {
            self.hidden_series.remove(&identity);
        } else {
            self.hidden_series.insert(identity);
        }
    }

    pub(crate) fn show_all_series(&mut self) {
        self.hidden_series.clear();
    }

    pub(crate) fn toggle_y_axis_mode(&mut self) {
        self.y_axis_mode = match self.y_axis_mode {
            YAxisMode::Auto => YAxisMode::ZeroBased,
            YAxisMode::ZeroBased => YAxisMode::Auto,
        };
    }

    /// Drops visibility entries for series the panel no longer carries.
    pub(crate) fn retain_series<'a>(&mut self, series: impl IntoIterator<Item = &'a SeriesView>) {
        let present = series
            .into_iter()
            .map(SeriesIdentity::of)
            .collect::<HashSet<_>>();
        self.hidden_series
            .retain(|identity| present.contains(identity));
    }
}

/// A runtime panel: its stable identity, definition, fetched data, and view preferences.
///
/// The definition is shared with the dashboard document through `Arc`, so the
/// runtime never holds an independent copy.
#[derive(Debug, Clone)]
pub(crate) struct PanelRuntime {
    /// Stable identity of this materialized panel instance.
    pub(crate) id: PanelId,
    /// Immutable panel definition shared with the dashboard document.
    pub(crate) spec: Arc<PanelSpec>,
    /// Data owned by the most recent fetch.
    pub(crate) data: PanelData,
    /// View preferences owned by this runtime.
    pub(crate) view: PanelViewState,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct DataNotices {
    /// Queries whose previous series remain because their latest fetch failed.
    pub(crate) stale_queries: usize,
    /// Warnings and infos returned with the latest successful query results.
    pub(crate) warnings: Vec<String>,
}

impl PanelRuntime {
    /// Materializes runtime panel state from its stable identity and definition.
    pub(crate) fn from_spec(id: PanelId, spec: Arc<PanelSpec>) -> Self {
        Self {
            id,
            spec,
            data: PanelData::default(),
            view: PanelViewState::default(),
        }
    }

    pub(crate) fn series_visible(&self, series: &SeriesView) -> bool {
        self.view.series_visible(series)
    }

    /// Prefer a usable measurement, retaining a label when every sample is missing.
    pub(crate) fn gauge_series(&self) -> Option<&SeriesView> {
        self.data
            .series
            .iter()
            .filter(|s| self.series_visible(s))
            .min_by_key(|s| s.finite_value().is_none())
    }

    /// Keep mapped missing values after the numeric bars, in source order.
    pub(crate) fn bar_gauge_series(&self) -> Vec<&SeriesView> {
        let show_null = self.spec.display.mapped_text(None).is_some();
        let mut series: Vec<_> = self
            .data
            .series
            .iter()
            .filter(|s| self.series_visible(s))
            .filter(|s| s.value.is_some() || show_null)
            .collect();
        series.sort_by(|a, b| {
            b.finite_value()
                .partial_cmp(&a.finite_value())
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        series
    }

    /// Identity of the scrollable body currently rendered for this panel.
    pub(crate) fn body_identity(&self) -> super::panel_scroll::PanelBodyIdentity {
        use super::panel_scroll::PanelBodyIdentity;
        if self.data.series.is_empty() {
            self.data
                .last_error
                .clone()
                .map_or(PanelBodyIdentity::Table, PanelBodyIdentity::Error)
        } else {
            PanelBodyIdentity::Table
        }
    }

    pub(crate) fn toggle_y_axis_mode(&mut self) {
        self.view.toggle_y_axis_mode();
    }

    #[cfg(test)]
    pub(crate) fn series_visible_at(&self, index: usize) -> bool {
        self.data
            .series
            .get(index)
            .is_some_and(|series| self.view.series_visible(series))
    }

    #[cfg(test)]
    pub(crate) fn series_visibility(&self) -> Vec<bool> {
        self.data
            .series
            .iter()
            .map(|series| self.view.series_visible(series))
            .collect()
    }

    /// Sets visibility for the series at display position `index`.
    #[cfg(test)]
    pub(crate) fn set_series_visible(&mut self, index: usize, visible: bool) {
        let Some(series) = self.data.series.get(index) else {
            return;
        };
        let (query_index, name) = (series.query_index, series.name.clone());
        self.view.set_series_visible(query_index, &name, visible);
    }

    /// Mutable access to a definition that is shared with the dashboard document.
    pub(crate) fn spec_mut(&mut self) -> &mut PanelSpec {
        Arc::make_mut(&mut self.spec)
    }

    pub(crate) fn graph_options(&self) -> GraphOptions {
        match &self.spec.options {
            PanelOptions::Graph(options) => options.clone(),
            PanelOptions::None | PanelOptions::Summary(_) => GraphOptions::default(),
        }
    }

    pub(crate) fn query_mode(&self, index: usize) -> QueryMode {
        self.spec
            .query_modes
            .get(index)
            .copied()
            .unwrap_or(QueryMode::Range)
    }

    /// Step and rate interval for the expression at `index`. A target's min
    /// interval takes precedence over the panel's, and either replaces both the
    /// dashboard minimum step and the scrape interval, as in Grafana.
    pub(crate) fn query_intervals(
        &self,
        index: usize,
        range: Duration,
        step_policy: StepPolicy,
        scrape_interval: Duration,
        vars: &HashMap<String, String>,
    ) -> QueryIntervals {
        let parse = |text: &str| {
            let text = substitute_variables(text, |name| {
                vars.get(name).map(|value| Cow::Borrowed(value.as_str()))
            });
            parse_min_interval(&text)
        };
        let resolution = &self.spec.resolution;
        let min_interval = resolution
            .target_min_intervals
            .get(index)
            .and_then(Option::as_deref)
            .and_then(parse)
            .or_else(|| resolution.min_interval.as_deref().and_then(parse));
        QueryIntervals::for_policy(
            range,
            step_policy,
            scrape_interval,
            min_interval,
            resolution.max_data_points,
        )
    }

    pub(crate) fn get_color_for_value(&self, val: f64) -> Option<Color> {
        if !val.is_finite() {
            return None;
        }
        let thresholds = self.spec.thresholds.as_ref()?;

        let mut matched_color = None;

        match thresholds.mode {
            ThresholdMode::Absolute => {
                for step in &thresholds.steps {
                    if let Some(step_val) = step.value {
                        if val >= step_val {
                            matched_color = Some(step.color);
                        }
                    } else {
                        // Null value represents the base step (lowest possible)
                        if matched_color.is_none() {
                            matched_color = Some(step.color);
                        }
                    }
                }
            }
            ThresholdMode::Percentage => {
                let min = self.spec.min.unwrap_or(0.0);
                let max = self.spec.max.unwrap_or(100.0);
                let range = max - min;

                let pct = if range > 0.0 {
                    (val - min) / range * 100.0
                } else {
                    0.0
                };

                for step in &thresholds.steps {
                    if let Some(step_val) = step.value {
                        if pct >= step_val {
                            matched_color = Some(step.color);
                        }
                    } else {
                        if matched_color.is_none() {
                            matched_color = Some(step.color);
                        }
                    }
                }
            }
        }
        matched_color
    }
}

/// Parses a Grafana min interval such as `30s`, `1m`, or `>10s`.
fn parse_min_interval(text: &str) -> Option<Duration> {
    let text = text.trim();
    let text = text.strip_prefix('>').unwrap_or(text).trim();
    if text.is_empty() {
        return None;
    }
    humantime::parse_duration(text)
        .ok()
        .filter(|interval| !interval.is_zero())
}

pub(crate) fn reduce_values(values: &[(f64, String)], calc: SummaryCalc) -> Option<f64> {
    let finite = |value: &str| {
        value
            .parse::<f64>()
            .ok()
            .filter(|number| number.is_finite())
    };
    match calc {
        // Last preserves NaN for display mappings. Aggregates use finite samples only.
        SummaryCalc::Last => values
            .last()?
            .1
            .parse::<f64>()
            .ok()
            .filter(|v| !v.is_infinite()),
        SummaryCalc::LastNotNull => values.iter().rev().find_map(|(_, value)| finite(value)),
        SummaryCalc::Min => values
            .iter()
            .filter_map(|(_, value)| finite(value))
            .reduce(f64::min),
        SummaryCalc::Max => values
            .iter()
            .filter_map(|(_, value)| finite(value))
            .reduce(f64::max),
        SummaryCalc::Mean | SummaryCalc::Sum => {
            let (sum, count) = values
                .iter()
                .filter_map(|(_, value)| finite(value))
                .fold((0.0, 0usize), |(sum, count), value| {
                    (sum + value, count + 1)
                });
            if count == 0 {
                None
            } else {
                let result = if calc == SummaryCalc::Mean {
                    sum / count as f64
                } else {
                    sum
                };
                result.is_finite().then_some(result)
            }
        }
    }
}

/// Modes for Y-axis scaling.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum YAxisMode {
    /// Auto-scale based on min/max of data.
    #[default]
    Auto,
    /// Always include zero.
    ZeroBased,
}

/// Represents a single time-series line in a chart.
#[derive(Debug, Clone)]
pub(crate) struct SeriesView {
    /// Index of the panel query that produced this series.
    pub(crate) query_index: usize,
    /// Stable name of the series (used for coloring).
    pub(crate) name: String,
    /// Optional presentation-only name imported from Grafana.
    pub(crate) display_name: Option<String>,
    /// Latest value of the series (used for display).
    pub(crate) value: Option<f64>,
    /// Data points (timestamp, value).
    pub(crate) points: Vec<(f64, f64)>,
}

impl SeriesView {
    pub(crate) fn finite_value(&self) -> Option<f64> {
        self.value.filter(|v| v.is_finite())
    }

    pub(crate) fn label(&self) -> &str {
        self.display_name.as_deref().unwrap_or(&self.name)
    }
}

/// Panels for the default, no-dashboard invocation.
pub(crate) fn default_queries(mut provided: Vec<String>) -> Vec<PanelRuntime> {
    if provided.is_empty() {
        provided = vec![
            r#"sum(rate(http_requests_total{job!="prometheus"}[5m]))"#.to_string(),
            r#"sum by (instance) (process_cpu_seconds_total)"#.to_string(),
            r#"up"#.to_string(),
        ];
    }
    provided
        .into_iter()
        .enumerate()
        .map(|(index, expr)| {
            let spec = Arc::new(PanelSpec {
                title: expr.clone(),
                exprs: vec![expr],
                legends: vec![None],
                query_modes: vec![QueryMode::Range],
                panel_type: PanelType::Graph,
                options: PanelOptions::Graph(GraphOptions::default()),
                ..PanelSpec::default()
            });
            PanelRuntime::from_spec(PanelId::source(index), spec)
        })
        .collect()
}

#[cfg(test)]
pub(crate) fn test_runtime(title: &str) -> PanelRuntime {
    PanelRuntime::from_spec(
        PanelId::source(0),
        Arc::new(PanelSpec {
            title: title.to_string(),
            ..PanelSpec::default()
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    const SECOND: Duration = Duration::from_secs(1);
    const MINUTE: Duration = Duration::from_secs(60);
    const HOUR: Duration = Duration::from_secs(60 * 60);

    #[test]
    fn parses_grafana_min_intervals() {
        assert_eq!(parse_min_interval("30s"), Some(30 * SECOND));
        assert_eq!(parse_min_interval(">1m"), Some(MINUTE));
        assert_eq!(parse_min_interval(" > 2h "), Some(2 * HOUR));
        assert_eq!(parse_min_interval(""), None);
        assert_eq!(parse_min_interval("0s"), None);
        assert_eq!(parse_min_interval("$interval"), None);
    }

    #[test]
    fn default_queries_carry_their_definition_and_an_empty_runtime() {
        let panels = default_queries(vec!["up".to_string()]);
        assert_eq!(panels.len(), 1);
        let panel = &panels[0];
        assert_eq!(panel.spec.title, "up");
        assert_eq!(panel.spec.exprs, ["up"]);
        assert!(panel.spec.thresholds.is_none());
        assert!(panel.data.series.is_empty());
        assert_eq!(panel.view.y_axis_mode, YAxisMode::Auto);
    }

    #[test]
    fn gauges_prioritize_finite_values_and_keep_mapped_missing_series() {
        let mut panel = test_runtime("Service health");
        let series = |name: &str, value| SeriesView {
            name: name.into(),
            value,
            display_name: None,
            query_index: 0,
            points: vec![],
        };
        panel.data.series = vec![
            series("missing", None),
            series("invalid", Some(f64::NAN)),
            series("zero", Some(0.0)),
            series("high", Some(42.0)),
        ];
        assert_eq!(panel.gauge_series().unwrap().label(), "zero");
        let labels = |panel: &PanelRuntime| {
            panel
                .bar_gauge_series()
                .iter()
                .map(|s| s.name.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(labels(&panel), ["high", "zero", "invalid"]);
        panel
            .spec_mut()
            .display
            .value_mappings
            .push(crate::dashboard::panel::ValueMapping {
                matcher: crate::dashboard::panel::MappingMatch::NullAndNaN,
                text: "Unknown".into(),
            });
        assert_eq!(labels(&panel), ["high", "zero", "missing", "invalid"]);
    }

    #[test]
    fn summary_reduction_handles_empty_and_long_raw_series() {
        let nan = vec![(0.0, "NaN".to_string())];
        assert!(reduce_values(&nan, SummaryCalc::Last).is_some_and(f64::is_nan));
        assert_eq!(reduce_values(&nan, SummaryCalc::LastNotNull), None);
        let empty = vec![(0.0, "NaN".to_string()), (1.0, "bad".to_string())];
        for calc in [
            SummaryCalc::Last,
            SummaryCalc::LastNotNull,
            SummaryCalc::Min,
            SummaryCalc::Max,
            SummaryCalc::Mean,
            SummaryCalc::Sum,
        ] {
            assert_eq!(reduce_values(&empty, calc), None, "{calc:?}");
        }
        let raw: Vec<_> = (0..201)
            .map(|index| (index as f64, (index + 1).to_string()))
            .collect();
        assert_eq!(reduce_values(&raw, SummaryCalc::Mean), Some(101.0));
    }
}
