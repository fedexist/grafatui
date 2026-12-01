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

#![forbid(unsafe_code)]

mod annotations;
mod app;
mod bootstrap;
mod cli;
mod config;
mod dashboard;
mod export;
mod grafana;
mod prom;
mod runtime;
mod ui;

use anyhow::{Context, Result, bail};
use clap::Parser;
use cli::Args;
use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;
use std::time::Duration;

/// Main entry point for the Grafatui application.
#[tokio::main]
async fn main() -> Result<()> {
    tokio::task::LocalSet::new().run_until(run()).await
}

/// Composition root: parse arguments and wire startup decisions into the
/// runtime. Cohesive startup work lives in `bootstrap`.
async fn run() -> Result<()> {
    let args = Args::parse();

    if let Some(cmd) = args.command {
        match cmd {
            cli::Commands::Completions { shell } => {
                use clap::CommandFactory;
                clap_complete::generate(
                    shell,
                    &mut Args::command(),
                    "grafatui",
                    &mut std::io::stdout(),
                );
            }
            cli::Commands::Man => {
                use clap::CommandFactory;
                let man = clap_mangen::Man::new(Args::command());
                man.render(&mut std::io::stdout())?;
            }
        }
        return Ok(());
    }

    let config = bootstrap::load_startup_config(args.config.clone())?;
    let dashboard_paths = if args.grafana_json.is_empty() {
        config.grafana_json.into_iter().collect::<Vec<_>>()
    } else {
        args.grafana_json.clone()
    }
    .into_iter()
    .map(|path| config::expand_path(&path))
    .collect::<Vec<_>>();

    if args.validate {
        if dashboard_paths.is_empty() {
            bail!("--validate requires --grafana-json or grafana_json in config");
        }
        let mut summaries = Vec::with_capacity(dashboard_paths.len());
        for path in &dashboard_paths {
            let dashboard = grafana::load_grafana_dashboard(path)
                .with_context(|| format!("failed to load dashboard `{}`", path.display()))?;
            let summary =
                bootstrap::validate_dashboard_import(dashboard, config.vars.clone(), &args.var);
            summaries.push(bootstrap::with_source(summary, path.clone()));
        }
        bootstrap::print_validation_summaries(&summaries, args.format, args.strict)?;
        return Ok(());
    }

    let tls = bootstrap::resolve_tls_files(&args, config.tls);
    let annotation_source = bootstrap::resolve_annotation_source(
        bootstrap::AnnotationCliSource {
            file: args.annotations_file,
            program: args.annotations_command,
            args: args.annotations_command_arg,
            timeout: args.annotations_command_timeout,
        },
        config.annotations_file,
        config.annotations_command,
    )?;

    let prometheus_url = args
        .prometheus_url
        .or(config.prometheus_url)
        .unwrap_or_else(|| "http://localhost:9090".to_string());
    let range_str = args
        .range
        .or(config.time_range)
        .unwrap_or_else(|| "5m".to_string());
    let range = bootstrap::parse_duration(&range_str).context("--range")?;
    let step_policy =
        app::resolve_step_policy(args.step.as_deref(), config.step.as_deref()).context("--step")?;
    let scrape_interval = match args.scrape_interval.or(config.scrape_interval) {
        Some(text) => bootstrap::parse_duration(&text).context("--scrape-interval")?,
        None => app::DEFAULT_SCRAPE_INTERVAL,
    };
    if scrape_interval.is_zero() {
        bail!("--scrape-interval must be greater than zero");
    }

    let export_dir = args
        .export_dir
        .or(config.export_dir)
        .map(|p| config::expand_path(&p))
        .unwrap_or_else(|| std::path::PathBuf::from("./grafatui-exports"));
    let export_format = args
        .export_format
        .or(config.export_format)
        .unwrap_or_default();
    let record_max_frames = args
        .record_max_frames
        .or(config.record_max_frames)
        .unwrap_or(300);
    let autogrid_enabled = config.autogrid.unwrap_or(true);
    let autogrid_color = args
        .autogrid_color
        .or(config.autogrid_color)
        .map(|color| grafana::parse_grafana_color(&color))
        .filter(|color| *color != ratatui::style::Color::Reset)
        .unwrap_or(ratatui::style::Color::DarkGray);

    let theme_name = args
        .theme
        .or(config.theme)
        .unwrap_or_else(|| "default".to_string());
    let theme = app::Theme::from_str(&theme_name);
    let marker_name = args
        .threshold_marker
        .or(config.threshold_marker)
        .unwrap_or_else(|| "dashed-line".to_string());
    let refresh_rate_override = args.refresh_rate.or(config.refresh_rate);

    // Startup error ordering matches base: bad TLS material preempts dashboard
    // loading; dashboard load errors preempt invalid export options.
    let prom = prom::PromClient::with_tls(prometheus_url, &tls)?;

    let startups = bootstrap::build_dashboard_specs(
        &dashboard_paths,
        config.vars.clone(),
        &args.var,
        refresh_rate_override,
        app::default_queries(args.query.clone()),
    )?;

    let export_options = export::ExportOptions {
        dir: export_dir,
        format: export_format,
        record_max_frames,
    }
    .validate()?;

    let mut app_states = Vec::with_capacity(startups.len());
    for startup in startups {
        let runtime_config = app::RuntimeConfig {
            prometheus: prom.clone(),
            range,
            step_policy,
            refresh_every: Duration::from_millis(startup.refresh_every_ms),
            theme: theme.clone(),
            threshold_marker: marker_name.clone(),
            autogrid_enabled,
            autogrid_color,
            scrape_interval,
            variable_declarations: startup.variable_declarations,
            initial_values: startup.variables,
            variable_overrides: startup.overrides,
        };
        let mut state = app::AppState::new(
            runtime_config,
            startup.spec,
            annotations::AnnotationState::from_source(annotation_source.clone()),
        );
        state.configure_dynamic();
        app_states.push(state);
    }

    let mut workspace = runtime::DashboardWorkspace::new(app_states, export_options);
    // Signals are handled from here on, so stopping during any refresh still
    // cancels the in-flight providers and restores the terminal.
    let mut shutdown = bootstrap::ShutdownSignals::register();

    bootstrap::install_terminal_panic_hook();
    let guard = bootstrap::TerminalGuard::enter()?;
    let mut terminal = Terminal::new(CrosstermBackend::new(std::io::stdout()))?;

    let res = tokio::select! {
        res = runtime::run_app(
            &mut terminal,
            &mut workspace,
            Duration::from_millis(args.tick_rate),
        ) => res,
        () = shutdown.recv() => Ok(()),
    };
    // Save a recording however the session ended; this is a no-op when the
    // event loop already saved it on quit.
    let finalized = workspace.finalize_recordings();

    drop(guard);
    res.and(finalized)
}
