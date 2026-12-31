<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset=".github/assets/logo-dark.svg">
    <img src=".github/assets/logo-light.svg" alt="Grafatui" width="540">
  </picture>
</p>

<p align="center">
  <strong>Your Grafana dashboards, in the terminal.</strong><br>
  Explore Prometheus metrics over SSH.
</p>

<p align="center">
  <a href="https://crates.io/crates/grafatui"><img src="https://img.shields.io/crates/v/grafatui.svg" alt="Crates.io"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-Apache_2.0-blue.svg" alt="Apache 2.0 license"></a>
  <a href="https://cli.masoko.net/tools/grafatui/"><img src="https://cli.masoko.net/badge/grafatui.svg" alt="grafatui on The Terminal Index"></a>
</p>

<p align="center">
  <a href="#quick-start">Install</a> ·
  <a href="https://fedexist.github.io/grafatui/">User guide</a> ·
  <a href="https://fedexist.github.io/grafatui/grafana-dashboard-import.html">Import a dashboard</a>
</p>

[![Grafatui in the Dracula theme showing synthetic traffic, expanding the requests panel and inspecting a spike](.github/assets/demo.gif)](.github/assets/demo.gif)

<p align="center">
  <kbd>j</kbd> <kbd>k</kbd> Navigate &nbsp;
  <kbd>f</kbd> Fullscreen &nbsp;
  <kbd>V</kbd> Variables &nbsp;
  <kbd>v</kbd> Inspect &nbsp;
  <kbd>q</kbd> Quit
</p>

<p align="center">
  <a href=".github/assets/inspect.png"><img src=".github/assets/inspect.png" alt="Inspect a traffic spike in fullscreen" width="49%"></a>
  <a href=".github/assets/workers.png"><img src=".github/assets/workers.png" alt="Compare CPU load by worker in a bar gauge and table" width="49%"></a>
</p>

<p align="center">
  <a href=".github/assets/inspect.png">Inspect a traffic spike</a> ·
  <a href=".github/assets/workers.png">Compare CPU by worker</a>
</p>

<p align="center">
  <a href="https://terminaltrove.com/grafatui/"><img src="https://cdn.terminaltrove.com/media/badges/tool_of_the_week/svg/terminal_trove_tool_of_the_week_gold_on_black_bg.svg" alt="Terminal Trove Tool of the Week" width="204"></a>
</p>

## Quick Start

Install with Homebrew on macOS or Linux.

```bash
brew install fedexist/grafatui/grafatui
```

With Prometheus running at `http://localhost:9090`, launch Grafatui.

```bash
grafatui
```

Already have a Grafana dashboard? Open its exported JSON file.

```bash
grafatui --grafana-json dashboard.json
```

[Cargo and prebuilt binaries](https://fedexist.github.io/grafatui/installation.html) ·
[Remote Prometheus](https://fedexist.github.io/grafatui/quick-start.html#connect-to-prometheus)

**No Prometheus instance?** [Try the Docker demo](examples/demo/README.md) with the sample dashboard.

## Features

- **Run PromQL queries** directly against Prometheus for a single instant or a time range.
- **Import Grafana dashboards** and switch between instances or jobs without restarting Grafatui.
- **Choose a theme** for time series, stats, gauges, bar gauges, tables and heatmaps.
- **Inspect metrics** with the keyboard or mouse. Search panels, zoom in and compare values.
- **Overlay events** from a JSONL file or command to mark deployments and rollbacks on charts.
- **Export snapshots** as SVG or PNG images, or record changes as a sequence of frames.

## Explore a dashboard

Grafatui reads the layout and queries from your dashboard file. Once you
have the export, you can work without a connection to Grafana.

### Switch between servers

Press uppercase `V` in normal mode to open the [variable picker](https://fedexist.github.io/grafatui/keyboard-and-mouse.html#variable-picker).
It lists query and custom variables for the active dashboard.

If your dashboard defines `instance`, use `←` and `→` to find it. Type to filter
the list, use `↑` and `↓` to highlight a server and press `Enter` to apply.
For multi-select variables, use `Space` to check several servers first.

To keep one server selected for the whole session, pin it with `--var`.
The picker skips pinned variables.

```bash
grafatui --grafana-json dashboard.json \
  --var instance=server-01 --range 1h --theme dracula
```

### Inspect a spike

1. Press `/`, type a panel name and press `Enter` to open it fullscreen.
2. Press `v` and use `←` and `→` to compare values across series at each point.
3. Press `v` again to leave inspection mode. Use `[` and `]` to pan through
   time and `0` to return to live data.

To see whether the spike coincided with a deployment, overlay events from
a [JSONL file](examples/annotations.jsonl). Use timestamps within the visible
time range. You can also [read events from a command](https://fedexist.github.io/grafatui/annotations.html).

```bash
grafatui --grafana-json dashboard.json --annotations-file events.jsonl
```

### Share what you found

Press `e` to save the current view as an SVG. For a sequence of snapshots,
press `Ctrl+E` to start recording and press it again to stop. Grafatui saves
only the frames that change. The [export guide](https://fedexist.github.io/grafatui/exporting-and-recording.html)
covers PNG output and recording bundles.

## Grafana compatibility

Grafatui supports Classic JSON and a subset of Grafana V2 Resource JSON and
YAML.

If a panel is missing, check the export for import warnings.

```bash
grafatui --validate --grafana-json dashboard.json
```

Validation reports warnings even when the import succeeds. Add `--strict`
to make warnings fail the check in CI.

For Grafana 13 dashboards with repeated or conditional rows or tabs, try
**Export as code → Advanced options → Model → Classic** and save as JSON.
For library panels, enable **Share dashboard with another instance** when
exporting so the file includes the panel definitions.

See the [import guide](https://fedexist.github.io/grafatui/grafana-dashboard-import.html)
for export instructions and the [compatibility matrix](https://fedexist.github.io/grafatui/grafana-compatibility.html)
for supported layouts, variables and panel options.

## Documentation

- [Keyboard and mouse](https://fedexist.github.io/grafatui/keyboard-and-mouse.html) covers navigation, search and shortcuts.
- [Configuration](https://fedexist.github.io/grafatui/configuration.html) shows how to save your Prometheus URL, theme and other defaults in TOML.
- [Example dashboards](examples/README.md) show how to configure area charts, thresholds and heatmaps.
- [Shell completions and man page](https://fedexist.github.io/grafatui/installation.html#shell-completions) help you look up commands in the terminal.
- [Troubleshooting](https://fedexist.github.io/grafatui/troubleshooting.html) helps diagnose connection and display problems.

## Contributing

If a dashboard renders differently than you expect, include your terminal
dimensions and a small dashboard export in your [bug report](CONTRIBUTING.md#reporting-bugs).
Remove sensitive details from the export before sharing it.

For code changes, start with the [development guide](DEVELOPMENT.md).
The [architecture overview](docs/appendix/architecture.md) and
[Rust API docs](https://docs.rs/grafatui) describe how the project fits together.

## License

Grafatui is licensed under the [Apache License 2.0](LICENSE).

Copyright 2025 Federico D'Ambrosio
