# Grafana Dashboard JSON Compatibility

This document provides a comprehensive feature-parity table between the
[Grafana dashboard JSON models](https://grafana.com/docs/grafana/latest/visualizations/dashboards/build-dashboards/view-dashboard-json-model/)
and what Grafatui currently supports.

> **Snapshot**: Development after v0.1.19. The roadmap prioritizes Grafana parity first,
> then user-visible product value. See the [roadmap](https://github.com/fedexist/grafatui/blob/main/ROADMAP.md) for milestone
> slices built from this compatibility ladder.

**Legend**:
- ✅ **Supported** — Fully implemented and working
- 🔶 **Partial** — Partially implemented or with limitations
- ❌ **Not Implemented** — Recognized but not yet functional
- ⛔ **Not Applicable** — Cannot be implemented in a TUI context (e.g., browser-only features)

---

## Dashboard Schema Models

Grafatui imports the non-resource Classic JSON model and recursive `GridLayout`,
`RowsLayout`, `TabsLayout`, and `AutoGridLayout` containers from the V2 Resource JSON model. In Grafana 13, use
**Export as code → Advanced options → Model: Classic** as the fallback for
unsupported advanced V2 dashboards. See the
[dashboard import guide](grafana-dashboard-import.md) for detailed steps.

| Model | Status | Notes |
|---|---|---|
| Classic JSON | ✅ Supported | Accepted by `--grafana-json`; the remaining tables describe support for its fields |
| V1 Resource JSON | ❌ Not Implemented | The Kubernetes-style `dashboard.grafana.app/v1` resource envelope is not accepted |
| V2 Resource JSON | 🔶 Partial | Exact `dashboard.grafana.app/v2` resources with recursive grid, row, tab, and AutoGrid layouts are supported |
| V2 Resource YAML | 🔶 Partial | The same V2 subset, read from `.yaml`/`.yml` files |

### V2 Resource Subset

| V2 field or behavior | Status | Notes |
|---|---|---|
| Exact `apiVersion: dashboard.grafana.app/v2` | ✅ Supported | Other resource versions are rejected |
| Grafana 13 **Export as code** and API output | ✅ Supported | Absent or `null` lists and objects (`links`, `transformations`, `options`, `overrides`, `variables`, …) are treated as empty, as Grafana's API serializes them |
| **Share dashboard with another instance** exports | ✅ Supported | Queries without a `datasource` use the configured Prometheus; cleared query variable selections resolve dynamically |
| `spec.layout.kind: GridLayout` | ✅ Supported | `GridLayoutItem` coordinates map to Grafatui's fixed 24-column grid |
| `spec.layout.kind: RowsLayout` | ✅ Supported | Nested grid, row, tab, and AutoGrid children preserve row titles, nesting, collapsed state, and hidden-header transparency |
| `spec.layout.kind: TabsLayout` | ✅ Supported | Nested grid, row, tab, and AutoGrid children preserve titles and show one active tab per group |
| `data.spec.queryOptions` `interval`, `maxDataPoints` | ✅ Supported | As for Classic panel `interval` and `maxDataPoints`; a query's `interval` sets its min step |
| Inline `Panel` elements | ✅ Supported | Supported panel visualization groups map through the Classic-equivalent importer |
| Prometheus `PanelQuery` queries | ✅ Supported | `prometheus`, `grafana-amazonprometheus-datasource`, and `grafana-azureprometheus-datasource` query groups are imported; other datasources emit import diagnostics and are skipped |
| `RowsLayoutRow.spec.fillScreen` | ⛔ Not Applicable | Accepted and ignored; terminal rows size to their content |
| Top-level `spec.variables` | 🔶 Partial | Supported variable kinds map to Grafatui variables; unsupported kinds emit diagnostics |
| `spec.variables[].spec.refresh` | ✅ Supported | `never`, `onDashboardLoad`, and `onTimeRangeChanged` control initial and manual/time-range resolution |
| `spec.timeSettings.autoRefresh` | ✅ Supported | Used as the dashboard refresh interval |
| `vizConfig.spec.fieldConfig` | 🔶 Partial | The supported Classic-equivalent field configuration subset applies |
| `AutoGridLayout` | ✅ Supported | Ordered panels at root or inside rows/tabs; responsive columns, fillScreen, table content fitting, minimum/maximum heights and row matching share TUI, hit-test, scroll, and export geometry; repeats and conditional visibility use scoped variables |
| Repeated grid items and row repeat | ❌ Not Implemented | Rejected as fatal import errors |
| Row/tab local variables | 🔶 Partial | Supported variable kinds retain scopes for descendant panel queries, AutoGrid repeats and predicates; a newly visible scope resolves its variables once |
| AutoGrid item conditional rendering | ✅ Supported | Variable, query-data and time-range conditions; AND/OR and show/hide composition |
| Row/tab conditional rendering | ❌ Not Implemented | Deferred V2 feature |
| `LibraryPanel` elements | ❌ Not Implemented | Exports reference library panels by uid only; they are skipped with a diagnostic. Export with **Share dashboard with another instance** enabled to inline them |

### Static AutoGrid sizing

Stages 1–3 support `AutoGridLayoutItem` panel references in source order, including
empty groups, collapsed rows, and inactive tabs. Column counts respond to the
available terminal width. Resizing preserves panel selection and adjusts scroll
to keep it reachable. SVG/PNG snapshots and recordings use the same layout.

| AutoGrid setting | Supported behavior |
|---|---|
| `maxColumnCount` | Default 3; finite values at least 1; fractions round down and emit `autogrid_column_limit_rounded` (rejected by `--strict`) |
| `columnWidthMode` | `narrow`, `standard`, `wide`, or `custom`; default `standard` |
| `columnWidth` | Positive finite pixels required for `custom`; rounds upward to cells |
| `rowHeightMode` | `short`, `standard`, `tall`, or `custom`; default `standard` |
| `rowHeight` | Positive finite pixels required for `custom`; rounds upward to cells |
| `matchRowHeights` | Boolean; default true stretches siblings to their row track; false retains each panel contribution, leaving unused gaps |
| `fillScreen` | Boolean; default false. True grows rows to fill their containing content viewport, preserving baseline minimum heights |
| Layout/item `fitContent` | Boolean; layout default false, item omission inherits layout, explicit true/false overrides it. Tables fit visible rows or wrapped errors; other renderers retain baseline height |
| `minHeightMode`, `minHeight` | Omission inherits row height; `none` removes the floor; `short`/`standard`/`tall` use 10/18/29 cells; `custom` requires positive finite pixels rounded upward |
| `maxHeightMode`, `maxHeight` | Omitted/`unlimited` has no cap; `short`/`standard`/`tall` use 10/18/29 cells; `custom` requires positive finite pixels rounded upward. Only custom consumes `maxHeight` |
| Item `repeat`, `conditionalRendering` | Selected-value repeats and scoped variable, data, and time-range conditions; detailed below |
| Unknown settings | Emit `unsupported_autogrid_setting`; `--strict` rejects the warning |

The logical scale is 10 pixels per column and 18 pixels per row, shared with
exports. Width presets become 20/45/77 columns; height presets become 10/18/29
rows. Panels use the widest fitting column count, capped by `maxColumnCount`
and item count, with at least one column. Remainder cells go to earlier columns.
These are terminal adaptations; panel dimensions do not scale with font size.

Run [the static example](https://github.com/fedexist/grafatui/blob/main/examples/dashboards/grafana_v2_autogrid.json) with:

```sh
grafatui --grafana-json examples/dashboards/grafana_v2_autogrid.json \
  --prometheus-url http://localhost:9090
```

With `fillScreen: true`, extra height is shared across row tracks, with remainder
cells assigned to earlier rows. Each visible row header or tab bar deducts one
cell from its child viewport; hidden row headers deduct nothing. Minimum row
heights can overflow and scroll. Scrolling and preceding siblings do not change
the allocation; following siblings begin after the filled grid's full extent.
Empty grids consume no height. This setting does not enter single-panel fullscreen.

Run [the fill-screen example](https://github.com/fedexist/grafatui/blob/main/examples/dashboards/grafana_v2_autogrid_fill_screen.json)
with the same command, substituting its filename.

Table fitting counts only visible series, preserving existing ordering, value
formatting, threshold colors and single-row cell clipping. A nonempty table needs
N + 4 cells for N rows, its column header, margin and borders; an empty table
needs 3. Widths with no body space need only borders. Unsupported renderers
(graph, unknown, stat, gauge, bar gauge, heatmap), including their errors, retain the baseline. Table errors fit their wrapped body lines plus two border cells.
A missing minimum inherits `rowHeight`; supplied dimensions are validated even
when their mode does not consume them. Fixed panels still contribute their full
baseline to prevent overlap beside shorter fitted tables.

With fitting, row tracks follow the tallest contribution. `fillScreen` distributes
only extra height above those tracks and keeps a baseline track floor.
`matchRowHeights: false` keeps individual heights even in filled grids; unused
gaps have no click target. This setting now also prevents fixed panels from
stretching during fill growth. Dashboard scrolling reveals lower fitted table
rows while keeping the clipped panel title and table header visible. Refreshes
reconcile focus and scroll after table data grows or shrinks. SVG/PNG and
recordings use the same row window and logical 18-pixel spacing.

Run [the content-fit example](https://github.com/fedexist/grafatui/blob/main/examples/dashboards/grafana_v2_autogrid_content_fit.json)
with the same command, substituting its filename.

Maximum heights bound fitting panels, including after row matching and fill
stretch a track. The minimum wins when it exceeds the maximum. Ordinary panels
keep their baseline sizing. To use a short cap below the standard row height,
set `minHeightMode: none`, as in [the bounded example](https://github.com/fedexist/grafatui/blob/main/examples/dashboards/grafana_v2_autogrid_bounded.json).

Capped fitting tables have independent body offsets. `Ctrl+Up`/`Ctrl+Down`
scroll one row, `Ctrl+PgUp`/`Ctrl+PgDn` page, and `Ctrl+Home`/`Ctrl+End` reach
the first/last window. Borders and table headers stay fixed; error bodies use
the same controls and wrapped lines in TUI, SVG/PNG and recordings. Only the
selected overflowing body owns unmodified wheel input; headers, borders, gaps,
other panels and `Shift+wheel` keep dashboard scrolling. Search and annotation
modals retain their controls.

Fullscreen bypasses the cap and uses its visible body capacity, including when
a tiny cap cannot fit data. The same offset is clamped on entry/exit, resize,
data or visibility changes. Changing errors and error recovery reset it; row
collapse and inactive tabs retain offsets until reactivation. Ordinary and
unlimited-fit fullscreen keep their existing presentation.

AutoGrid layout semantics are supported for Grafatui's panel renderers and data
sources. Selected variable lists retain source order and labels; All repeats
concrete options instead of a query regex. Containing row/tab declarations
shadow dashboard values, and each repeated panel has its own binding. Surviving
instances retain data, focus and body scroll when selections change.

Item conditions support all four variable operators, query-data presence and
range duration with AND/OR and show/hide composition. Pending results are omitted;
a group without known results remains visible. Invalid regexes return true as in
Grafana; invalid intervals remain pending. Month/year intervals use fixed 30/365
day durations; the upstream condition rejects milliseconds and truncates a decimal
interval count before applying its unit. Hidden data-dependent instances continue
refreshing while their containing row/tab is active. Variable/time-hidden items
without a data predicate skip queries. Hidden items reserve no grid cells.

Run [the dynamic example](https://github.com/fedexist/grafatui/blob/main/examples/dashboards/grafana_v2_autogrid_dynamic.json)
against Prometheus to repeat `up` tables for the selected instances. Zooming beyond
one hour hides those tables through the range condition. Repeated rows/tabs and
their conditional settings, library panels and transformations remain separate
compatibility work.

Unsupported settings fail during import, including inside inactive tabs and
collapsed rows.

V2 resources are accepted as JSON or YAML. Use a Classic export for any advanced
V2 dashboard outside this grid, rows, tabs, and AutoGrid subset.

---

## Dashboard-Level Properties

| JSON Field | Status | Notes |
|---|---|---|
| `title` | ✅ Supported | Displayed in the title bar |
| `uid` | ❌ Not Implemented | Not used (not needed for local JSON import) |
| `id` | ❌ Not Implemented | Not used |
| `version` | ❌ Not Implemented | Not used |
| `tags` | ❌ Not Implemented | Ignored |
| `timezone` | ❌ Not Implemented | All timestamps displayed in UTC |
| `editable` | ⛔ Not Applicable | Grafatui is read-only |
| `style` | ⛔ Not Applicable | TUI has its own theme system |
| `schemaVersion` | ❌ Not Implemented | Not validated |
| `refresh` | ✅ Supported | Used as the default data refresh interval; overridden by config or `--refresh-rate` |
| `time` | ❌ Not Implemented | Uses `--range` CLI option instead |
| `time.from` / `time.to` | ❌ Not Implemented | Uses `--range` CLI option instead |
| `fiscalYearStartMonth` | ⛔ Not Applicable | |
| `liveNow` | ❌ Not Implemented | Uses `0` key to reset to live instead |
| `weekStart` | ⛔ Not Applicable | |

---

## Panels

### Panel Types

| Panel Type | Status | Notes |
|---|---|---|
| `graph` (legacy) | ✅ Supported | Rendered as a line chart (Braille markers) |
| `timeseries` | ✅ Supported | Mapped to graph renderer |
| `stat` | ✅ Supported | Big value + sparkline |
| `gauge` | ✅ Supported | Horizontal gauge bar |
| `bargauge` | ✅ Supported | Vertical bar chart |
| `table` | ✅ Supported | Two-column table (Series, Value) |
| `heatmap` | ✅ Supported | Character-based block heatmap |
| `row` | ✅ Supported | Headers, nested rows, and collapsed state are rendered and interactive |
| `text` | ❌ Not Implemented | Skipped during import |
| `dashlist` | ❌ Not Implemented | Skipped during import |
| `alertlist` | ❌ Not Implemented | Skipped during import |
| `news` | ⛔ Not Applicable | |
| `annolist` | ❌ Not Implemented | |
| `barchart` | ❌ Not Implemented | Skipped (distinct from `bargauge`) |
| `candlestick` | ❌ Not Implemented | |
| `canvas` | ⛔ Not Applicable | Interactive canvas not feasible in TUI |
| `datagrid` | ❌ Not Implemented | |
| `debug` | ⛔ Not Applicable | |
| `geomap` | ⛔ Not Applicable | Map visualization not feasible in TUI |
| `histogram` | ❌ Not Implemented | |
| `logs` | ❌ Not Implemented | |
| `nodeGraph` | ⛔ Not Applicable | |
| `piechart` | ❌ Not Implemented | |
| `state-timeline` | ❌ Not Implemented | |
| `status-history` | ❌ Not Implemented | |
| `trend` | ❌ Not Implemented | |
| `xychart` | ❌ Not Implemented | |

### Graph & Timeseries Parity

| Feature | JSON Field | Behavior | Grafana | Grafatui |
|---|---|---|---|---|
| **Draw styles** | `fieldConfig.defaults.custom.drawStyle` | Line, points, and bars map to terminal graph styles | 🟡 | ✅ |
| **Point display** | `fieldConfig.defaults.custom.showPoints` | `always` overlays visible point markers; `never` suppresses area/line point markers | 🟡 | 🔶 |
| **Area fill** | `fieldConfig.defaults.custom.fillOpacity` | Nonzero fill opacity renders terminal/SVG area fill behind the line | 🟡 | 🔶 |
| **Stacking** | `fieldConfig.defaults.custom.stacking` | Parsed and retained; non-off modes render non-stacked in this slice | 🟡 | 🔶 |
| **Axis placement** | `fieldConfig.defaults.custom.axisPlacement` | `hidden` suppresses y-axis labels; left/right map to the terminal y-axis | 🟡 | 🔶 |
| **Axis grid** | `fieldConfig.defaults.custom.axisGridShow` | Controls per-panel autogrid guide lines | 🟡 | ✅ |
| **Threshold style** | `fieldConfig.defaults.custom.thresholdsStyle` | Dashed/line style is parsed for graph threshold rendering | 🟡 | 🔶 |

### Panel Common Fields

| JSON Field | Status | Notes |
|---|---|---|
| `title` | ✅ Supported | Displayed as the panel border title |
| `type` | ✅ Supported | Used to select the renderer |
| `gridPos` | ✅ Supported | 24-column grid layout fully supported |
| `gridPos.x` | ✅ Supported | |
| `gridPos.y` | ✅ Supported | |
| `gridPos.w` | ✅ Supported | |
| `gridPos.h` | ✅ Supported | |
| `id` | ❌ Not Implemented | Not used |
| `description` | ❌ Not Implemented | Not displayed |
| `timeFrom` / `timeShift` / `hideTimeOverride` | ❌ Not Implemented | Ignored without a diagnostic; panels use the dashboard range |
| `interval` | ✅ Supported | Panel min interval, including `>` prefixes and variables; invalid values emit a diagnostic. See [query resolution](configuration.md#query-resolution) |
| `maxDataPoints` | ✅ Supported | Sets how many steps a range query divides the time range into; defaults to 1000 |
| `transparent` | ⛔ Not Applicable | TUI panels always have borders |
| `links` | ⛔ Not Applicable | No browser navigation |
| `repeat` | ❌ Not Implemented | Template repeat not supported |
| `repeatDirection` | ❌ Not Implemented | |
| `maxPerRow` | ❌ Not Implemented | |
| `collapsed` (row) | ✅ Supported | Initial collapsed state is preserved and interactive |
| `panels` (nested in row) | ✅ Supported | Nested panels and rows retain their hierarchy |

---

## Targets (Queries)

| JSON Field | Status | Notes |
|---|---|---|
| `targets` (array) | ✅ Supported | Multiple targets per panel supported |
| `targets[].expr` | ✅ Supported | PromQL expression |
| `targets[].legendFormat` | ✅ Supported | `{{label}}` syntax for legend formatting |
| `targets[].refId` | ❌ Not Implemented | Not used |
| `targets[].datasource` | ❌ Not Implemented | Only Prometheus datasource is supported |
| `targets[].interval` | ✅ Supported | Per-query min step; overrides the panel `interval` |
| `targets[].intervalFactor` | ❌ Not Implemented | |
| `targets[].instant` | ✅ Supported | Uses Prometheus instant `query` when true; Gauge, BarGauge, and Table default to instant |
| `targets[].format` | ❌ Not Implemented | Always treated as time_series |
| `targets[].hide` | ✅ Supported | Hidden targets are skipped during import |
| `targets[].exemplar` | ❌ Not Implemented | |
| `targets[].editorMode` | ⛔ Not Applicable | UI-only setting |

### PromQL Special Variables

| Variable | Status | Notes |
|---|---|---|
| `$__rate_interval` | ✅ Supported | `max($__interval + scrape interval, 4 × scrape interval)`, as in Grafana; the scrape interval is the query's min interval or `--scrape-interval` (default 15s) |
| `$__rate_interval_ms` | ✅ Supported | Millisecond form of `$__rate_interval` |
| `$__interval` | ✅ Supported | The exact configured `step`/`--step`, or, when absent, the range divided by `maxDataPoints` (default 1000), rounded as Grafana does, no finer than the imported/default min interval, and within Prometheus's 11,000-point limit |
| `$__interval_ms` | ✅ Supported | Millisecond form of `$__interval` |
| `$__range` | ✅ Supported | Current dashboard time range |
| `$__range_s` | ✅ Supported | Current dashboard time range in seconds |
| `$__range_ms` | ✅ Supported | Current dashboard time range in milliseconds |

---

## Templating (Variables)

| JSON Field | Status | Notes |
|---|---|---|
| `templating.list` | ✅ Supported | Variables extracted from dashboard |
| `templating.list[].name` | ✅ Supported | Used as `$var` or `${var}` in queries |
| `templating.list[].current.value` | ✅ Supported | Used as default value |
| `templating.list[].current.text` | 🔶 Partial | Used as fallback if `value` is missing |
| `templating.list[].allValue` | ✅ Supported | Custom All expression, otherwise use available options or `.*` |
| `templating.list[].type` | 🔶 Partial | `query` variables are resolved for Prometheus |
| `templating.list[].query` | 🔶 Partial | Supports Prometheus `label_values(...)` and `query_result(...)` |
| `templating.list[].definition` | 🔶 Partial | Used as a fallback query expression for dynamic query variables |
| `templating.list[].datasource` | ❌ Not Implemented | |
| `templating.list[].regex` | 🔶 Partial | Applied to dynamic query variable results |
| `templating.list[].sort` | ❌ Not Implemented | |
| `templating.list[].multi` | 🔶 Partial | Space toggles multiple choices for query and custom variables |
| `templating.list[].includeAll` | 🔶 Partial | All uses a custom expression or the available options |
| `templating.list[].refresh` | ✅ Supported | `0` keeps a saved value, `1` resolves on load, and `2` also resolves on manual/time-range changes; periodic panel refreshes do not re-run variables |
| `templating.list[].options` | 🔶 Partial | [Variable picker](keyboard-and-mouse.md#variable-picker) for dashboard query and custom options |
| `templating.list[].hide` | 🔶 Partial | Hidden variables (`2`) are excluded from the picker |
| CLI `--var KEY=VALUE` override | ✅ Supported | Overrides dashboard defaults from command line |
| Config file `vars` override | ✅ Supported | Overrides via TOML config |

### Variable Substitution

| Pattern | Status | Notes |
|---|---|---|
| `$varname` | ✅ Supported | Simple substitution |
| `${varname}` | ✅ Supported | Braced substitution |
| `${varname:regex}` | 🔶 Partial | Escaped alternatives in quoted PromQL matchers |
| `${varname:pipe}` | 🔶 Partial | Pipe-separated values |
| `${varname:csv}` | 🔶 Partial | Comma-separated values |
| `${varname:json}` | ❌ Not Implemented | |
| `${varname:queryparam}` | ❌ Not Implemented | |
| `$__all` | ✅ Supported | Uses `allValue`, available choices, or `.*` when no choices are available |

---

## Field Configuration (`fieldConfig`)

Classic and V2 dashboards share support for thresholds, min/max bounds,
selected formatting and graph settings, numeric value and range mappings, and
display-name templates. Field overrides remain unsupported.

| JSON Field | Status | Notes |
|---|---|---|
| `fieldConfig` | 🔶 Partial | Parsed for supported defaults/custom fields below |
| `fieldConfig.defaults` | 🔶 Partial | Parsed for min/max, thresholds, and selected custom fields |
| `fieldConfig.defaults.unit` | 🔶 Partial | Common units such as bytes, bits, seconds, milliseconds, percent, percentunit, ops, request rate, and byte rate are formatted; unknown units use compact SI formatting. Unit IDs distinguish `bps` (bits/s) and `Bps` (bytes/s) |
| `fieldConfig.defaults.min` | ✅ Supported | Used for Graph y-axis lower bounds, percentage thresholds, and Gauge limits |
| `fieldConfig.defaults.max` | ✅ Supported | Used for Graph y-axis upper bounds, gauge scaling, and threshold boundaries |
| `fieldConfig.defaults.decimals` | ✅ Supported | Controls numeric precision in panel values, graph axes, legends, and exports |
| `fieldConfig.defaults.color` | ❌ Not Implemented | Uses theme palette instead |
| `fieldConfig.defaults.mappings` | 🔶 Partial | Numeric [value and range mappings](grafana-dashboard-import.md#value-mappings) render mapped text in Stat, Gauge, BarGauge, Table, graph legends, and exports; regex, special-value, and mapping-color behavior is not implemented, and unsupported mapping kinds produce import diagnostics |
| `fieldConfig.defaults.noValue` | 🔶 Partial | Used for null Stat/Gauge/Table values and exports; empty panels still show Grafatui's `No data` state |
| `fieldConfig.defaults.displayName` | 🔶 Partial | Literal text and selected [display-name expressions](#display-names) change labels in the TUI and exports without changing series identity |
| `fieldConfig.defaults.custom` | 🔶 Partial | Used for graph draw style, fill/points, axis placement, stacking metadata, threshold style, and axis grid visibility |
| `fieldConfig.defaults.custom.lineWidth` | ❌ Not Implemented | TUI limitation |
| `fieldConfig.defaults.custom.fillOpacity` | 🔶 Partial | Nonzero values enable terminal/SVG area fill; exact browser opacity is approximated |
| `fieldConfig.defaults.custom.pointSize` | ⛔ Not Applicable | TUI points use fixed terminal-cell markers |
| `fieldConfig.defaults.custom.axisLabel` | ❌ Not Implemented | |
| `fieldConfig.defaults.custom.axisGridShow` | ✅ Supported | Controls per-panel autogrid guide lines for graph/time-series panels |
| `fieldConfig.defaults.custom.thresholdsStyle` | 🔶 Partial | `mode` is parsed for threshold rendering; glyph style is also controlled by Grafatui's marker setting |
| `fieldConfig.defaults.custom.scaleDistribution` | ❌ Not Implemented | Always linear |
| `fieldConfig.overrides` | ❌ Not Implemented | |

### Data and duration units

`bytes`, `bits`, `binBps` and `binbps` use binary prefixes (1024).
`decbytes`, `decbits`, `Bps` and `bps` use decimal prefixes (1000).
If the query already returns a scaled value, use the matching unit. For
example, `mbytes` displays 2 as 2 MiB. The units `kbytes` through `tbytes`
use binary prefixes. Add `dec` for decimal prefixes, as in `decmbytes`.

Subsecond units include `ms`, `µs`, `us` and `ns`.

### Display names

For a series with the label `instance="node-1"`, the template
`CPU ${__field.labels.instance}` displays `CPU node-1`.

| Expression | Result |
|---|---|
| `${__field.displayName}` | Original legend, including any `legendFormat` formatting |
| `${__field.name}` | `Value` for Prometheus series |
| `${__field.labels}` | Comma-separated `key="value"` pairs sorted by key |
| `${__field.labels.__values}` | Comma-separated label values in the same key order |
| `${__field.labels.instance}` | Value of the named label. Replace `instance` with the desired label key. |

A missing label contributes an empty string. If the entire result is empty,
Grafatui uses the original legend. An unsupported or unclosed expression
produces an import diagnostic with the field path and discards the whole
template.

### Thresholds

| JSON Field | Status | Notes |
|---|---|---|
| `fieldConfig.defaults.thresholds` | ✅ Supported | Applied to Graph limit lines and dynamic coloring for Stat, Gauge & BarGauge |
| `fieldConfig.defaults.thresholds.mode` | ✅ Supported | (`absolute` / `percentage`) |
| `fieldConfig.defaults.thresholds.steps` | ✅ Supported | |
| `fieldConfig.defaults.thresholds.steps[].value` | ✅ Supported | Evaluated mathematically against metric values |
| `fieldConfig.defaults.thresholds.steps[].color` | ✅ Supported | Maps keywords (e.g., `green`) and hex codes (e.g., `#FF0000`) |

---

## Panel Options (`options`)

Panel-specific `options` are not parsed yet. Grafatui currently applies its own
compact TUI defaults for legends, stat sparklines, gauges, and inspect-mode
tooltips.

| JSON Field | Status | Notes |
|---|---|---|
| `options` | 🔶 Partial | Graph presentation and Stat/Gauge/BarGauge reduction subsets are imported |
| `options.legend` | ❌ Not Implemented | Grafatui uses its own compact legend |
| `options.legend.displayMode` | ❌ Not Implemented | Always shows inline legend |
| `options.legend.placement` | ❌ Not Implemented | Always bottom |
| `options.legend.calcs` | ❌ Not Implemented | No calculated legend values (min/max/avg) |
| `options.tooltip` | ❌ Not Implemented | Inspect mode serves as tooltip substitute |
| `options.tooltip.mode` | ❌ Not Implemented | |
| `options.orientation` | ❌ Not Implemented | |
| `options.reduceOptions` | 🔶 Partial | Classic and V2 Stat/Gauge/BarGauge support one calculation per series over raw range samples; an explicit target `instant` setting still wins. Unsupported settings warn and retain default selection. |
| `options.reduceOptions.calcs` | 🔶 Partial | `last`, `lastNotNull`, `min`, `max`, `mean`, and `sum` (Total); empty list defaults to `last`. Multiple or unknown calculations are unsupported. |
| `options.reduceOptions.fields` | 🔶 Partial | Only omitted or empty selection; nonempty field filters and `values: true` are unsupported. `limit` has no effect when `values` is false. |
| `options.textMode` | ❌ Not Implemented | |
| `options.colorMode` | ❌ Not Implemented | |
| `options.graphMode` | ❌ Not Implemented | Stat always shows sparkline |

---

## Annotations

| JSON Field | Status | Notes |
|---|---|---|
| `annotations` | ❌ Not Implemented | External file/command providers do not implement this Grafana field. |
| `annotations.list` | ❌ Not Implemented | External file/command providers do not implement this Grafana field. |

Grafatui external file/command JSONL events are a separate, opt-in read-only source.
`panel_titles` is Grafatui's external-source routing field: it matches eligible
graph/timeseries panel titles exactly, not Grafana panel IDs. It does not imply
compatibility with Grafana annotation queries, APIs, `annotations`, or
`annotations.list`.

---

## Data Links & Transformations

| JSON Field | Status | Notes |
|---|---|---|
| `options.dataLinks` | ⛔ Not Applicable | No browser navigation in TUI |
| `transformations` | ❌ Not Implemented | |
| `transformations[].id` | ❌ Not Implemented | (e.g., `organize`, `merge`, `reduce`) |

---

## Alert Rules

| JSON Field | Status | Notes |
|---|---|---|
| `alert` | ❌ Not Implemented | Panel-level alerts |
| `alert.conditions` | ❌ Not Implemented | |
| `alert.notifications` | ❌ Not Implemented | |

---

## Datasource Configuration

| Feature | Status | Notes |
|---|---|---|
| Prometheus (`query_range`) | ✅ Supported | Primary and only supported datasource |
| Prometheus (`query` instant) | ✅ Supported | Used for dynamic template variables and instant panel targets |
| Prometheus labels API | ✅ Supported | Dynamic `label_values(...)` requests include the active start/end window and an optional `match[]` selector |
| Mixed datasource | ❌ Not Implemented | |
| InfluxDB | ❌ Not Implemented | |
| Loki | ❌ Not Implemented | |
| Elasticsearch | ❌ Not Implemented | |
| Other datasources | ❌ Not Implemented | |

---

## Summary Statistics

Counts cover rows in the tables above. A feature can appear in more than one
category, especially when Classic and V2 share the same behavior.

| Category | Supported | Partial | Not Implemented | Not Applicable |
|---|---|---|---|---|
| Dashboard Schema Models | 1 | 2 | 1 | 0 |
| V2 Resource Subset | 13 | 3 | 3 | 1 |
| Dashboard-Level Properties | 2 | 0 | 9 | 4 |
| Panel Types | 8 | 0 | 14 | 5 |
| Graph & Timeseries Parity | 2 | 5 | 0 | 0 |
| Panel Common Fields | 11 | 0 | 6 | 2 |
| Targets | 6 | 0 | 5 | 1 |
| PromQL Special Variables | 7 | 0 | 0 | 0 |
| Templating | 7 | 9 | 2 | 0 |
| Variable Substitution | 3 | 3 | 2 | 0 |
| Field Configuration | 4 | 9 | 5 | 1 |
| Thresholds | 5 | 0 | 0 | 0 |
| Panel Options | 0 | 4 | 10 | 0 |
| Annotations | 0 | 0 | 2 | 0 |
| Data Links & Transformations | 0 | 0 | 2 | 1 |
| Alert Rules | 0 | 0 | 3 | 0 |
| Datasource Configuration | 3 | 0 | 5 | 0 |
| **Total** | 72 | 35 | 69 | 15 |

---

## Next compatibility candidates

- **Unit formatting** — Extend pre-scaled data rates and duration formatting.
- **Special values** — Extend mappings to null and NaN results.

---

## What Grafatui Does Instead

Grafatui provides several TUI-native capabilities that don't map directly to Grafana JSON features:

| Grafatui Feature | Description |
|---|---|
| **8 color themes** | `default`, `dracula`, `monokai`, `solarized-dark`, `solarized-light`, `gruvbox`, `tokyo-night`, `catppuccin` |
| **Keyboard navigation** | Vim-style (`j`/`k`), arrow keys, page up/down |
| **Panel search** | `/` opens a fuzzy-search popup |
| **Fullscreen mode** | `f` to focus on a single panel |
| **Inspect mode** | `v` enables cursor-based point-in-time inspection |
| **Y-axis toggle** | `y` switches between auto-scale and zero-based |
| **Series toggling** | `1`–`9` to show/hide individual series |
| **Autogrid toggle** | `g` toggles automatic guide lines |
| **Mouse support** | Click to select, scroll to navigate, drag cursor in fullscreen |
| **Smart caching** | Request deduplication and caching for identical queries |
| **Client-side downsampling** | Max-pooling to ~200 points to preserve peaks |
| **SVG/PNG export and recordings** | Save dashboard snapshots or changed-frame recording bundles |
| **TOML configuration** | Persistent config file for all CLI options |

---

*If you notice any inaccuracies, please open an issue or PR.*
