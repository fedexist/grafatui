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

//! Startup composition helpers. `main` stays the composition root: it parses
//! arguments, calls into this module for cohesive startup decisions, then
//! wires the resulting values into the runtime.

use crate::annotations::{AnnotationCommandConfig, AnnotationSourceConfig};
use crate::cli::{Args, ValidateFormat};
use crate::config::{self, Config};
use crate::dashboard::{DashboardSpec, VariableDeclarations};
use crate::grafana;
use crate::prom;
use anyhow::{Context, Result, bail};
use crossterm::{
    execute,
    terminal::{EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode},
};
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::time::Duration;

/// Loads the startup configuration from an optional explicit path.
pub(crate) fn load_startup_config(path: Option<PathBuf>) -> Result<Config> {
    Config::load(path)
}

/// Resolves TLS material, letting CLI flags override configured files one by
/// one and expanding paths in both layers.
pub(crate) fn resolve_tls_files(args: &Args, configured: prom::TlsFiles) -> prom::TlsFiles {
    prom::TlsFiles {
        ca_cert: args.ca_cert.clone(),
        client_cert: args.client_cert.clone(),
        client_key: args.client_key.clone(),
    }
    .or(configured)
    .map_paths(config::expand_path)
}

/// Parses a CLI/config duration with its option name attached to errors.
pub(crate) fn parse_duration(text: &str) -> Result<Duration> {
    Ok(humantime::parse_duration(text)?)
}

/// CLI > config > imported dashboard > built-in refresh interval.
pub(crate) fn resolve_refresh_rate_ms(
    cli_refresh_rate: Option<u64>,
    config_refresh_rate: Option<u64>,
    dashboard_refresh_rate: Option<u64>,
) -> u64 {
    cli_refresh_rate
        .or(config_refresh_rate)
        .or(dashboard_refresh_rate)
        .unwrap_or(1000)
}

/// Annotation source flags as supplied on the command line.
#[derive(Debug, Default)]
pub(crate) struct AnnotationCliSource {
    pub(crate) file: Option<PathBuf>,
    pub(crate) program: Option<String>,
    pub(crate) args: Vec<String>,
    pub(crate) timeout: Option<String>,
}

/// Resolves one annotation source from CLI flags and configuration, rejecting
/// conflicting sources within a layer and malformed command settings.
pub(crate) fn resolve_annotation_source(
    cli: AnnotationCliSource,
    config_file: Option<PathBuf>,
    config_command: Option<AnnotationCommandConfig>,
) -> Result<Option<AnnotationSourceConfig>> {
    if config_file.is_some() && config_command.is_some() {
        bail!("annotations_file and annotations_command cannot both be configured");
    }
    if cli.file.is_some() && cli.program.is_some() {
        bail!("--annotations-file and --annotations-command cannot be combined");
    }
    if cli.program.is_none() && (!cli.args.is_empty() || cli.timeout.is_some()) {
        bail!("annotation command arguments and timeout require --annotations-command");
    }

    if let Some(path) = cli.file {
        return Ok(Some(AnnotationSourceConfig::File(config::expand_path(
            &path,
        ))));
    }
    if let Some(program) = cli.program {
        let timeout = match cli.timeout {
            Some(value) => humantime::parse_duration(&value)
                .with_context(|| "--annotations-command-timeout")?,
            None => crate::annotations::DEFAULT_COMMAND_TIMEOUT,
        };
        validate_annotation_command(&program, timeout)?;
        return Ok(Some(AnnotationSourceConfig::Command(
            AnnotationCommandConfig {
                program,
                args: cli.args,
                timeout,
            },
        )));
    }

    if let Some(command) = config_command {
        validate_annotation_command(&command.program, command.timeout)?;
        return Ok(Some(AnnotationSourceConfig::Command(command)));
    }
    Ok(config_file.map(|path| AnnotationSourceConfig::File(config::expand_path(&path))))
}

fn validate_annotation_command(program: &str, timeout: Duration) -> Result<()> {
    if program.trim().is_empty() {
        bail!("annotation command program must not be empty");
    }
    if timeout.is_zero() {
        bail!("annotation command timeout must be greater than zero");
    }
    Ok(())
}

/// Everything startup needs to construct one live dashboard.
pub(crate) struct DashboardStartup {
    pub(crate) spec: DashboardSpec,
    pub(crate) variables: HashMap<String, String>,
    pub(crate) variable_declarations: VariableDeclarations,
    pub(crate) overrides: HashMap<String, String>,
    pub(crate) refresh_every_ms: u64,
}

/// Loads the configured dashboards (or one flat default dashboard) and
/// resolves their variable inputs and refresh cadence. Diagnostics are printed
/// here so the composition root receives only ready-to-construct records.
pub(crate) fn build_dashboard_specs(
    dashboard_paths: &[PathBuf],
    config_vars: Option<HashMap<String, String>>,
    cli_vars: &[(String, String)],
    refresh_rate_override: Option<u64>,
    default_panels: Vec<crate::app::PanelRuntime>,
) -> Result<Vec<DashboardStartup>> {
    let dashboards = if dashboard_paths.is_empty() {
        Vec::new()
    } else {
        dashboard_paths
            .iter()
            .map(|path| {
                grafana::load_grafana_dashboard(path)
                    .with_context(|| format!("failed to load dashboard `{}`", path.display()))
            })
            .collect::<Result<Vec<_>>>()?
    };

    let mut startups = Vec::with_capacity(dashboards.len().max(1));
    if dashboards.is_empty() {
        let mut vars = HashMap::new();
        merge_user_vars(&mut vars, config_vars.clone(), cli_vars);
        let panels = default_panels;
        startups.push(DashboardStartup {
            spec: DashboardSpec {
                title: "grafatui".to_string(),
                panels: panels.iter().map(|panel| panel.spec.clone()).collect(),
                layout: crate::dashboard::DashboardLayout::flat(panels.len()),
                ..DashboardSpec::default()
            },
            variables: vars,
            variable_declarations: VariableDeclarations::default(),
            overrides: HashMap::new(),
            refresh_every_ms: resolve_refresh_rate_ms(refresh_rate_override, None, None),
        });
        return Ok(startups);
    }

    for mut imported in dashboards {
        let import = build_import_context(&mut imported, config_vars.clone(), cli_vars);
        print_import_diagnostics(&import.diagnostics);
        let refresh_every_ms =
            resolve_refresh_rate_ms(refresh_rate_override, None, imported.spec.refresh_rate_ms);
        let mut overrides = HashMap::new();
        merge_user_vars(&mut overrides, config_vars.clone(), cli_vars);
        let mut spec = imported.spec;
        spec.title = format!("{} (imported)", spec.title);
        startups.push(DashboardStartup {
            variables: spec.initial_values.clone(),
            variable_declarations: spec.variables.clone(),
            spec,
            overrides,
            refresh_every_ms,
        });
    }
    Ok(startups)
}

#[derive(Debug)]
struct ImportContext {
    diagnostics: Vec<grafana::ImportDiagnostic>,
}

#[derive(Debug, Serialize)]
pub(crate) struct ImportValidationSummary {
    #[serde(skip_serializing_if = "Option::is_none")]
    source: Option<PathBuf>,
    title: String,
    panel_count: usize,
    diagnostics: Vec<grafana::ImportDiagnostic>,
}

/// Validates an imported dashboard without connecting to Prometheus.
pub(crate) fn validate_dashboard_import(
    mut dashboard: grafana::ImportedDashboard,
    config_vars: Option<HashMap<String, String>>,
    cli_vars: &[(String, String)],
) -> ImportValidationSummary {
    let import_context = build_import_context(&mut dashboard, config_vars, cli_vars);
    ImportValidationSummary {
        source: None,
        title: dashboard.spec.title,
        panel_count: dashboard.spec.panels.len(),
        diagnostics: import_context.diagnostics,
    }
}

pub(crate) fn with_source(
    mut summary: ImportValidationSummary,
    source: PathBuf,
) -> ImportValidationSummary {
    summary.source = Some(source);
    summary
}

fn build_import_context(
    dashboard: &mut grafana::ImportedDashboard,
    config_vars: Option<HashMap<String, String>>,
    cli_vars: &[(String, String)],
) -> ImportContext {
    merge_user_vars(&mut dashboard.spec.initial_values, config_vars, cli_vars);
    let mut diagnostics = dashboard.diagnostics.clone();
    diagnostics.extend(grafana::variable_diagnostics(dashboard));
    ImportContext { diagnostics }
}

/// Applies config and CLI variable overrides, returning the pinned names.
fn merge_user_vars(
    vars: &mut HashMap<String, String>,
    config_vars: Option<HashMap<String, String>>,
    cli_vars: &[(String, String)],
) -> HashSet<String> {
    let mut pinned_vars = HashSet::new();
    if let Some(config_vars) = config_vars {
        for (k, v) in config_vars {
            pinned_vars.insert(k.clone());
            vars.insert(k, v);
        }
    }
    for (k, v) in cli_vars {
        pinned_vars.insert(k.clone());
        vars.insert(k.clone(), v.clone());
    }
    pinned_vars
}

fn print_import_diagnostics(diagnostics: &[grafana::ImportDiagnostic]) {
    if diagnostics.is_empty() {
        return;
    }
    eprintln!(
        "Grafana import diagnostics: {} warning(s)",
        diagnostics.len()
    );
    for diagnostic in diagnostics {
        eprintln!(
            "warning[grafana.import.{}] {}: {}",
            diagnostic.code, diagnostic.path, diagnostic.message
        );
    }
}

/// Prints `--validate` output in the requested format, failing in strict mode
/// when any dashboard produced warnings.
pub(crate) fn print_validation_summaries(
    summaries: &[ImportValidationSummary],
    format: ValidateFormat,
    strict: bool,
) -> Result<()> {
    let warning_count = summaries
        .iter()
        .map(|summary| summary.diagnostics.len())
        .sum::<usize>();
    match format {
        ValidateFormat::Text => {
            for summary in summaries {
                if !summary.diagnostics.is_empty() {
                    if let Some(source) = &summary.source {
                        eprintln!("Dashboard source: {}", source.display());
                    }
                    print_import_diagnostics(&summary.diagnostics);
                }
                println!(
                    "Grafana dashboard is importable: {} ({} panel(s)){}",
                    summary.title,
                    summary.panel_count,
                    summary.source.as_ref().map_or_else(String::new, |source| {
                        format!(" from {}", source.display())
                    })
                );
            }
        }
        ValidateFormat::Json => {
            if summaries.len() == 1 {
                println!("{}", serde_json::to_string_pretty(&summaries[0])?);
            } else {
                println!("{}", serde_json::to_string_pretty(summaries)?);
            }
        }
    }
    if strict && warning_count > 0 {
        bail!("validation failed with {warning_count} warning(s)");
    }
    Ok(())
}

/// Signals asking Grafatui to stop: SIGINT, and on Unix SIGTERM or SIGHUP.
///
/// Handlers are installed when this is created, replacing the default action
/// of killing the process outright. Stopping through `recv` instead drops the
/// running refresh, so annotation provider processes are killed and the
/// terminal is restored.
pub(crate) struct ShutdownSignals {
    #[cfg(unix)]
    signals: Vec<tokio::signal::unix::Signal>,
}

impl ShutdownSignals {
    pub(crate) fn register() -> Self {
        #[cfg(unix)]
        {
            use tokio::signal::unix::{SignalKind, signal};
            Self {
                signals: [
                    SignalKind::interrupt(),
                    SignalKind::terminate(),
                    SignalKind::hangup(),
                ]
                .into_iter()
                .filter_map(|kind| signal(kind).ok())
                .collect(),
            }
        }
        #[cfg(not(unix))]
        {
            Self {}
        }
    }

    /// Resolves when any of the signals arrives. Cancel-safe.
    pub(crate) async fn recv(&mut self) {
        #[cfg(unix)]
        {
            let received = self
                .signals
                .iter_mut()
                .map(|signal| Box::pin(signal.recv()));
            if received.len() == 0 {
                return std::future::pending().await;
            }
            futures::future::select_all(received).await;
        }
        #[cfg(not(unix))]
        {
            let _ = tokio::signal::ctrl_c().await;
        }
    }
}

/// Raw mode, the alternate screen, and mouse capture, undone when dropped.
pub(crate) struct TerminalGuard;

impl TerminalGuard {
    pub(crate) fn enter() -> Result<Self> {
        crossterm::terminal::enable_raw_mode()?;
        let guard = Self;
        execute!(
            std::io::stdout(),
            EnterAlternateScreen,
            crossterm::event::EnableMouseCapture
        )?;
        Ok(guard)
    }
}

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        restore_terminal();
    }
}

/// Restores the terminal, continuing past individual failures so one failing
/// step cannot leave the others undone.
pub(crate) fn restore_terminal() {
    let _ = disable_raw_mode();
    let _ = execute!(
        std::io::stdout(),
        LeaveAlternateScreen,
        crossterm::event::DisableMouseCapture,
        crossterm::cursor::Show
    );
}

/// Restores the terminal before the default panic message is printed.
pub(crate) fn install_terminal_panic_hook() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        restore_terminal();
        previous(info);
    }));
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;

    #[test]
    fn tls_cli_options_override_config_one_by_one() {
        let args = Args::parse_from(["grafatui", "--client-cert", "~/cli-client.pem"]);
        let configured = prom::TlsFiles {
            ca_cert: Some("/etc/grafatui/ca.pem".into()),
            client_cert: Some("/etc/grafatui/client.pem".into()),
            client_key: Some("~/config-client.key".into()),
        };

        let resolved = resolve_tls_files(&args, configured);

        assert_eq!(resolved.ca_cert, Some("/etc/grafatui/ca.pem".into()));
        assert_eq!(
            resolved.client_cert,
            Some(config::expand_path(std::path::Path::new(
                "~/cli-client.pem"
            )))
        );
        assert_eq!(
            resolved.client_key,
            Some(config::expand_path(std::path::Path::new(
                "~/config-client.key"
            )))
        );
    }

    #[test]
    #[ignore = "requires a real PTY"]
    fn terminal_guard_restores_after_application_error() {
        assert!(!crossterm::terminal::is_raw_mode_enabled().unwrap());
        let result: Result<()> = (|| {
            let _guard = TerminalGuard::enter()?;
            anyhow::bail!("controlled application error")
        })();

        assert_eq!(
            result.unwrap_err().to_string(),
            "controlled application error"
        );
        assert!(!crossterm::terminal::is_raw_mode_enabled().unwrap());
    }

    #[test]
    #[ignore = "requires a real PTY"]
    fn terminal_guard_restores_during_unwind() {
        assert!(!crossterm::terminal::is_raw_mode_enabled().unwrap());
        install_terminal_panic_hook();

        let panic = std::panic::catch_unwind(|| {
            let _guard = TerminalGuard::enter().unwrap();
            panic!("controlled terminal panic");
        });

        assert!(panic.is_err());
        assert!(!crossterm::terminal::is_raw_mode_enabled().unwrap());
    }

    fn temp_config_path(name: &str) -> PathBuf {
        let suffix = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!(
            "grafatui-{name}-{}-{suffix}.toml",
            std::process::id()
        ))
    }

    #[test]
    fn startup_config_loader_propagates_parse_errors() {
        let path = temp_config_path("malformed-startup-config");
        std::fs::write(
            &path,
            "[annotations_command]\nprogram = \"./provider\"\ntimeout = \"soon\"\n",
        )
        .unwrap();

        let result = load_startup_config(Some(path.clone()));

        std::fs::remove_file(path).unwrap();
        assert!(result.is_err());
    }

    #[test]
    fn test_resolve_refresh_rate_precedence() {
        assert_eq!(
            resolve_refresh_rate_ms(Some(2000), Some(3000), Some(4000)),
            2000
        );
        assert_eq!(resolve_refresh_rate_ms(None, Some(3000), Some(4000)), 3000);
        assert_eq!(resolve_refresh_rate_ms(None, None, Some(4000)), 4000);
        assert_eq!(resolve_refresh_rate_ms(None, None, None), 1000);
    }

    #[test]
    fn annotation_source_cli_command_replaces_complete_toml_source() {
        let resolved = resolve_annotation_source(
            AnnotationCliSource {
                program: Some("./cli-provider".into()),
                args: vec!["cli".into()],
                timeout: Some("2s".into()),
                ..AnnotationCliSource::default()
            },
            Some("config.jsonl".into()),
            None,
        )
        .unwrap();

        assert_eq!(
            resolved,
            Some(AnnotationSourceConfig::Command(AnnotationCommandConfig {
                program: "./cli-provider".into(),
                args: vec!["cli".into()],
                timeout: Duration::from_secs(2),
            },))
        );
    }

    #[test]
    fn annotation_source_rejects_invalid_same_layer_configuration() {
        let toml_command = AnnotationCommandConfig {
            program: "./config-provider".into(),
            args: vec![],
            timeout: Duration::from_secs(10),
        };
        assert!(
            resolve_annotation_source(
                AnnotationCliSource::default(),
                Some("events.jsonl".into()),
                Some(toml_command),
            )
            .is_err()
        );
        assert!(
            resolve_annotation_source(
                AnnotationCliSource {
                    program: Some("   ".into()),
                    ..AnnotationCliSource::default()
                },
                None,
                None,
            )
            .is_err()
        );
        assert!(
            resolve_annotation_source(
                AnnotationCliSource {
                    program: Some("./provider".into()),
                    timeout: Some("0s".into()),
                    ..AnnotationCliSource::default()
                },
                None,
                None,
            )
            .is_err()
        );
    }

    #[test]
    fn annotation_source_returns_none_when_unconfigured() {
        assert_eq!(
            resolve_annotation_source(AnnotationCliSource::default(), None, None).unwrap(),
            None
        );
    }

    #[test]
    fn annotation_source_cli_file_replaces_toml_command() {
        let resolved = resolve_annotation_source(
            AnnotationCliSource {
                file: Some("cli.jsonl".into()),
                ..AnnotationCliSource::default()
            },
            None,
            Some(AnnotationCommandConfig {
                program: "./config-provider".into(),
                args: vec!["config".into()],
                timeout: Duration::from_secs(10),
            }),
        )
        .unwrap();

        assert_eq!(
            resolved,
            Some(AnnotationSourceConfig::File("cli.jsonl".into()))
        );
    }

    #[test]
    fn annotation_source_uses_toml_command_without_cli_source() {
        let command = AnnotationCommandConfig {
            program: "./config-provider".into(),
            args: vec!["config".into()],
            timeout: Duration::from_secs(3),
        };

        assert_eq!(
            resolve_annotation_source(AnnotationCliSource::default(), None, Some(command.clone()))
                .unwrap(),
            Some(AnnotationSourceConfig::Command(command))
        );
    }

    #[test]
    fn annotation_source_rejects_malformed_cli_timeout() {
        assert!(
            resolve_annotation_source(
                AnnotationCliSource {
                    program: Some("./provider".into()),
                    timeout: Some("soon".into()),
                    ..AnnotationCliSource::default()
                },
                None,
                None,
            )
            .is_err()
        );
    }

    #[test]
    fn test_validate_dashboard_import_adds_variable_diagnostics_without_prometheus() {
        let json = r#"{
            "title": "Validate",
            "panels": [
                {
                    "type": "timeseries",
                    "title": "CPU",
                    "targets": [
                        { "expr": "up{job=\"$job\", cluster=\"$cluster\"}" }
                    ]
                }
            ]
        }"#;
        let path = std::env::temp_dir().join("grafatui-validate-helper-test.json");
        std::fs::write(&path, json).unwrap();
        let dashboard = grafana::load_grafana_dashboard(&path).unwrap();
        std::fs::remove_file(path).unwrap();

        let summary =
            validate_dashboard_import(dashboard, None, &[("job".to_string(), "node".to_string())]);

        assert_eq!(summary.title, "Validate");
        assert_eq!(summary.panel_count, 1);
        assert_eq!(summary.diagnostics.len(), 1);
        assert_eq!(summary.diagnostics[0].code, "unresolved_variable");
        assert!(summary.diagnostics[0].message.contains("$cluster"));
    }

    #[test]
    fn test_merge_user_vars_applies_config_and_cli_overrides() {
        let mut vars = HashMap::new();
        vars.insert("job".to_string(), "dashboard".to_string());
        let mut config_vars = HashMap::new();
        config_vars.insert("job".to_string(), "config".to_string());
        config_vars.insert("instance".to_string(), "config-instance".to_string());

        let pinned = merge_user_vars(
            &mut vars,
            Some(config_vars),
            &[("job".to_string(), "cli".to_string())],
        );

        assert_eq!(vars.get("job"), Some(&"cli".to_string()));
        assert_eq!(vars.get("instance"), Some(&"config-instance".to_string()));
        assert!(pinned.contains("job"));
        assert!(pinned.contains("instance"));
    }
}
