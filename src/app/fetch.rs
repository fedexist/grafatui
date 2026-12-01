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

//! Prometheus panel fetch fanout and stale-series merge.
//!
//! This module is private to refresh orchestration: [`super::state::AppState`]
//! decides which panels are eligible and owns the results.

use super::dynamic::DynamicDashboard;
use super::panel::{DataNotices, PanelRuntime, SeriesView, reduce_values};
use super::query::{StepPolicy, downsample, expand_expr};
use super::variables::VariableRuntime;
use crate::dashboard::panel::{PanelOptions, QueryMode};
use crate::prom;
use futures::StreamExt;
use std::collections::{HashMap, HashSet};
use std::time::Duration;

/// Everything a panel fetch needs that is shared across the batch.
pub(crate) struct PanelFetchContext<'a> {
    pub(crate) prometheus: &'a prom::PromClient,
    pub(crate) range: Duration,
    pub(crate) step_policy: StepPolicy,
    pub(crate) scrape_interval: Duration,
    pub(crate) end_ts: i64,
    pub(crate) variables: &'a VariableRuntime,
}

/// Fetches every requested panel concurrently and merges each result.
pub(crate) async fn fetch_panel_data(
    context: &PanelFetchContext<'_>,
    mut dynamic: Option<&mut DynamicDashboard>,
    panels: &mut [PanelRuntime],
    indices: &[usize],
) {
    let indices = indices.iter().copied().collect::<HashSet<_>>();
    let work = panels
        .iter_mut()
        .enumerate()
        .filter_map(|(index, panel)| indices.contains(&index).then_some((index, panel)))
        .map(|(index, panel)| {
            let values = dynamic
                .as_ref()
                .map(|dynamic| dynamic.values_for(index, context.variables))
                .unwrap_or_else(|| context.variables.values_for_panel(index, &HashMap::new()));
            (index, panel, values)
        })
        .collect::<Vec<_>>();
    let mut futures = futures::stream::iter(work)
        .map(|(index, panel, values)| async move {
            let result = fetch_single_panel_data(context, panel, &values).await;
            (index, panel, result)
        })
        .buffer_unordered(4);

    while let Some((index, panel, result)) = futures.next().await {
        let has_data = merge_panel_results(panel, result);
        if let Some(dynamic) = dynamic.as_mut() {
            dynamic.mark_query_result(index, has_data);
        }
    }
}

/// Merges one panel's new results with series retained from failed queries.
///
/// Returns whether any displayed series has data, which drives data-dependent
/// AutoGrid conditions.
pub(crate) fn merge_panel_results(panel: &mut PanelRuntime, result: PanelFetchResult) -> bool {
    let PanelFetchResult {
        mut series,
        succeeded,
        last_url,
        errors,
        warnings,
    } = result;
    let expr_count = panel.spec.exprs.len();
    let stale_queries = panel
        .data
        .series
        .iter()
        .filter(|series| {
            series.query_index < expr_count && !succeeded.contains(&series.query_index)
        })
        .map(|series| series.query_index)
        .collect::<HashSet<_>>()
        .len();
    series.extend(
        panel
            .data
            .series
            .iter()
            .filter(|series| {
                series.query_index < expr_count && !succeeded.contains(&series.query_index)
            })
            .cloned(),
    );
    series.sort_by_key(|series| series.query_index);
    let has_data = series.iter().any(|series| !series.points.is_empty());
    panel.data.last_samples = series.iter().map(|series| series.points.len()).sum();
    panel.data.series = series;
    panel.view.retain_series(&panel.data.series);
    if let Some(url) = last_url {
        panel.data.last_url = Some(url);
    }
    panel.data.last_error = (!errors.is_empty()).then(|| errors.join("\n"));
    panel.data.notices = DataNotices {
        stale_queries,
        warnings,
    };
    has_data
}

/// One panel's fetched series plus the diagnostics that explain them.
pub(crate) struct PanelFetchResult {
    series: Vec<SeriesView>,
    succeeded: HashSet<usize>,
    last_url: Option<String>,
    errors: Vec<String>,
    warnings: Vec<String>,
}

async fn fetch_single_panel_data(
    context: &PanelFetchContext<'_>,
    panel: &PanelRuntime,
    vars: &HashMap<String, String>,
) -> PanelFetchResult {
    let mut series = Vec::new();
    let mut succeeded = HashSet::new();
    let mut last_url = None;
    let mut errors = Vec::new();
    let mut warnings = Vec::new();

    for (index, expr) in panel.spec.exprs.iter().enumerate() {
        let intervals = panel.query_intervals(
            index,
            context.range,
            context.step_policy,
            context.scrape_interval,
            vars,
        );
        let step = intervals.step;
        let expr_expanded = expand_expr(expr, context.range, intervals, vars);
        let legend_fmt = panel.spec.legends.get(index).and_then(|x| x.as_ref());
        let query_mode = panel.query_mode(index);

        // Calculate start/end for URL display purposes
        let start_ts = context.end_ts - (context.range.as_secs() as i64);

        let url = match query_mode {
            QueryMode::Range => context.prometheus.build_query_range_url(
                &expr_expanded,
                start_ts,
                context.end_ts,
                step,
            ),
            QueryMode::Instant => context
                .prometheus
                .build_query_url(&expr_expanded, context.end_ts),
        };
        last_url = Some(url);

        let query_result = match query_mode {
            QueryMode::Range => {
                context
                    .prometheus
                    .query_range(&expr_expanded, start_ts, context.end_ts, step)
                    .await
            }
            QueryMode::Instant => {
                context
                    .prometheus
                    .query_instant_series(&expr_expanded, context.end_ts)
                    .await
            }
        };

        match query_result {
            Ok(result) => {
                succeeded.insert(index);
                for warning in result.warnings {
                    if !warnings.contains(&warning) {
                        warnings.push(warning);
                    }
                }
                for series_result in result.series {
                    let latest_val = match panel.spec.options {
                        PanelOptions::Summary(calc) => reduce_values(&series_result.values, calc),
                        _ => series_result
                            .values
                            .last()
                            .and_then(|(_, value)| value.parse::<f64>().ok()),
                    };
                    let legend_base = if let Some(fmt) = legend_fmt {
                        format_legend(fmt, &series_result.metric)
                    } else if series_result.metric.is_empty() {
                        expr_expanded.clone()
                    } else {
                        let mut labels: Vec<_> = series_result
                            .metric
                            .iter()
                            .map(|(key, value)| format!("{key}=\"{value}\""))
                            .collect();
                        labels.sort();
                        format!("{} {{{}}}", expr_expanded, labels.join(", "))
                    };
                    let display_name = panel.spec.display_name_template.as_ref().map(|template| {
                        template.render(&legend_base, "Value", &series_result.metric)
                    });

                    let mut points = Vec::with_capacity(series_result.values.len());
                    for (timestamp, value) in series_result.values {
                        if let Ok(y) = value.parse::<f64>()
                            && y.is_finite()
                        {
                            points.push((timestamp, y));
                        }
                    }
                    series.push(SeriesView {
                        query_index: index,
                        name: legend_base,
                        display_name,
                        value: latest_val,
                        points: downsample(points, 200),
                    });
                }
            }
            Err(error) => {
                let query_name = match query_mode {
                    QueryMode::Range => "query_range",
                    QueryMode::Instant => "query",
                };
                errors.push(format!(
                    "{} failed for `{}`: {}",
                    query_name, expr_expanded, error
                ));
            }
        }
    }
    PanelFetchResult {
        series,
        succeeded,
        last_url,
        errors,
        warnings,
    }
}

fn format_legend(fmt: &str, metric: &HashMap<String, String>) -> String {
    let mut out = fmt.to_string();
    for (key, value) in metric {
        out = out.replace(&format!("{{{{{}}}}}", key), value);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legend_format_substitutes_known_labels_only() {
        let metric = HashMap::from([
            ("job".to_string(), "node".to_string()),
            ("instance".to_string(), "localhost".to_string()),
        ]);

        assert_eq!(
            format_legend("Job: {{job}} - {{instance}}", &metric),
            "Job: node - localhost"
        );
        assert_eq!(format_legend("Static Text", &metric), "Static Text");
        assert_eq!(format_legend("{{missing}}", &metric), "{{missing}}");
    }
}
