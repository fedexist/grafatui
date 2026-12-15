# Architecture

Grafatui is a Rust application that displays Prometheus data in the terminal.
Its architecture separates dashboard definitions, application state, terminal
interaction, and output. Each part has a distinct responsibility and exposes
the information that other parts need.

This separation keeps changes local. Grafana import code can support another
file format without changing query execution. A panel renderer can change its
appearance without changing how data is fetched. Terminal output and file
exports can use the same dashboard state.

Clear state ownership also helps with asynchronous work. Queries run while the
user navigates the dashboard. When results arrive, the application updates the
data while preserving the user's current selection and display preferences.

## Overview

![Dashboard definitions and query results feed application state. Runtime sends commands and refresh results. Read-only views feed the terminal UI and exports.](architecture.svg)

The arrows show how data moves through the application. Startup code creates
the dashboard definitions, clients, and state. During use, runtime code handles
input and schedules refreshes. The UI and export code read the resulting state
to produce their output.

The modules belong to one binary crate. Their separation follows the work they
do, rather than a separate crate for each layer.

## Startup and configuration

`main.rs` is the entry point. It connects the application components and starts
the runtime. `cli.rs` defines command-line arguments and subcommands.
`config.rs` loads TOML configuration and expands file paths.

`bootstrap.rs` handles startup decisions, including configuration precedence,
import validation, and dashboard construction. It also provides the terminal
guard and shutdown signal handling. Keeping this work together gives the rest
of the application resolved startup inputs.

## Dashboard definitions and imports

`dashboard/` defines the dashboard format used inside Grafatui. It describes
panels, queries, layout, variables, visibility conditions, units, and display
rules. These definitions are independent of the source file that supplied them.

`DashboardSpec` holds a dashboard definition. `PanelSpec` describes one panel.
`DashboardModel` holds the current layout, including collapsed rows and the
active tab in each tab group. Variable declarations describe names, queries,
refresh policies, and the scopes in which variables apply.

`grafana/` reads Classic and V2 dashboards in JSON or YAML. It converts source
data into a `DashboardSpec` and reports errors or unsupported features with
their source locations. Source-specific details stay in the importer, so other
modules work with one dashboard format.

## Application state and queries

`app/` owns the state of a running dashboard. This includes query results,
resolved variables, time range, selection, search, scroll positions, and display
preferences. It also calculates repeated panels and evaluates visibility
conditions.

The variable picker keeps its draft in `AppState` outside refresh snapshots.
This lets a refresh finish while someone filters options. On Enter,
`VariableRuntime` checks the choices against current options and commits
the selection. The runtime requests a fresh generation so an older result
cannot overwrite that selection. Classic and V2 query and custom variables
share the root scope so the same logic can refresh dependent choices.

A `PanelRuntime` brings together a panel's definition, fetched data, and display
preferences. Its `PanelId` identifies the panel across refreshes, even when
repeated panels change order. This lets selection and display preferences
follow the panel rather than its position in a vector.

The query modules divide the data work by responsibility. `app/query/` expands
expressions, calculates intervals, and downsamples results. `app/fetch.rs`
fetches panel data and retains the last successful series when a query fails.
`app/variables/` resolves variable values and choices. `app/refresh.rs` combines
this work into a dashboard refresh.

Refreshes use explicit input and result types. `RefreshSnapshot` carries the
inputs needed by the query task. `RefreshCompletion` carries the results back.
`AppState` applies those results without restoring an earlier copy of the
user's interaction state.

## Runtime and terminal interaction

`runtime/` coordinates the application while it runs. The event loop receives
terminal events, collects completed refreshes, and requests screen updates.
Input handling translates keyboard and mouse events into application commands.
The runtime also uses UI geometry to handle mouse targets and scroll limits.

`DashboardWorkspace` manages the open dashboards. Each `DashboardSlot` keeps
one dashboard's application state, refresh task, pending request, export session,
status, and render cache together. This gives each dashboard an independent
refresh and recording lifecycle.

The runtime assigns a generation number to requested refresh state. When a
newer request replaces it, results from the older generation are discarded.
This prevents a slow query from overwriting data requested by a later action.
The runtime also restores annotation providers after polling and coordinates
recording finalization on shutdown.

## Rendering and exports

`ui/` draws the terminal interface with Ratatui. It calculates panel positions,
mouse targets, and scroll limits. Panel rendering includes shared measurement
for table and error content, along with graph geometry and drawing code.

The UI receives `DashboardView` and `WorkspaceView` values that borrow application
state without allowing changes to it. Drawing returns a `RenderResult` with
information needed for later input, such as the displayed annotation cluster.
The runtime stores that result. This makes the effect of drawing explicit.

`export/` creates SVG and PNG output and records dashboard frames. Its
`ExportSession` holds the export configuration and recording state for one
dashboard. Output code handles file writing, SVG code handles drawing, and
recording code manages frames and manifests.

Exports also read application views. They share layout and formatting functions
with the UI, which keeps file output consistent with the terminal display.
The dashboard definitions use Ratatui color types, so these module boundaries
remain internal to the application.

## Prometheus and annotations

`prom.rs` handles communication with Prometheus. It builds HTTP requests,
configures TLS, decodes responses, and determines which failures can be retried.
Application code uses its query results without handling transport details.

`annotations/` manages annotation events and their state. The provider interface
separates event retrieval from the code that uses the events. File and command
sources implement that interface, while the JSONL codec handles parsing. This
keeps event processing independent of where the events come from.
