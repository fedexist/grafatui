//! The variable refresh service: resolves due query variables against
//! Prometheus and records failures without discarding previous values.

use super::{
    VariableRefreshContext, VariableReport, VariableRuntime, VariableUpdate, warning_line,
};
use crate::app::query::template::substitute_variables;
use crate::app::query::{QueryIntervals, expand_expr};
use crate::dashboard::{
    QueryVariable, VariableDeclarations, VariableOption, VariableRefreshPolicy, VariableScopeId,
};
use crate::prom;
use anyhow::{Result, anyhow};
use regex::Regex;
use std::collections::{HashMap, HashSet};
use std::time::Duration;

impl VariableRuntime {
    /// Resolves the variables due under `context`, honoring each variable's
    /// refresh policy and the scopes that are currently active, and reports
    /// classic failures that retained their old values. `declarations` must
    /// be the ones this runtime was constructed from.
    pub(crate) async fn refresh(
        &mut self,
        prometheus: &prom::PromClient,
        declarations: &VariableDeclarations,
        active_scopes: &HashSet<VariableScopeId>,
        context: VariableRefreshContext,
    ) -> VariableReport {
        if self.has_variables() {
            self.refresh_scoped(prometheus, declarations, active_scopes, context)
                .await;
            VariableReport::default()
        } else {
            self.refresh_classic(prometheus, declarations, context)
                .await
        }
    }

    /// Resolves scoped query variables, propagating changes down the scope
    /// chain in declaration order.
    async fn refresh_scoped(
        &mut self,
        prometheus: &prom::PromClient,
        declarations: &VariableDeclarations,
        active_scopes: &HashSet<VariableScopeId>,
        context: VariableRefreshContext,
    ) {
        let VariableRefreshContext {
            update,
            range,
            intervals,
            end_ts,
        } = context;
        let mut changed_by_scope = vec![HashSet::<String>::new(); declarations.scopes.len()];
        for scope in 0..declarations.scopes.len() {
            if !active_scopes.contains(&scope) {
                continue;
            }
            let mut changed = declarations.scopes[scope]
                .parent
                .and_then(|parent| changed_by_scope.get(parent))
                .cloned()
                .unwrap_or_default();
            if scope == 0 {
                changed.extend(self.changed.drain());
            }
            for index in 0..declarations.scopes[scope].variables.len() {
                let declaration = &declarations.scopes[scope].variables[index];
                if scope == 0 && self.pinned.contains_key(&declaration.name) {
                    continue;
                }
                let Some(query) = &declaration.query else {
                    continue;
                };
                let resolved = &self.scopes[scope].variables[index];
                let changed_names = changed.iter().map(String::as_str).collect::<Vec<_>>();
                let due = !resolved.resolved
                    || (update == VariableUpdate::TimeRangeChange
                        && (query.refresh == VariableRefreshPolicy::OnTimeRangeChange
                            || resolved.last_error.is_some()))
                    || references_any(&query.query, &changed_names);
                if !due {
                    continue;
                }
                let previous = resolved.query_value();
                let values = self.scope_values(scope);
                let result =
                    resolve_query_options(prometheus, query, range, intervals, end_ts, &values)
                        .await;
                let resolved = &mut self.scopes[scope].variables[index];
                resolved.resolved = true;
                match result {
                    Ok(values) => {
                        resolved.update_options(values);
                        if resolved.query_value() != previous {
                            changed.insert(declaration.name.clone());
                        }
                    }
                    Err(error) => {
                        resolved.last_error =
                            Some(warning_line(&declaration.name, &error.to_string()));
                    }
                }
            }
            changed_by_scope[scope] = changed;
        }
    }

    /// Resolves classic (non-scoped) query variables into the classic values.
    async fn refresh_classic(
        &mut self,
        prometheus: &prom::PromClient,
        declarations: &VariableDeclarations,
        context: VariableRefreshContext,
    ) -> VariableReport {
        let VariableRefreshContext {
            update,
            range,
            intervals,
            end_ts,
        } = context;
        let mut report = VariableReport::default();
        let mut changed = Vec::new();
        let failed_variables: HashSet<String> = self.errors.keys().cloned().collect();
        for query_var in &declarations.classic {
            if self.pinned.contains_key(&query_var.name) {
                continue;
            }
            let due = match update {
                VariableUpdate::Load => true,
                VariableUpdate::TimeRangeChange => {
                    query_var.refresh == VariableRefreshPolicy::OnTimeRangeChange
                        || failed_variables.contains(&query_var.name)
                }
                VariableUpdate::Tick => false,
            };
            if !due && !references_any(&query_var.query, &changed) {
                continue;
            }
            report.queried.push(query_var.name.clone());
            let values = match resolve_query_options(
                prometheus,
                query_var,
                range,
                intervals,
                end_ts,
                &self.classic,
            )
            .await
            {
                Ok(values) => values,
                Err(error) => {
                    report
                        .errors
                        .push((query_var.name.clone(), format!("{error:#}")));
                    continue;
                }
            };
            let Some(value) = values.into_iter().map(|o| o.value).find(|v| !v.is_empty()) else {
                continue;
            };

            if self.classic.get(&query_var.name) != Some(&value) {
                changed.push(query_var.name.as_str());
            }
            self.classic.insert(query_var.name.clone(), value);
        }

        report
    }
}

fn references_any(query: &str, names: &[&str]) -> bool {
    let mut found = false;
    if !names.is_empty() {
        substitute_variables(query, |name| {
            found |= names.contains(&name);
            None
        });
    }
    found
}

async fn resolve_query_options(
    prometheus: &prom::PromClient,
    query_var: &QueryVariable,
    range: Duration,
    intervals: QueryIntervals,
    end_ts: i64,
    vars: &HashMap<String, String>,
) -> Result<Vec<VariableOption>> {
    let expanded_query = expand_expr(&query_var.query, range, intervals, vars);
    let query = parse_prometheus_variable_query(&expanded_query)?;
    let start_ts = end_ts - range.as_secs() as i64;
    let values = match query {
        PrometheusVariableQuery::LabelValues { metric, label } => {
            prometheus
                .label_values(&label, metric.as_deref(), start_ts, end_ts)
                .await?
        }
        PrometheusVariableQuery::QueryResult(query) => {
            prometheus
                .query_instant_result_strings(&query, end_ts)
                .await?
        }
    };

    let mut options = apply_regex(values, query_var.regex.as_deref())?
        .into_iter()
        .map(|value| VariableOption {
            text: value.clone(),
            value,
        })
        .collect();
    query_var.sort.apply(&mut options);
    Ok(options)
}

enum PrometheusVariableQuery {
    LabelValues {
        metric: Option<String>,
        label: String,
    },
    QueryResult(String),
}

fn parse_prometheus_variable_query(query: &str) -> Result<PrometheusVariableQuery> {
    if let Some(args) = call_args(query, "label_values") {
        let args = split_top_level_args(args);
        return match args.as_slice() {
            [label] => Ok(PrometheusVariableQuery::LabelValues {
                metric: None,
                label: label.trim().to_string(),
            }),
            [metric, label] => Ok(PrometheusVariableQuery::LabelValues {
                metric: Some(metric.trim().to_string()),
                label: label.trim().to_string(),
            }),
            _ => Err(anyhow!("unsupported label_values query: {}", query)),
        };
    }

    if let Some(args) = call_args(query, "query_result") {
        return Ok(PrometheusVariableQuery::QueryResult(
            args.trim().to_string(),
        ));
    }

    Ok(PrometheusVariableQuery::QueryResult(
        query.trim().to_string(),
    ))
}

fn call_args<'a>(query: &'a str, name: &str) -> Option<&'a str> {
    let query = query.trim();
    let rest = query.strip_prefix(name)?.trim_start();
    let inner = rest.strip_prefix('(')?.strip_suffix(')')?;
    Some(inner)
}

fn split_top_level_args(args: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut start = 0;
    let mut depth = 0;

    for (idx, ch) in args.char_indices() {
        match ch {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth -= 1,
            ',' if depth == 0 => {
                parts.push(args[start..idx].trim());
                start = idx + ch.len_utf8();
            }
            _ => {}
        }
    }

    parts.push(args[start..].trim());
    parts.into_iter().filter(|part| !part.is_empty()).collect()
}

fn apply_regex(values: Vec<String>, regex: Option<&str>) -> Result<Vec<String>> {
    let Some(regex) = regex.map(str::trim).filter(|regex| !regex.is_empty()) else {
        return Ok(values);
    };

    let pattern = regex
        .strip_prefix('/')
        .and_then(|regex| regex.rsplit_once('/').map(|(pattern, _)| pattern))
        .unwrap_or(regex);
    let regex = Regex::new(pattern)?;

    Ok(values
        .into_iter()
        .filter_map(|value| {
            let captures = regex.captures(&value)?;
            captures
                .get(1)
                .or_else(|| captures.get(0))
                .map(|matched| matched.as_str().to_string())
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dashboard::{SavedSelection, VariableDeclaration, VariableScope};

    async fn recording_prometheus() -> (
        prom::PromClient,
        std::sync::Arc<std::sync::Mutex<Vec<String>>>,
    ) {
        use std::sync::{Arc, Mutex};
        use tokio::{
            io::{AsyncReadExt, AsyncWriteExt},
            net::TcpListener,
        };
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let requests = Arc::new(Mutex::new(Vec::new()));
        let recorded = Arc::clone(&requests);
        tokio::spawn(async move {
            loop {
                let (mut socket, _) = listener.accept().await.unwrap();
                let recorded = Arc::clone(&recorded);
                tokio::spawn(async move {
                    let mut request = Vec::new();
                    let mut chunk = [0_u8; 1024];
                    while !request.windows(4).any(|window| window == b"\r\n\r\n") {
                        let read = socket.read(&mut chunk).await.unwrap();
                        if read == 0 {
                            return;
                        }
                        request.extend_from_slice(&chunk[..read]);
                    }
                    let request = String::from_utf8_lossy(&request);
                    let target = request.split_whitespace().nth(1).unwrap_or("");
                    let target = urlencoding::decode(target).unwrap().into_owned();
                    recorded.lock().unwrap().push(target.clone());
                    let (status, body) = if target.starts_with("/api/v1/label/broken/") {
                        (
                            "400 Bad Request",
                            r#"{"status":"error","errorType":"bad_data","error":"invalid label"}"#,
                        )
                    } else if target.starts_with("/api/v1/label/job/") {
                        ("200 OK", r#"{"status":"success","data":["api","web"]}"#)
                    } else if target.starts_with("/api/v1/label/instance/")
                        && target.contains(r#"job="web""#)
                    {
                        ("200 OK", r#"{"status":"success","data":["web-1"]}"#)
                    } else if target.starts_with("/api/v1/label/instance/") {
                        ("200 OK", r#"{"status":"success","data":["api-1"]}"#)
                    } else {
                        ("200 OK", r#"{"status":"success","data":[]}"#)
                    };
                    let response = format!(
                        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    socket.write_all(response.as_bytes()).await.unwrap();
                });
            }
        });
        (prom::PromClient::new(format!("http://{address}")), requests)
    }

    fn query_var(name: &str, query: &str, refresh: VariableRefreshPolicy) -> QueryVariable {
        QueryVariable {
            name: name.to_string(),
            query: query.to_string(),
            regex: None,
            sort: Default::default(),
            query_path: format!("templating.list[{name}].query"),
            refresh,
        }
    }

    fn request_count(requests: &std::sync::Mutex<Vec<String>>, label: &str) -> usize {
        let prefix = format!("/api/v1/label/{label}/");
        requests
            .lock()
            .unwrap()
            .iter()
            .filter(|request| request.starts_with(&prefix))
            .count()
    }

    fn intervals() -> QueryIntervals {
        QueryIntervals::new(
            Duration::from_secs(300),
            Duration::from_secs(15),
            Duration::from_secs(15),
            None,
        )
    }

    fn refresh_context(
        update: VariableUpdate,
        range_secs: u64,
        end_ts: i64,
    ) -> VariableRefreshContext {
        VariableRefreshContext {
            update,
            range: Duration::from_secs(range_secs),
            intervals: intervals(),
            end_ts,
        }
    }

    fn classic_declarations(queries: Vec<QueryVariable>) -> VariableDeclarations {
        VariableDeclarations {
            classic: queries,
            ..VariableDeclarations::default()
        }
    }

    /// A declared variable with the given saved selection.
    fn declaration(
        name: &str,
        query: Option<QueryVariable>,
        values: &[&str],
        texts: &[&str],
        options: &[(&str, &str)],
    ) -> VariableDeclaration {
        VariableDeclaration {
            picker: None,
            name: name.to_string(),
            all: false,
            all_value: None,
            repeatable: true,
            query,
            saved: SavedSelection {
                values: values.iter().map(|value| value.to_string()).collect(),
                texts: texts.iter().map(|text| text.to_string()).collect(),
                options: options
                    .iter()
                    .map(|(value, text)| VariableOption {
                        value: value.to_string(),
                        text: text.to_string(),
                    })
                    .collect(),
            },
        }
    }

    #[tokio::test]
    async fn refresh_modes_query_only_on_their_triggers() {
        let (client, requests) = recording_prometheus().await;
        let declarations = classic_declarations(vec![
            query_var("job", "label_values(job)", VariableRefreshPolicy::OnLoad),
            query_var(
                "instance",
                "label_values(instance)",
                VariableRefreshPolicy::OnTimeRangeChange,
            ),
        ]);
        let mut runtime =
            VariableRuntime::from_declarations(&declarations, HashMap::new(), HashMap::new());
        let scopes = HashSet::from([0]);

        runtime
            .refresh(
                &client,
                &declarations,
                &scopes,
                refresh_context(VariableUpdate::Load, 300, 1000),
            )
            .await;
        runtime
            .refresh(
                &client,
                &declarations,
                &scopes,
                refresh_context(VariableUpdate::Tick, 300, 1015),
            )
            .await;
        runtime
            .refresh(
                &client,
                &declarations,
                &scopes,
                refresh_context(VariableUpdate::TimeRangeChange, 600, 1015),
            )
            .await;

        assert_eq!(request_count(&requests, "job"), 1);
        assert_eq!(request_count(&requests, "instance"), 2);
    }

    #[tokio::test]
    async fn dependent_variable_refreshes_after_parent_value_changes() {
        let (client, requests) = recording_prometheus().await;
        let declarations = classic_declarations(vec![
            query_var(
                "job",
                "label_values(job)",
                VariableRefreshPolicy::OnTimeRangeChange,
            ),
            query_var(
                "instance",
                r#"label_values(up{job="$job"}, instance)"#,
                VariableRefreshPolicy::OnLoad,
            ),
        ]);
        let mut runtime = VariableRuntime::from_declarations(
            &declarations,
            HashMap::from([("job".to_string(), "web".to_string())]),
            HashMap::new(),
        );
        let scopes = HashSet::from([0]);

        runtime
            .refresh(
                &client,
                &declarations,
                &scopes,
                refresh_context(VariableUpdate::Load, 300, 1000),
            )
            .await;
        runtime.set_classic_value("job", "retired");
        runtime
            .refresh(
                &client,
                &declarations,
                &scopes,
                refresh_context(VariableUpdate::TimeRangeChange, 600, 1000),
            )
            .await;
        runtime
            .refresh(
                &client,
                &declarations,
                &scopes,
                refresh_context(VariableUpdate::TimeRangeChange, 900, 1000),
            )
            .await;

        assert_eq!(request_count(&requests, "instance"), 2);
        let requests = requests.lock().unwrap();
        let instance = requests
            .iter()
            .filter(|request| request.starts_with("/api/v1/label/instance/"))
            .collect::<Vec<_>>();
        assert!(instance[0].contains(r#"match[]=up{job="api"}"#));
        assert!(instance[1].contains(r#"match[]=up{job="api"}"#));
    }

    #[tokio::test]
    async fn failed_variable_keeps_its_value_and_later_variables_resolve() {
        let (client, _) = recording_prometheus().await;
        let declarations = classic_declarations(vec![
            query_var(
                "broken",
                "label_values(broken)",
                VariableRefreshPolicy::OnTimeRangeChange,
            ),
            query_var("job", "label_values(job)", VariableRefreshPolicy::OnLoad),
        ]);
        let mut runtime = VariableRuntime::from_declarations(
            &declarations,
            HashMap::from([("broken".to_string(), "saved".to_string())]),
            HashMap::new(),
        );

        let report = runtime
            .refresh(
                &client,
                &declarations,
                &HashSet::from([0]),
                refresh_context(VariableUpdate::Load, 300, 1000),
            )
            .await;

        assert_eq!(runtime.classic_value("broken"), Some("saved"));
        assert_eq!(runtime.classic_value("job"), Some("api"));
        assert_eq!(report.errors.len(), 1);
        assert_eq!(report.errors[0].0, "broken");
        assert!(report.errors[0].1.contains("bad_data: invalid label"));
    }

    #[tokio::test]
    async fn scoped_load_variables_run_once_and_newly_active_scopes_load_on_tick() {
        let (client, requests) = recording_prometheus().await;
        let declarations = VariableDeclarations {
            scopes: vec![
                VariableScope {
                    parent: None,
                    variables: vec![declaration(
                        "root",
                        Some(query_var(
                            "root",
                            "label_values(root)",
                            VariableRefreshPolicy::OnLoad,
                        )),
                        &[],
                        &[],
                        &[],
                    )],
                },
                VariableScope {
                    parent: Some(0),
                    variables: vec![declaration(
                        "child",
                        Some(query_var(
                            "child",
                            "label_values(child)",
                            VariableRefreshPolicy::OnLoad,
                        )),
                        &[],
                        &[],
                        &[],
                    )],
                },
            ],
            ..VariableDeclarations::default()
        };
        let mut runtime =
            VariableRuntime::from_declarations(&declarations, HashMap::new(), HashMap::new());

        runtime
            .refresh(
                &client,
                &declarations,
                &HashSet::from([0]),
                refresh_context(VariableUpdate::Load, 300, 1000),
            )
            .await;
        runtime
            .refresh(
                &client,
                &declarations,
                &HashSet::from([0]),
                refresh_context(VariableUpdate::Tick, 300, 1015),
            )
            .await;
        runtime
            .refresh(
                &client,
                &declarations,
                &HashSet::from([0, 1]),
                refresh_context(VariableUpdate::Tick, 300, 1030),
            )
            .await;

        assert_eq!(request_count(&requests, "root"), 1);
        assert_eq!(request_count(&requests, "child"), 1);
    }

    #[tokio::test]
    async fn picker_refreshes_on_load_dependents_after_manual_selection() {
        use super::super::PickerAction;
        let (client, requests) = recording_prometheus().await;
        let mut job = declaration(
            "job",
            Some(query_var(
                "job",
                "label_values(job)",
                VariableRefreshPolicy::OnLoad,
            )),
            &[],
            &[],
            &[],
        );
        job.picker = Some(crate::dashboard::PickerOptions {
            multi: false,
            include_all: false,
        });
        let instance = declaration(
            "instance",
            Some(query_var(
                "instance",
                r#"label_values(up{job="$job"}, instance)"#,
                VariableRefreshPolicy::OnLoad,
            )),
            &[],
            &[],
            &[],
        );
        let mut declarations = VariableDeclarations::default();
        declarations.scopes[0].variables = vec![job, instance];
        let mut runtime =
            VariableRuntime::from_declarations(&declarations, HashMap::new(), HashMap::new());
        let active = HashSet::from([0]);
        runtime
            .refresh(
                &client,
                &declarations,
                &active,
                refresh_context(VariableUpdate::Load, 300, 1000),
            )
            .await;
        assert_eq!(runtime.scope_values(0)["instance"], "api-1");
        let mut picker = runtime.open_picker();
        picker.edit(PickerAction::Move(1));
        assert!(runtime.apply_picker(&picker));
        runtime
            .refresh(
                &client,
                &declarations,
                &active,
                refresh_context(VariableUpdate::TimeRangeChange, 300, 1015),
            )
            .await;
        assert_eq!(runtime.scope_values(0)["instance"], "web-1");
        assert_eq!(request_count(&requests, "job"), 1);
        assert_eq!(request_count(&requests, "instance"), 2);
    }

    #[tokio::test]
    async fn scoped_all_option_change_refreshes_dependent_variable() {
        let (client, requests) = recording_prometheus().await;
        let mut job = declaration(
            "job",
            Some(query_var(
                "job",
                "label_values(job)",
                VariableRefreshPolicy::OnTimeRangeChange,
            )),
            &["$__all"],
            &["All"],
            &[("api", "api")],
        );
        job.all = true;
        job.repeatable = true;
        job.query.as_mut().unwrap().sort = crate::dashboard::VariableSort::AlphabeticalDesc;
        let dependent = declaration(
            "instance",
            Some(query_var(
                "instance",
                r#"label_values(up{job=~"$job"}, instance)"#,
                VariableRefreshPolicy::OnLoad,
            )),
            &["api-1"],
            &["api-1"],
            &[("api-1", "api-1")],
        );
        let declarations = VariableDeclarations {
            scopes: vec![VariableScope {
                parent: None,
                variables: vec![job, dependent],
            }],
            ..VariableDeclarations::default()
        };
        let mut runtime =
            VariableRuntime::from_declarations(&declarations, HashMap::new(), HashMap::new());

        runtime
            .refresh(
                &client,
                &declarations,
                &HashSet::from([0]),
                refresh_context(VariableUpdate::TimeRangeChange, 300, 1000),
            )
            .await;

        assert_eq!(runtime.scope_values(0)["job"], "(web|api)");
        let repeats = runtime.repeat_values(0, "job").unwrap();
        assert_eq!(
            repeats.iter().map(|o| o.value.as_str()).collect::<Vec<_>>(),
            ["web", "api"]
        );
        assert_eq!(request_count(&requests, "instance"), 1);
    }

    #[tokio::test]
    async fn scoped_refresh_retains_selection_and_continues_after_error() {
        use tokio::{
            io::{AsyncReadExt, AsyncWriteExt},
            net::TcpListener,
        };
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let client = prom::PromClient::new(format!("http://{}", listener.local_addr().unwrap()));
        let server = tokio::spawn(async move {
            for body in [
                r#"{"status":"error","errorType":"bad_data","error":"broken"}"#,
                r#"{"status":"success","data":["node-a:1","node-b:2","node-c:3","node-a:4"]}"#,
                r#"{"status":"success","data":["node-a","node-c"]}"#,
            ] {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut buf = [0; 4096];
                let _ = socket.read(&mut buf).await.unwrap();
                socket.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",body.len(),body).as_bytes()).await.unwrap();
            }
        });
        let broken = declaration(
            "broken",
            Some(QueryVariable {
                name: "broken".into(),
                query: "label_values(instance)".into(),
                regex: None,
                sort: crate::dashboard::VariableSort::AlphabeticalDesc,
                query_path: "spec.variables".into(),
                refresh: VariableRefreshPolicy::default(),
            }),
            &["node-b"],
            &["B"],
            &[("node-b", "B")],
        );
        let node = declaration(
            "node",
            Some(QueryVariable {
                name: "node".into(),
                query: "label_values(instance)".into(),
                regex: Some("([^:]+)".into()),
                sort: crate::dashboard::VariableSort::AlphabeticalDesc,
                query_path: "spec.variables".into(),
                refresh: VariableRefreshPolicy::default(),
            }),
            &["node-b"],
            &["node-b"],
            &[("node-b", "node-b")],
        );
        let declarations = VariableDeclarations {
            scopes: vec![VariableScope {
                parent: None,
                variables: vec![broken, node],
            }],
            ..VariableDeclarations::default()
        };
        let mut runtime =
            VariableRuntime::from_declarations(&declarations, HashMap::new(), HashMap::new());
        tokio::time::timeout(
            Duration::from_secs(3),
            runtime.refresh(
                &client,
                &declarations,
                &HashSet::from([0]),
                VariableRefreshContext {
                    update: VariableUpdate::Load,
                    range: Duration::from_secs(300),
                    intervals: QueryIntervals::new(
                        Duration::from_secs(300),
                        Duration::from_secs(15),
                        Duration::from_secs(15),
                        None,
                    ),
                    end_ts: 1000,
                },
            ),
        )
        .await
        .unwrap();
        let broken = runtime.lookup(0, "broken").unwrap();
        assert!(runtime.warning().is_some());
        assert_eq!(broken.values, ["node-b"]);
        let node = runtime.lookup(0, "node").unwrap();
        assert_eq!(node.values, ["node-b"]);
        assert_eq!(node.texts, ["node-b"]);
        assert_eq!(
            node.options
                .iter()
                .map(|o| o.value.as_str())
                .collect::<Vec<_>>(),
            vec!["node-c", "node-b", "node-a"]
        );

        runtime
            .refresh(
                &client,
                &declarations,
                &HashSet::from([0]),
                refresh_context(VariableUpdate::TimeRangeChange, 300, 1015),
            )
            .await;
        let recovered = runtime.lookup(0, "broken").unwrap();
        assert_eq!(recovered.values, ["node-c"]);
        assert_eq!(runtime.warning(), None);
        server.await.unwrap();
    }

    #[tokio::test]
    async fn classic_pinned_variables_are_skipped_and_keep_their_startup_value() {
        let (client, requests) = recording_prometheus().await;
        let declarations = classic_declarations(vec![query_var(
            "job",
            "label_values(job)",
            VariableRefreshPolicy::OnLoad,
        )]);
        // Startup user vars seed the classic values and pin the root variable.
        let mut runtime = VariableRuntime::from_declarations(
            &declarations,
            HashMap::from([("job".to_string(), "pinned".to_string())]),
            HashMap::from([("job".to_string(), "pinned".to_string())]),
        );

        let report = runtime
            .refresh(
                &client,
                &declarations,
                &HashSet::from([0]),
                refresh_context(VariableUpdate::Load, 300, 1000),
            )
            .await;

        assert_eq!(request_count(&requests, "job"), 0);
        assert_eq!(report.queried, Vec::<String>::new());
        assert_eq!(runtime.classic_value("job"), Some("pinned"));
    }

    #[test]
    fn test_split_label_values_query() {
        let PrometheusVariableQuery::LabelValues { metric, label } =
            parse_prometheus_variable_query("label_values(up{job=~\"$job\"}, instance)").unwrap()
        else {
            panic!("expected label_values query");
        };

        assert_eq!(metric.as_deref(), Some("up{job=~\"$job\"}"));
        assert_eq!(label, "instance");
    }

    #[test]
    fn test_parse_label_values_without_metric() {
        let PrometheusVariableQuery::LabelValues { metric, label } =
            parse_prometheus_variable_query("label_values(model_name)").unwrap()
        else {
            panic!("expected label_values query");
        };

        assert!(metric.is_none());
        assert_eq!(label, "model_name");
    }

    #[test]
    fn test_regex_extracts_first_capture_group() {
        let values = vec![
            r#"{instance="node-2", job="node"} 1"#.to_string(),
            r#"{instance="node-1", job="node"} 1"#.to_string(),
        ];

        let values = apply_regex(values, Some(r#"/instance="([^"]+)"/"#)).unwrap();

        assert_eq!(values, ["node-2", "node-1"]);
    }
}
