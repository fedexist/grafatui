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

- Prometheus range and instant queries with async fetching.
- Bounded Prometheus responses, retry classification, range-query deduplication, and a bounded result cache.
- Grafana Classic JSON and V2 Resource JSON/YAML import for graph, timeseries, stat, gauge, bar gauge, table, and heatmap panels, including interactive nested rows and tabs.
- Template variables, Grafana built-in PromQL variables, legend formatting, thresholds, and grid layout support.
- Grafana timeseries draw styles for lines, points, bars, area fill, hidden axes, and per-panel grid visibility.
- Keyboard-first navigation, row/tab/panel search, interactive rows and tabs, fullscreen mode, mouse selection, and value inspection.
- SVG/PNG export and changed-frame recording bundles.
- TOML configuration and built-in themes.
- Read-only external file or command-backed JSONL point annotations with panel targeting, tag filtering, and navigable cluster details.
- Best-effort terminal restoration and recording finalization on normal quit, errors, Ctrl-C, and Unix SIGTERM/SIGHUP.

## Documentation

- [User guide](https://fedexist.github.io/grafatui/)
- [Installation](https://fedexist.github.io/grafatui/installation.html)
- [Quick start](https://fedexist.github.io/grafatui/quick-start.html)
- [Configuration](https://fedexist.github.io/grafatui/configuration.html)
- [External annotations](https://fedexist.github.io/grafatui/annotations.html)
- [Grafana dashboard import](https://fedexist.github.io/grafatui/grafana-dashboard-import.html)
- [Grafana compatibility matrix](https://fedexist.github.io/grafatui/grafana-compatibility.html)
- [Examples](examples/README.md)

Rust API documentation is available on [docs.rs](https://docs.rs/grafatui).

## Common Commands

```bash
# Import a Grafana dashboard
grafatui --prometheus-url http://localhost:9090 --grafana-json ./dashboard.json

# Override Grafana template variables
grafatui --grafana-json ./dash.json --var job=node --var instance=server-01

# Use a theme
grafatui --theme tokyo-night

# Overlay read-only JSONL point events
grafatui --grafana-json ./dashboard.json --annotations-file ./events.jsonl

# Query read-only annotations through a command provider
grafatui --grafana-json ./dashboard.json --annotations-command ./target/debug/examples/git_annotation_provider --annotations-command-arg=.

# Generate shell completions or a man page
grafatui completions zsh
grafatui man
```

Grafana 13 users can import an exact `dashboard.grafana.app/v2` JSON or YAML resource
with recursive `GridLayout`, `RowsLayout`, `TabsLayout`, and `AutoGridLayout`
containers. AutoGrid supports responsive columns, `fillScreen` row growth, and table content fitting with minimum/maximum heights, row matching, and panel-body scrolling; see the
[compatibility matrix](docs/grafana-compatibility.md#static-autogrid-sizing)
for sizing options and deferred features. AutoGrid item repeats and scoped variables are supported. AutoGrid item conditions support scoped variables, query data and time ranges. Library panels and
row/tab conditional rendering remain unsupported; export **Model: Classic** under **Export as
code → Advanced options** for those dashboards. See the
[dashboard import guide](https://fedexist.github.io/grafatui/grafana-dashboard-import.html)
for the current format requirements.

## Contributing

Contributions are welcome. See [CONTRIBUTING.md](CONTRIBUTING.md) for contribution guidelines and [DEVELOPMENT.md](DEVELOPMENT.md) for local development notes.

## License

Licensed under the Apache License, Version 2.0. See [LICENSE](LICENSE) for details.

Copyright 2025 Federico D'Ambrosio
