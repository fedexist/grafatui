# Development Notes

Use this guide to run Grafatui locally, add test dashboards, and run tests.

## Testing Visualizations

### Using the Example Dashboard

The `examples/dashboards/all_visualizations.json` file contains all supported panel types. Use it to test the display with Prometheus.

If Prometheus is running, use one of these commands:

```bash
# If you have Prometheus running locally
cargo run -- --grafana-json examples/dashboards/all_visualizations.json

# Or connect to a remote Prometheus
cargo run -- --grafana-json examples/dashboards/all_visualizations.json --prometheus-url http://your-prometheus:9090
```

To start a local Prometheus instance with Docker, use these commands:

```bash
# Download and run Prometheus locally for testing
docker run -p 9090:9090 prom/prometheus

# Then in another terminal:
cargo run -- --grafana-json examples/dashboards/all_visualizations.json
```

### Panel Types Tested

The example dashboard includes these panel types:

1. Graph: Time-series line chart
2. Gauge: Single value progress bar
3. Stat: Big number + sparkline
4. Bar Gauge: Comparative bars
5. Table: Tabular data view
6. Heatmap: Color-coded intensity grid

### Creating Test Dashboards

For a feature that needs a test dashboard, follow these steps:

1. Store the dashboard in `examples/dashboards/`.
2. Use a descriptive filename, for example, `feature_name_test.json`.
3. Document the dashboard in `examples/README.md`.
4. Use realistic Prometheus queries that work with `prometheus_http_*` metrics.

### UI/UX Example Rule

For each new UI/UX feature, update an existing example or add one. Each example
must work with the bundled mock/demo environment.

## Architecture and Project Structure

Read the [architecture appendix](docs/appendix/architecture.md) before choosing
where to add code. It explains module responsibilities, dependencies, and the
refresh flow. The diagram shows how the parts connect. The appendix appears at
the end of the user guide.

Coding agents follow [AGENTS.md](AGENTS.md). For Rust changes and architecture
reviews, use the local [deslop-please skill](.agents/skills/deslop-please/SKILL.md).

## Running Tests

```bash
# Run all unit tests
cargo test

# Run tests with output
cargo test -- --nocapture

# Run specific test
cargo test test_calculate_y_bounds

# Build optimized release
cargo build --release
```

## Code Style

- Use `rustfmt` for formatting: `cargo fmt`
- Check lints: `cargo clippy`
- Document public APIs with doc comments (`///`)
- Keep functions focused and under 100 lines when possible

## Architectural Checks

For Rust changes and architecture reviews, run `deslop-please` from the Cargo
workspace root. The tool must be installed and available on `PATH`. During a
change, you can run it on one module. Before completing the change, run it on the
full workspace:

```sh
deslop-please grafatui::app
deslop-please
cargo fmt --check
cargo clippy --all-targets -- -D warnings
```

Fix findings that your change introduces. Report existing findings separately.
Correct the design instead of suppressing findings, adding modules that only
forward calls, or splitting files to meet a size limit. Run the relevant behavior
tests as well.

If you move a responsibility or change a dependency, update the architecture
appendix and its diagram in the same diff. For documentation-only changes, build
the docs and make sure that local links work.
