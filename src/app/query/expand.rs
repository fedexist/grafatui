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

//! PromQL expression expansion: `$name` variables plus Grafana's built-in
//! interval and range symbols.

use super::QueryIntervals;
use crate::app::query::template::substitute_variables;
use std::borrow::Cow;
use std::collections::HashMap;
use std::time::Duration;

/// Expands a PromQL expression: `$name`/`${name}` variables plus Grafana's
/// built-in `$__interval`/`$__range`/`$__rate_interval` symbols.
pub(crate) fn expand_expr(
    expr: &str,
    range: Duration,
    intervals: QueryIntervals,
    vars: &HashMap<String, String>,
) -> String {
    let interval = intervals.step;
    let rate_interval_secs = intervals.rate_interval.as_secs();
    substitute_variables(expr, |name| {
        Some(match name {
            "__interval" => Cow::Owned(format_prom_duration(interval)),
            "__interval_ms" => Cow::Owned(interval.as_millis().to_string()),
            "__range" => Cow::Owned(format_prom_duration(range)),
            "__range_s" => Cow::Owned(range.as_secs().to_string()),
            "__range_ms" => Cow::Owned(range.as_millis().to_string()),
            "__rate_interval" => Cow::Owned(format!("{rate_interval_secs}s")),
            "__rate_interval_ms" => Cow::Owned((rate_interval_secs * 1000).to_string()),
            _ => Cow::Borrowed(vars.get(name)?.as_str()),
        })
    })
}

fn format_prom_duration(duration: Duration) -> String {
    let secs = duration.as_secs();
    if secs == 0 {
        return format!("{}ms", duration.as_millis().max(1));
    }

    const DAY: u64 = 24 * 60 * 60;
    const HOUR: u64 = 60 * 60;
    const MINUTE: u64 = 60;

    if secs.is_multiple_of(DAY) {
        format!("{}d", secs / DAY)
    } else if secs.is_multiple_of(HOUR) {
        format!("{}h", secs / HOUR)
    } else if secs.is_multiple_of(MINUTE) {
        format!("{}m", secs / MINUTE)
    } else {
        format!("{}s", secs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::query::DEFAULT_SCRAPE_INTERVAL;

    const SECOND: Duration = Duration::from_secs(1);
    const MINUTE: Duration = Duration::from_secs(60);
    const DAY: Duration = Duration::from_secs(24 * 60 * 60);

    fn intervals(range: Duration, min_step: Duration) -> QueryIntervals {
        QueryIntervals::new(range, min_step, DEFAULT_SCRAPE_INTERVAL, None)
    }

    #[test]
    fn scoped_expansion_respects_complete_variable_names() {
        let vars = HashMap::from([("node".into(), "a".into()), ("node_id".into(), "b".into())]);
        assert_eq!(
            expand_expr(
                "$node_id / ${node_id} / $node / $node_other",
                Duration::from_secs(300),
                intervals(Duration::from_secs(300), Duration::from_secs(15)),
                &vars
            ),
            "b / b / a / $node_other"
        );
    }

    #[test]
    fn rate_interval_is_formatted_as_seconds() {
        let vars = HashMap::new();
        let expr = "rate(http_requests_total[$__rate_interval])";
        let expanded = expand_expr(expr, 5 * MINUTE, intervals(5 * MINUTE, 15 * SECOND), &vars);
        assert_eq!(expanded, "rate(http_requests_total[60s])");

        let slow_scrape = QueryIntervals::new(5 * MINUTE, 30 * SECOND, 30 * SECOND, None);
        let expanded = expand_expr(expr, 5 * MINUTE, slow_scrape, &vars);
        assert_eq!(expanded, "rate(http_requests_total[120s])");
    }

    #[test]
    fn expands_variable_values() {
        let mut vars = HashMap::new();
        vars.insert("job".to_string(), "node-exporter".to_string());
        vars.insert("instance".to_string(), "localhost:9100".to_string());

        let range = 5 * MINUTE;
        let intervals = intervals(range, 15 * SECOND);

        let expr = "up{job=\"$job\"}";
        let expanded = expand_expr(expr, range, intervals, &vars);
        assert_eq!(expanded, "up{job=\"node-exporter\"}");

        let expr = "up{instance=\"${instance}\"}";
        let expanded = expand_expr(expr, range, intervals, &vars);
        assert_eq!(expanded, "up{instance=\"localhost:9100\"}");

        let expr =
            "rate(http_requests_total{job=\"$job\", instance=\"$instance\"}[$__rate_interval])";
        let expanded = expand_expr(expr, range, intervals, &vars);
        assert_eq!(
            expanded,
            "rate(http_requests_total{job=\"node-exporter\", instance=\"localhost:9100\"}[60s])"
        );
    }

    #[test]
    fn builtin_intervals_and_range_follow_the_query() {
        let vars = HashMap::new();
        let range = DAY;
        let intervals = intervals(range, MINUTE);
        let expr = "rate(http_requests_total[$__interval]) offset $__range";
        let expanded = expand_expr(expr, range, intervals, &vars);
        assert_eq!(expanded, "rate(http_requests_total[1m]) offset 1d");

        let expr = "sum_over_time(up[${__range_s}s]) / $__interval_ms / $__range_ms";
        let expanded = expand_expr(expr, range, intervals, &vars);
        assert_eq!(expanded, "sum_over_time(up[86400s]) / 60000 / 86400000");
    }
}
