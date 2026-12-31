# Grafana dashboard compatibility

Grafatui **v0.1.20** reads exported dashboard files and queries Prometheus
directly. This release adds the [variable picker](#variables) and
[numeric range mappings](#numeric-mappings).
It also distinguishes [bit and byte rates](#data-and-duration-units).

| Export | Support | What to check |
|---|---|---|
| Classic JSON | Supported | Use a dashboard object with `panels`, without a resource envelope. |
| V2 Resource JSON or YAML | Partial | Requires `apiVersion: dashboard.grafana.app/v2` and a [supported layout](#v2-layouts). Use `.yaml` or `.yml` for YAML. |
| V1 Resource JSON | Rejected | Export again as Classic JSON or V2. |

**Jump to** [Panels](#panels) · [Queries](#prometheus-queries) · [Variables](#variables) · [Formatting](#field-formatting) · [V2 layouts](#v2-layouts) · [AutoGrid](#static-autogrid-sizing)

## Check an export

Run this before opening a dashboard to see which parts Grafatui can import.

```sh
grafatui --validate --grafana-json dashboard.json
```

| Result | What to do |
|---|---|
| Import fails | Check the resource version and layout. For unsupported V2 features, try **Export as code → Advanced options → Model → Classic** in Grafana 13 and save as JSON. |
| Import succeeds with warnings | Read the field paths in the diagnostics. Grafatui can skip a panel or query, or use a default for an unsupported option. Add `--strict` to fail on warnings in CI. |
| A library panel is missing | A `LibraryPanel` reference contains only a UID. Enable **Share dashboard with another instance** when exporting to include the panel definition. |
| A panel has no data | Check the Prometheus URL, time range and variable values. See [Troubleshooting](troubleshooting.md). |

Use `--format json` for machine-readable diagnostics. Some display settings
are ignored silently, so a clean check does not guarantee a visual match.
See the [import guide](grafana-dashboard-import.md) for export instructions.

## Panels

| Grafana type | Terminal view | Default query |
|---|---|---|
| `graph`, `timeseries` | Line chart with Braille markers. See [graph styles](#graph-styles). | Range |
| `stat` | Value and sparkline | Range |
| `gauge` | Horizontal gauge | Instant |
| `bargauge` | Vertical bars | Instant |
| `table` | Two columns, **Series** and **Value** | Instant |
| `heatmap` | Colored character blocks | Range |

An explicit target `instant` setting takes precedence. A supported
[summary calculation](#summary-calculations) can also change the default.

Grafatui shows the panel `title` in the border. Classic `gridPos` uses
`x`, `y`, `w` and `h` on a 24-column grid. Nested `row` panels keep their
titles and initial `collapsed` state. Expand a row to include its children
in navigation, search, refresh and export.

<details>
<summary>Skipped panel types and ignored panel settings</summary>

Unsupported panel types produce a `skipped_panel` diagnostic. In particular,
`barchart` and `histogram` are different from `bargauge`.

Other unsupported types include `text`, `dashlist`, `alertlist`, `news`,
`annolist`, `candlestick`, `canvas`, `datagrid`, `debug`, `geomap`, `logs`,
`nodeGraph`, `piechart`, `state-timeline`, `status-history`, `trend` and `xychart`.

Grafatui ignores panel `id`, `description`, `transparent` and `links`.
Classic panel repeats (`repeat`, `repeatDirection`, `maxPerRow`) are unsupported.
V2 supports [repeats on AutoGrid items](#repeats-and-visibility).

</details>

### Graph styles

These settings live under `fieldConfig.defaults.custom`. They apply to the
terminal and exported charts.

| Setting | Grafatui behavior |
|---|---|
| `drawStyle` | Lines, points or bars. |
| `showPoints` | `always` adds point markers. `never` hides markers on lines and filled areas. |
| `fillOpacity` | Any positive value enables area fill behind a line. The terminal does not reproduce exact opacity levels. |
| `stacking` | Grafatui reads the setting but draws series unstacked. |
| `axisPlacement` | `hidden` hides Y-axis labels. Left and right both use the terminal’s single Y-axis. |
| `axisGridShow` | Toggles guide lines for this panel. This is independent of the AutoGrid layout. |
| `thresholdsStyle.mode` | Supports line and dashed styles. `--threshold-marker` controls the glyph. |

The scale is linear. `scaleDistribution`, `axisLabel`, `lineWidth` and
`pointSize` do not change the chart.

### Summary calculations

Stat, gauge and bar gauge panels support one `options.reduceOptions.calcs`
calculation per series over raw range samples. Choose `last`, `lastNotNull`,
`min`, `max`, `mean` or `sum` (Grafana’s **Total**). An empty list means `last`.

Leave `fields` empty or omit it. Multiple calculations, unknown calculations,
field filters and `values: true` produce a warning and keep the default
selection. With `values: false`, `limit` has no effect.

Grafatui uses its own bottom legend, inspection cursor and stat sparkline.
It ignores `options.legend` (including `displayMode`, `placement` and `calcs`),
`tooltip`, `orientation`, `textMode`, `colorMode` and `graphMode`.

## Prometheus queries

All queries use the configured Prometheus endpoint. Grafatui cannot route
individual panels to different servers or query mixed sources, Loki, InfluxDB
or Elasticsearch.

| Target setting | Behavior |
|---|---|
| `targets[].expr` | Each visible target supplies a PromQL expression. A panel can have multiple targets. |
| `legendFormat` | Use `{{instance}}` or another label name in the legend. |
| `hide` | Hidden targets are skipped. |
| `instant` | `true` uses `query`. `false` uses `query_range`. If omitted, see [panel defaults](#panels). |
| `interval` | Sets the minimum step for this target in automatic mode, overriding the panel interval. |

Classic target fields `refId`, `datasource`, `intervalFactor`, `format`,
`exemplar` and `editorMode` do not change query execution. Results are
treated as time series.

V2 `PanelQuery` accepts `prometheus`, `grafana-amazonprometheus-datasource`
and `grafana-azureprometheus-datasource` query groups. Other data sources
produce a diagnostic and the query is skipped. Exports without a datasource
use the configured Prometheus server.

### Time range and refresh

- Set `--range` instead of relying on dashboard `time.from` and `time.to`.
  All panels share the range. Grafatui silently ignores `timeFrom`, `timeShift`
  and `hideTimeOverride`. Times display in UTC. Press `0` to return to live data.
- Classic `refresh` and V2 `spec.timeSettings.autoRefresh` set the default
  refresh interval. Configuration or `--refresh-rate` overrides it.
- Classic panel `interval` and `maxDataPoints` correspond to V2
  `data.spec.queryOptions.interval` and `maxDataPoints`. Intervals accept
  variables and a leading `>`. Invalid intervals produce a diagnostic.

### PromQL special variables

| Expression | Value |
|---|---|
| `$__range`, `$__range_s`, `$__range_ms` | Current range as a duration, seconds or milliseconds. |
| `$__interval`, `$__interval_ms` | Actual query step as a duration or milliseconds. |
| `$__rate_interval`, `$__rate_interval_ms` | `max($__interval + scrape interval, 4 × scrape interval)` as a duration or milliseconds. |

Automatic resolution divides the range by `maxDataPoints` (default 1000),
rounds to a Grafana interval and applies the target or panel minimum
(default 5s). The step grows if needed to stay within 11,000 points per series.
An imported minimum also supplies the scrape interval for rate calculations.

An explicit `--step` or TOML `step` always wins. In that case, or when there
is no imported minimum, rate calculations use `--scrape-interval` (default 15s).
See [query resolution](configuration.md#query-resolution).

## Variables

Press `V` in normal mode to open the [variable picker](keyboard-and-mouse.md#variable-picker)
for dashboard-level query and custom variables. Applying a selection refreshes
dependent queries for the active dashboard. The picker skips hidden
variables (`hide: 2`) and values pinned with `--var name=value` or TOML `vars`.

Use `$name` or `${name}` in PromQL. For multiple choices, use a quoted regex
matcher such as `instance=~"${instance:regex}"` to escape literal values.
The `:pipe` and `:csv` modifiers join values with pipes and commas respectively.
The `:json` and `:queryparam` modifiers are unsupported.

| Variable setting | Behavior |
|---|---|
| Classic `templating.list` and V2 `spec.variables` | Grafatui reads supported declarations by name. Unsupported V2 kinds produce diagnostics. |
| `current.value`, `current.text` | Use the saved value, falling back to its text. Query variables with cleared selections can resolve dynamically. |
| `$__all` | Use `allValue` as written, otherwise use the available choices or `.*` if there are none. AutoGrid repeats use individual options. |
| `query`, `definition`, `regex` | Resolve `label_values(...)` and `query_result(...)` before panel queries. Use `definition` as a fallback and filter results with `regex`. |

`label_values` uses the Prometheus labels API with the active time window
and optional `match[]` selector. `query_result` uses an instant query.
Dependent variables resolve in declaration order.

| Classic `refresh` | V2 `refresh` | When variables resolve |
|---|---|---|
| `0` | `never` | Keep the saved value. |
| `1` | `onDashboardLoad` | Once on load. |
| `2` | `onTimeRangeChanged` | On load, manual refresh, zoom, pan and reset. |

Periodic panel refreshes do not rerun resolved variables. Grafatui keeps
the previous selection if a refresh fails. The picker supports `options`,
`multi` and `includeAll`. Variable-specific `datasource` settings are unsupported.

### Query variable sorting

In development after v0.1.20, Grafatui reads `sort` for saved and refreshed
query options. The picker and AutoGrid repeats for **All** use the same order.
Custom variables keep their declared order.

| Order | Classic ascending / descending | V2 ascending / descending |
|---|---|---|
| Source order | `0` | `disabled` |
| Alphabetical | `1` / `2` | `alphabeticalAsc` / `alphabeticalDesc` |
| Numerical | `3` / `4` | `numericalAsc` / `numericalDesc` |
| Case-insensitive | `5` / `6` | `alphabeticalCaseInsensitiveAsc` / `alphabeticalCaseInsensitiveDesc` |
| Natural | `7` / `8` | `naturalAsc` / `naturalDesc` |

Numerical sorting uses the first number in each label. Natural sorting
compares every number, so `rack2-node2` comes before `rack2-node10`.
Natural order ignores case and whitespace and can differ from Grafana's
browser locale, especially for accents and leading zeros.

After regex extraction, Grafatui keeps the first option for each value,
then sorts by label. Missing or unknown modes preserve source order.
Unknown modes also produce a warning. **All** stays first. A refresh
keeps valid selections and falls back to the first option if none remain.

## Field formatting

Classic `fieldConfig.defaults` and V2 `vizConfig.spec.fieldConfig.defaults`
share these settings. Field overrides are unsupported.

| Setting | Behavior |
|---|---|
| `min`, `max` | Set graph bounds, gauge limits and the range for percentage thresholds. |
| `unit` | Supports [data and duration units](#data-and-duration-units), percentages, operations and request rates. Unknown units use compact SI notation. |
| `decimals` | Controls precision in values, axes, legends and exports. |
| `mappings` | Numeric [value and range mappings](grafana-dashboard-import.md#value-mappings) change text in stats, gauges, bar gauges, tables, graph legends and exports. Regex and special-value mappings produce warnings. Mapping colors are ignored. |
| `noValue` | Replaces null stat, gauge and table values. Empty panels still show `No data`. |
| `color` | Grafatui uses the theme palette. |
| `displayName` | Literal text or a supported expression changes the label in the terminal and exports without changing series identity. |

### Numeric mappings

Grafatui checks mappings in order and uses the first match. If a range
from 0 to 10 comes before an exact match for 10, the range supplies the
label for 10. Both endpoints are inclusive. Omit an endpoint or set it to
`null` to leave that side unbounded.

The label changes only the displayed text. Sorting, thresholds and graph
axes still use the original number.

### Data and duration units

Unit IDs are case-sensitive. Use `bps` for bits per second and `Bps` for
bytes per second.

| Scale | Sizes | Rates |
|---|---|---|
| Binary (1024) | `bytes`, `bits` | `binBps`, `binbps` |
| Decimal (1000) | `decbytes`, `decbits` | `Bps`, `bps` |

If a query already returns a scaled value, use the matching unit. For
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

`thresholds.mode` accepts `absolute` or `percentage`. Each entry in
`thresholds.steps` pairs a numeric `value` with a named or hex `color`
such as `green` or `#FF0000`. Thresholds draw limit lines on graphs and
change the colors of stats, gauges and bar gauges.

## V2 layouts

V2 layouts can nest inside rows and tabs. Grafatui checks the whole layout
at import time, including collapsed rows and inactive tabs. A fatal layout
error in a hidden panel can prevent the dashboard from opening.

| `spec.layout.kind` | Supported behavior | Limits |
|---|---|---|
| `GridLayout` | `GridLayoutItem` coordinates map to a fixed 24-column grid. | Repeated grid items fail import. |
| `RowsLayout` | Preserves titles, nesting and collapsed state. Hidden headers take no space. | Row `fillScreen` is ignored. Repeats and row conditions fail import. |
| `TabsLayout` | Shows one active tab per group with its title. | Repeats and tab conditions fail import. |
| `AutoGridLayout` | Arranges panels in source order and adapts to terminal width. | Only AutoGrid items support repeats and conditions. |

Inline `Panel` elements use the same [panel types](#panels) as Classic.
Missing or `null` lists and objects in Grafana 13 exports, including `links`,
`transformations`, `options`, `overrides` and `variables`, count as empty.

### Static AutoGrid sizing

Grafatui fits as many columns as the terminal allows, up to the item count
and `maxColumnCount`. Resizing keeps the selected panel within reach.
The terminal, mouse hit areas, snapshots and recordings share the same layout.

Try the [basic grid](https://github.com/fedexist/grafatui/blob/main/examples/dashboards/grafana_v2_autogrid.json)
from the repository root with Prometheus running locally.

```sh
grafatui --grafana-json examples/dashboards/grafana_v2_autogrid.json \
  --prometheus-url http://localhost:9090
```

| To change | Set | Default |
|---|---|---|
| Column limit | `maxColumnCount` | 3 |
| Column width | `columnWidthMode` and optional `columnWidth` | `standard` |
| Row height | `rowHeightMode` and optional `rowHeight` | `standard` |
| Equal heights within a row | `matchRowHeights` | `true` |
| Expand rows to fill the viewport | `fillScreen` | `false` |
| Fit tables to visible data | `fitContent` on the layout or item | `false` on the layout. Items inherit unless explicitly set. |
| Minimum fitted height | `minHeightMode`, `minHeight` | Inherit row height. Use `none` to remove the minimum. |
| Maximum fitted height | `maxHeightMode`, `maxHeight` | `unlimited` |

<details>
<summary>Presets, custom dimensions and validation</summary>

- Widths `narrow`, `standard` and `wide` correspond to 20, 45 and 77 columns.
  Heights `short`, `standard` and `tall` correspond to 10, 18 and 29 rows.
- A `custom` mode requires a positive finite pixel value. Grafatui rounds
  up using 10 pixels per column and 18 per row, regardless of terminal font.
  Supplied dimensions are validated even when their mode ignores them.
- `maxColumnCount` must be finite and at least 1. Fractions round down with
  `autogrid_column_limit_rounded`. Unknown settings produce
  `unsupported_autogrid_setting`. Both warnings fail `--strict` validation.
- A nonempty grid always has at least one column. Earlier columns receive
  leftover cells. Empty grids take no height.

</details>

<details>
<summary>How rows share space and fit table content</summary>

Each visible row header or tab bar takes one line from its child viewport.
`fillScreen` shares spare height across rows, giving earlier rows any
remainder. It preserves baseline row heights even if the grid must scroll.
Scrolling and preceding siblings do not change this allocation. The next
sibling starts after the entire grid. This setting does not open fullscreen.

With `fitContent`, a table needs one line per visible series plus four for
borders, header and margin. Empty tables need three lines. Wrapped errors
need their line count plus two borders. If the width leaves no room for
the body, only the borders count. Cells still clip to one line. Other panel
types and their errors keep their baseline height.

The tallest panel sets the row height. With `matchRowHeights: false`, each
panel keeps its own height, even when `fillScreen` grows the row. Gaps do
not respond to clicks. Height caps still apply after stretching. If the
minimum exceeds the maximum, the minimum wins. To cap a table below its
normal row height, set `minHeightMode: none`.

[Fill the viewport](https://github.com/fedexist/grafatui/blob/main/examples/dashboards/grafana_v2_autogrid_fill_screen.json)
· [Fit a table](https://github.com/fedexist/grafatui/blob/main/examples/dashboards/grafana_v2_autogrid_content_fit.json)
· [Cap its height](https://github.com/fedexist/grafatui/blob/main/examples/dashboards/grafana_v2_autogrid_bounded.json)

</details>

<details>
<summary>Scrolling a capped table or error message</summary>

Select the overflowing panel. Its title and table header stay visible.

| Action | Keys |
|---|---|
| Scroll one row | `Ctrl+Up` / `Ctrl+Down` |
| Scroll one page | `Ctrl+PgUp` / `Ctrl+PgDn` |
| Jump to the start or end | `Ctrl+Home` / `Ctrl+End` |

The mouse wheel scrolls only the selected overflowing body when the pointer
is over it. Elsewhere, or with Shift held, it scrolls the dashboard. Search
and annotation dialogs keep their own controls.

Fullscreen bypasses the cap. Grafatui adjusts the scroll position to fit
when you enter or leave fullscreen, resize, or change the data or visibility.
Collapsed rows and inactive tabs retain their positions. A changed or
cleared error resets the position. Exports and recordings show the same
visible rows and wrapped error lines.

</details>

### Repeats and visibility

An AutoGrid item can repeat for selected values and use `conditionalRendering`
to show or hide each copy. Hidden items take no space.

Try the [dynamic grid](https://github.com/fedexist/grafatui/blob/main/examples/dashboards/grafana_v2_autogrid_dynamic.json).
It repeats an `up` table for each selected instance. Zoom out beyond one
hour to hide those tables.

<details>
<summary>Variable scope, condition operators and refresh behavior</summary>

- A row or tab variable shadows a dashboard variable of the same name.
  Local variables resolve when their scope first becomes visible. They apply
  to descendant queries, repeats and conditions.
- Each copy gets its own variable value. Selections keep their order and
  labels. **All** repeats concrete options. Copies that survive a selection
  change keep their data, focus and scroll position.
- Combine variable tests (`equals`, `notEquals`, `matches`, `notMatches`),
  query data presence and range duration with AND or OR, then show or hide
  the matching items.
- Pending results are omitted. A group with no known results stays visible.
  Invalid regular expressions evaluate to true. Invalid intervals remain
  pending. Duration tests reject milliseconds, truncate fractional counts
  and treat months and years as 30 and 365 days.
- Hidden copies with data conditions keep refreshing while their row or tab
  is active. Copies hidden solely by time or variables skip queries.

</details>

## Other dashboard settings

| Grafana feature | Grafatui behavior |
|---|---|
| Dashboard metadata | `title` appears in the title bar. `uid`, `id`, `version`, `tags` and `schemaVersion` are ignored. |
| Editing and appearance | Dashboards are read-only. `editable` and `style` have no effect. Choose a [terminal theme](configuration.md) instead. |
| Calendar settings | `timezone`, `fiscalYearStartMonth`, `liveNow` and `weekStart` are ignored. |
| Annotations | Grafana annotation queries, APIs and `annotations.list` are unsupported. [External JSONL events](annotations.md) can target graph titles exactly via `panel_titles`, independent of panel IDs. |
| Links and transformations | `options.dataLinks` and `transformations` such as `organize`, `merge` and `reduce` are unsupported. [Summary calculations](#summary-calculations) are separate. |
| Alerts | Grafatui does not evaluate `alert.conditions` or send `alert.notifications`. |

For terminal controls, see [Keyboard and mouse](keyboard-and-mouse.md)
and [Exporting and recording](exporting-and-recording.md). For planned
compatibility work, see the [roadmap](https://github.com/fedexist/grafatui/blob/main/ROADMAP.md).
