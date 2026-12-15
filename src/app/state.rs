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

use super::panel::PanelRuntime;
use super::panel_scroll::PanelScrollState;
use super::refresh::{RefreshCompletion, RefreshDelta, RefreshSnapshot};
use super::search::{DocumentChanged, SearchAcceptance, SearchDocument, SearchItem, SearchState};
use crate::app::Theme;
use crate::app::navigation::{NavigationCommand, NavigationState, ViewOptions};
#[cfg(test)]
use crate::app::query::DEFAULT_SCRAPE_INTERVAL;
use crate::app::query::{QueryIntervals, StepPolicy};
use crate::app::time::TimeState;
use crate::app::variables::{Picker, PickerAction, VariableRuntime, VariableUpdate};
use crate::dashboard::panel::PanelType;
use crate::dashboard::{
    DashboardItemId, DashboardModel, DashboardSpec, PanelId, TabGroupId, VariableDeclarations,
};
use crate::prom;
use anyhow::Result;
use ratatui::style::Color;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Application mode.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum AppMode {
    Normal,
    Search,
    Variables,
    Fullscreen,
    Inspect,
    FullscreenInspect,
}

/// Everything the composition root knows before a dashboard becomes live.
///
/// One record is handed to [`AppState::new`] so startup never assigns
/// individual aggregate fields afterwards.
#[derive(Debug, Clone)]
pub(crate) struct RuntimeConfig {
    pub(crate) prometheus: prom::PromClient,
    pub(crate) range: Duration,
    pub(crate) step_policy: StepPolicy,
    pub(crate) refresh_every: Duration,
    pub(crate) theme: Theme,
    pub(crate) threshold_marker: String,
    pub(crate) autogrid_enabled: bool,
    pub(crate) autogrid_color: Color,
    pub(crate) scrape_interval: Duration,
    pub(crate) variable_declarations: VariableDeclarations,
    pub(crate) initial_values: HashMap<String, String>,
    pub(crate) variable_overrides: HashMap<String, String>,
}

/// An explicit, narrow change to the application aggregate.
///
/// Commands replace direct field mutation by callers outside the aggregate.
#[derive(Debug, Clone)]
pub(crate) enum AppCommand {
    SetMode(AppMode),
    ClearAnnotationModal,
    ToggleAnnotationVisibility,
    SelectItem(Option<DashboardItemId>),
    SetCursor(f64),
    ClearCursor,
    AdjustDocumentScroll(isize),
    SetDocumentScroll(usize),
    SearchCancel,
    SearchEdit(char),
    SearchBackspace,
    SearchOpen,
    Picker(PickerAction),
    ToggleAutogrid,
    ToggleDebugBar,
}

/// What a command changed, if anything.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AppDelta {
    None,
    ModeChanged,
    AnnotationModalChanged,
    SelectionChanged,
}

/// Result of accepting a search query.
pub(crate) struct SearchAcceptanceResult {
    pub(crate) id: DashboardItemId,
    pub(crate) acceptance: SearchAcceptance,
}

/// Looks up a panel by identity from an immutable view.
pub(crate) fn view_panel<'a>(view: &DashboardView<'a>, id: &PanelId) -> Option<&'a PanelRuntime> {
    view.panels.iter().find(|panel| &panel.id == id)
}

/// Selected panel identity from an immutable view.
pub(crate) fn view_selected_panel_id(view: &DashboardView<'_>) -> Option<PanelId> {
    view.navigation.selected_panel_id()
}

/// Index of a panel identity in an immutable view.
pub(crate) fn view_panel_index(view: &DashboardView<'_>, id: &PanelId) -> Option<usize> {
    view.panels.iter().position(|panel| &panel.id == id)
}

/// Builds the searchable document from an immutable view.
pub(crate) fn view_search_document(view: &DashboardView<'_>) -> SearchDocument {
    let items = view
        .layout
        .visible_items()
        .into_iter()
        .filter_map(|item| {
            let label = match &item.id {
                DashboardItemId::Row(row_id) => view.layout.row(*row_id)?.title.clone(),
                DashboardItemId::Tabs(group_id) => {
                    let group = view.layout.tabs(*group_id)?;
                    group
                        .active
                        .and_then(|index| group.tabs.get(index).map(|tab| (index, tab)))
                        .map_or_else(
                            || "No tabs".to_string(),
                            |(index, tab)| crate::dashboard::tab_title(&tab.title, index),
                        )
                }
                DashboardItemId::Panel(id) => view_panel(view, id)?.spec.title.clone(),
            };
            Some(SearchItem::new(item.id.clone(), label))
        })
        .collect();
    SearchDocument::new(items)
}

/// Current variable warning from an immutable view.
pub(crate) fn view_variable_warning(view: &DashboardView<'_>) -> Option<String> {
    view.variables.warning().map(str::to_owned)
}

/// Displayed time window from an immutable view.
pub(crate) fn view_time_bounds(view: &DashboardView<'_>) -> (f64, f64) {
    view.time.time_bounds()
}

/// Whether the displayed window is live, from an immutable view.
pub(crate) fn view_is_live(view: &DashboardView<'_>) -> bool {
    view.time.is_live()
}

/// Whether a document item is selected, from an immutable view.
pub(crate) fn view_is_selected(view: &DashboardView<'_>, id: &DashboardItemId) -> bool {
    view.navigation.is_selected(id)
}

/// Query intervals for panels without explicit options.
pub(crate) fn view_default_intervals(view: &DashboardView<'_>) -> QueryIntervals {
    QueryIntervals::for_policy(
        view.time.range(),
        view.step_policy,
        view.scrape_interval,
        None,
        None,
    )
}

/// Refresh cadence and last completion time, returned together.
#[derive(Debug, Clone, Copy)]
pub(crate) struct RefreshSchedule {
    pub(crate) every: Duration,
    pub(crate) last: Instant,
}

/// Time-window inputs for scheduling an annotation refresh.
#[derive(Debug, Clone, Copy)]
pub(crate) struct RefreshWindow {
    pub(crate) end_ts: i64,
    pub(crate) view_end_ts: i64,
    pub(crate) range: Duration,
}

/// Immutable projection handed to renderers, exporters, and tests.
///
/// It carries no mutation methods, so consumers can observe the aggregate
/// without changing it.
#[derive(Debug, Clone, Copy)]
pub(crate) struct DashboardView<'a> {
    pub(crate) prometheus: &'a prom::PromClient,
    pub(crate) annotations: &'a crate::annotations::AnnotationState,
    pub(crate) annotation_modal: Option<&'a crate::annotations::AnnotationModal>,
    pub(crate) step_policy: StepPolicy,
    pub(crate) scrape_interval: Duration,
    pub(crate) refresh_every: Duration,
    pub(crate) panels: &'a [PanelRuntime],
    pub(crate) title: &'a str,
    pub(crate) variables: &'a VariableRuntime,
    pub(crate) skipped_panels: usize,
    pub(crate) layout: &'a DashboardModel,
    pub(crate) theme: &'a Theme,
    pub(crate) mode: AppMode,
    pub(crate) search: &'a SearchState,
    pub(crate) picker: &'a Picker,
    pub(crate) time: &'a TimeState,
    pub(crate) navigation: &'a NavigationState,
    pub(crate) view_options: &'a ViewOptions,
    pub(crate) panel_scroll: &'a PanelScrollState,
    pub(crate) document_scroll: usize,
    pub(crate) threshold_marker: &'a str,
    pub(crate) autogrid_color: Color,
}

impl<'a> DashboardView<'a> {
    /// Returns itself so view-typed helpers compose with state-typed callers.
    pub(crate) fn view(&self) -> &DashboardView<'a> {
        self
    }
}

/// Read-only projection of the workspace used by the controller and renderer.
/// It borrows every dashboard field it needs, so drawing cannot mutate state.
#[derive(Debug, Clone)]
pub(crate) struct WorkspaceView<'a> {
    pub(crate) active_index: usize,
    pub(crate) dashboard_count: usize,
    pub(crate) titles: Vec<String>,
    pub(crate) dashboard: DashboardView<'a>,
    pub(crate) status: Option<&'a str>,
    pub(crate) recording: bool,
}

impl<'a> WorkspaceView<'a> {
    pub(crate) fn dashboard(&self) -> &DashboardView<'a> {
        &self.dashboard
    }

    pub(crate) fn has_tabs(&self) -> bool {
        self.dashboard_count > 1
    }
}

/// The aggregate's fields. It has no methods of its own; all mutation goes
/// through `AppState` commands and all observation through `DashboardView`.
#[derive(Debug)]
pub(crate) struct AppStateData {
    /// Prometheus client for making requests.
    pub(crate) prometheus: prom::PromClient,
    /// Optional external point-event state.
    pub(crate) annotations: crate::annotations::AnnotationState,
    /// Active annotation exploration modal, if any.
    pub(crate) annotation_modal: Option<crate::annotations::AnnotationModal>,
    /// Exact configured step, or automatic range-aware selection.
    pub(crate) step_policy: StepPolicy,
    /// Prometheus scrape interval, used for `$__rate_interval`.
    pub(crate) scrape_interval: Duration,
    /// How often to refresh data.
    pub(crate) refresh_every: Duration,
    /// List of panels.
    pub(crate) panels: Vec<PanelRuntime>,
    /// Timestamp of the last successful refresh.
    pub(crate) last_refresh: Instant,
    /// Dashboard title.
    pub(crate) title: String,
    /// Resolved variable state: selections, options, errors, classic values.
    pub(crate) variables: VariableRuntime,
    pub(crate) dynamic: Option<super::dynamic::DynamicDashboard>,
    /// Count of panels skipped during import.
    pub(crate) skipped_panels: usize,
    /// Normalized dashboard document and its mutable row/tab visibility.
    pub(crate) layout: DashboardModel,
    /// UI Theme.
    pub(crate) theme: Theme,
    /// Current application mode: runtime interaction state, not document state.
    pub(crate) mode: AppMode,
    /// Search query and selected result position.
    pub(crate) search: SearchState,
    picker: Picker,
    /// Whether the visible document changed since derived projections were reconciled.
    pub(crate) document_changed: bool,
    /// Time window, panning, and inspection cursor.
    pub(crate) time: TimeState,
    /// Selection of visible document items.
    pub(crate) navigation: NavigationState,
    /// Presentation toggles.
    pub(crate) view_options: ViewOptions,
    /// Panel body scroll offsets.
    pub(crate) panel_scroll: PanelScrollState,
    /// Document-level scroll offset, owned by the aggregate's command path.
    pub(crate) document_scroll: usize,
    /// Global marker set for rendering thresholds
    pub(crate) threshold_marker: String,
    /// Color used for automatic grid lines and labels.
    pub(crate) autogrid_color: Color,
}

/// Global application state. Production callers use [`AppState::view`] to read
/// and [`AppState::dispatch`] to change it; its single field is private.
#[derive(Debug)]
pub(crate) struct AppState {
    data: AppStateData,
}

#[cfg(test)]
impl AppState {
    /// Test-only direct access to the aggregate's fields.
    pub(crate) fn data_mut(&mut self) -> &mut AppStateData {
        &mut self.data
    }
}

#[cfg(test)]
impl std::ops::Deref for AppState {
    type Target = AppStateData;

    fn deref(&self) -> &Self::Target {
        &self.data
    }
}

#[cfg(test)]
impl std::ops::DerefMut for AppState {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.data
    }
}

impl AppState {
    /// Composes the aggregate from its startup inputs.
    pub(crate) fn new(
        config: RuntimeConfig,
        spec: DashboardSpec,
        annotations: crate::annotations::AnnotationState,
    ) -> Self {
        let RuntimeConfig {
            prometheus,
            range,
            step_policy,
            refresh_every,
            theme,
            threshold_marker,
            autogrid_enabled,
            autogrid_color,
            scrape_interval,
            variable_declarations,
            initial_values,
            variable_overrides,
        } = config;
        let panels = spec
            .panels
            .iter()
            .enumerate()
            .map(|(index, panel)| {
                PanelRuntime::from_spec(PanelId::source(index), Arc::clone(panel))
            })
            .collect();
        let mut layout = DashboardModel::from_spec(spec);
        let view = layout.view();
        let selected_item = layout.first_visible();
        let (title, skipped_panels) = (view.title, view.skipped_panels);
        layout.set_variable_declarations(variable_declarations);
        let mut view_options = ViewOptions::default();
        view_options.set_autogrid_enabled(autogrid_enabled);
        let variables = VariableRuntime::from_declarations(
            layout.variable_declarations(),
            initial_values,
            variable_overrides,
        );
        Self {
            data: AppStateData {
                prometheus,
                annotations,
                annotation_modal: None,
                step_policy,
                scrape_interval,
                refresh_every,
                panels,
                last_refresh: Instant::now() - refresh_every,
                title,
                variables,
                dynamic: None,
                skipped_panels,
                layout,
                theme,
                mode: AppMode::Normal,
                search: SearchState::default(),
                picker: Picker::default(),
                document_changed: false,
                time: TimeState::new(range, chrono::Utc::now().timestamp()),
                navigation: NavigationState::new(selected_item),
                view_options,
                panel_scroll: PanelScrollState::default(),
                document_scroll: 0,
                threshold_marker,
                autogrid_color,
            },
        }
    }

    /// Builds an application state from materialized panels in tests.
    #[cfg(test)]
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new_test(
        prometheus: prom::PromClient,
        range: Duration,
        step_policy: impl Into<StepPolicy>,
        refresh_every: Duration,
        title: String,
        panels: Vec<PanelRuntime>,
        skipped_panels: usize,
        theme: Theme,
        threshold_marker: String,
    ) -> Self {
        let mut panels = panels;
        for (index, panel) in panels.iter_mut().enumerate() {
            panel.id = PanelId::source(index);
        }
        let spec = DashboardSpec {
            title,
            panels: panels.iter().map(|panel| panel.spec.clone()).collect(),
            layout: crate::dashboard::DashboardLayout::flat(panels.len()),
            skipped_panels,
            ..DashboardSpec::default()
        };
        let mut state = Self::new(
            RuntimeConfig {
                prometheus,
                range,
                step_policy: step_policy.into(),
                refresh_every,
                theme,
                threshold_marker,
                autogrid_enabled: true,
                autogrid_color: Color::DarkGray,
                scrape_interval: DEFAULT_SCRAPE_INTERVAL,
                variable_declarations: VariableDeclarations::default(),
                initial_values: HashMap::new(),
                variable_overrides: HashMap::new(),
            },
            spec,
            crate::annotations::AnnotationState::from_path(None),
        );
        state.panels = panels;
        state
    }

    /// Immutable view for renderers and exporters.
    pub(crate) fn view(&self) -> DashboardView<'_> {
        DashboardView {
            prometheus: &self.data.prometheus,
            annotations: &self.data.annotations,
            annotation_modal: self.data.annotation_modal.as_ref(),
            step_policy: self.data.step_policy,
            scrape_interval: self.data.scrape_interval,
            refresh_every: self.data.refresh_every,
            panels: &self.data.panels,
            title: &self.data.title,
            variables: &self.data.variables,
            skipped_panels: self.data.skipped_panels,
            layout: &self.data.layout,
            theme: &self.data.theme,
            mode: self.data.mode,
            search: &self.data.search,
            picker: &self.data.picker,
            time: &self.data.time,
            navigation: &self.data.navigation,
            view_options: &self.data.view_options,
            panel_scroll: &self.data.panel_scroll,
            document_scroll: self.data.document_scroll,
            threshold_marker: &self.data.threshold_marker,
            autogrid_color: self.data.autogrid_color,
        }
    }

    /// Applies one explicit command and reports what changed.
    pub(crate) fn dispatch(&mut self, command: AppCommand) -> AppDelta {
        match command {
            AppCommand::SetMode(mode) => {
                self.data.mode = mode;
                AppDelta::ModeChanged
            }
            AppCommand::ClearAnnotationModal => {
                self.data.annotation_modal = None;
                AppDelta::AnnotationModalChanged
            }
            AppCommand::ToggleAnnotationVisibility => {
                self.data.annotations.toggle_visibility();
                AppDelta::None
            }
            AppCommand::SelectItem(item) => {
                self.data.navigation.set_selected_item(item);
                AppDelta::SelectionChanged
            }
            AppCommand::SetCursor(value) => {
                self.data.time.set_cursor(value);
                AppDelta::None
            }
            AppCommand::ClearCursor => {
                self.data.time.clear_cursor();
                AppDelta::None
            }
            AppCommand::AdjustDocumentScroll(delta) => {
                let current = self.data.document_scroll;
                self.data.document_scroll = if delta < 0 {
                    current.saturating_sub(delta.unsigned_abs())
                } else {
                    current.saturating_add(delta as usize)
                };
                AppDelta::None
            }
            AppCommand::SetDocumentScroll(offset) => {
                self.data.document_scroll = offset;
                AppDelta::None
            }
            AppCommand::Picker(action) => {
                let data = &mut self.data;
                match action {
                    PickerAction::Open => {
                        data.picker = data.variables.open_picker();
                        data.mode = AppMode::Variables;
                    }
                    PickerAction::Cancel => {
                        data.picker = Picker::default();
                        data.mode = AppMode::Normal;
                    }
                    PickerAction::Apply => {
                        if data.variables.apply_picker(&data.picker) {
                            data.picker = Picker::default();
                            data.mode = AppMode::Normal;
                        }
                    }
                    edit => data.picker.edit(edit),
                }
                AppDelta::None
            }
            AppCommand::SearchCancel => {
                self.data.search.cancel();
                AppDelta::None
            }
            AppCommand::SearchEdit(character) => {
                self.data.search.edit(character);
                AppDelta::None
            }
            AppCommand::SearchBackspace => {
                self.data.search.backspace();
                AppDelta::None
            }
            AppCommand::SearchOpen => {
                self.data.search.open();
                AppDelta::None
            }
            AppCommand::ToggleAutogrid => {
                self.data.view_options.toggle_autogrid();
                AppDelta::None
            }
            AppCommand::ToggleDebugBar => {
                self.data.view_options.toggle_debug_bar();
                AppDelta::None
            }
        }
    }

    /// Refresh scheduling query: how often this dashboard refreshes and when
    /// it last completed, as one record.
    pub(crate) fn refresh_schedule(&self) -> super::RefreshSchedule {
        super::RefreshSchedule {
            every: self.data.refresh_every,
            last: self.data.last_refresh,
        }
    }

    /// Inputs the workspace needs to schedule an annotation refresh.
    pub(crate) fn refresh_window(&self) -> super::RefreshWindow {
        super::RefreshWindow {
            end_ts: chrono::Utc::now().timestamp() - self.data.time.time_offset().as_secs() as i64,
            view_end_ts: self.data.time.view_end_ts(),
            range: self.data.time.range(),
        }
    }

    /// Takes the annotation provider out for an in-flight refresh.
    pub(crate) fn take_annotation_provider(
        &mut self,
    ) -> Option<Box<dyn crate::annotations::AnnotationProvider>> {
        self.data.annotations.take_provider()
    }

    /// Restores an annotation provider after a refresh was collected.
    pub(crate) fn restore_annotation_provider(
        &mut self,
        provider: Box<dyn crate::annotations::AnnotationProvider>,
        poll: Option<crate::annotations::ProviderPoll>,
    ) {
        self.data
            .annotations
            .restore_provider_after_refresh(provider, poll);
    }

    /// Records a failed dashboard refresh in the refresh clock. The status
    /// line is owned by runtime, which writes the user-visible message.
    pub(crate) fn mark_refresh_failed(&mut self) {
        self.data.last_refresh = Instant::now();
    }

    /// Reconciles panel body scroll against a fresh set of identities and
    /// geometries supplied by the layout owner.
    pub(crate) fn reconcile_panel_body_scroll(
        &mut self,
        present: &std::collections::HashSet<PanelId>,
        geometries: &[super::panel_scroll::PanelBodyGeometry],
    ) {
        self.data.panel_scroll.reconcile(present, geometries);
    }

    /// Scrolls the selected panel body by one explicit action.
    pub(crate) fn scroll_selected_body(
        &mut self,
        geometry: &super::panel_scroll::PanelBodyGeometry,
        action: super::panel_scroll::BodyScrollAction,
    ) {
        self.data.panel_scroll.scroll(geometry, action);
    }

    /// Applies the annotation modal key using the aggregate's private owners.
    pub(crate) fn annotation_modal_key(&mut self, key: crossterm::event::KeyEvent, rows: usize) {
        use crossterm::event::KeyCode;
        match key.code {
            KeyCode::Esc => {
                let _ = self.dispatch(AppCommand::ClearAnnotationModal);
            }
            KeyCode::Enter => {
                let next_filter = match self.data.annotation_modal.as_ref() {
                    Some(crate::annotations::AnnotationModal::TagFilter(state)) => {
                        Some(state.draft().clone())
                    }
                    Some(crate::annotations::AnnotationModal::Cluster(_)) | None => None,
                };
                self.data.annotation_modal = None;
                if let Some(filter) = next_filter {
                    self.data.annotations.set_filter(filter);
                }
            }
            KeyCode::Up | KeyCode::Char('k') => match self.data.annotation_modal.as_mut() {
                Some(crate::annotations::AnnotationModal::Cluster(state)) => state.move_by(-1),
                Some(crate::annotations::AnnotationModal::TagFilter(state)) => state.move_by(-1),
                None => {}
            },
            KeyCode::Down | KeyCode::Char('j') => match self.data.annotation_modal.as_mut() {
                Some(crate::annotations::AnnotationModal::Cluster(state)) => state.move_by(1),
                Some(crate::annotations::AnnotationModal::TagFilter(state)) => state.move_by(1),
                None => {}
            },
            KeyCode::PageUp | KeyCode::PageDown => {
                let direction = if key.code == KeyCode::PageUp { -1 } else { 1 };
                if let Some(crate::annotations::AnnotationModal::Cluster(state)) =
                    self.data.annotation_modal.as_mut()
                {
                    state.move_page(direction, rows);
                }
            }
            KeyCode::Char(' ') => {
                if let Some(crate::annotations::AnnotationModal::TagFilter(state)) =
                    self.data.annotation_modal.as_mut()
                {
                    state.toggle_selected();
                }
            }
            KeyCode::Char('c') => {
                if let Some(crate::annotations::AnnotationModal::TagFilter(state)) =
                    self.data.annotation_modal.as_mut()
                {
                    state.clear();
                }
            }
            _ => {}
        }
    }

    /// Accepts the active search query and returns the selected item to apply.
    pub(crate) fn accept_search(&mut self) -> Option<SearchAcceptanceResult> {
        let document = self.search_document();
        self.data
            .search
            .accept(&document)
            .map(|item| SearchAcceptanceResult {
                id: item.id,
                acceptance: item.acceptance,
            })
    }

    /// Zoom in: halve the time range.
    pub(crate) fn zoom_in(&mut self) {
        self.data.time.zoom_in();
    }

    /// Zoom out: double the time range.
    pub(crate) fn zoom_out(&mut self) {
        self.data.time.zoom_out();
    }

    /// Pan left: shift the time window backward.
    pub(crate) fn pan_left(&mut self) {
        self.data.time.pan_left();
    }

    /// Pan right: shift the time window forward (toward "now").
    pub(crate) fn pan_right(&mut self) {
        self.data.time.pan_right();
    }

    /// Reset to live mode (time_offset = 0).
    pub(crate) fn reset_to_live(&mut self) {
        self.data.time.reset_live();
    }

    /// Moves the inspection cursor to the center of the displayed time window.
    pub(crate) fn center_cursor(&mut self) {
        self.data.time.center_cursor();
    }

    /// Move cursor left/right by one step.
    pub(crate) fn move_cursor(&mut self, direction: i32) {
        let step = self.default_intervals().step;
        self.data.time.move_cursor(direction, step);
    }

    /// Automatically scroll to ensure the selected panel is visible.
    pub(crate) fn scroll_to_selected_panel(&mut self) {
        if let Some(panel) = self
            .selected_panel_id()
            .as_ref()
            .and_then(|id| self.panel(id))
            && let Some(grid) = panel.spec.grid
        {
            let py = grid.y;
            let ph = grid.h;
            let scroll_y = self.data.document_scroll as i32;
            let visible_height = 20;

            if py < scroll_y {
                self.data.document_scroll = py as usize;
            } else if py + ph > scroll_y + visible_height {
                self.data.document_scroll = (py + ph - visible_height).max(0) as usize;
            }
        }
    }

    /// Whether the initial variable load has run.
    pub(crate) fn variables_loaded(&self) -> bool {
        self.data.variables.is_loaded()
    }

    #[cfg(test)]
    pub(crate) fn apply_layout(&mut self, layout: crate::dashboard::DashboardLayout) {
        *self.data.layout.test_layout_mut() = layout;
        self.data
            .navigation
            .set_selected_item(self.data.layout.first_visible());
        self.scroll_to_selected_panel();
        self.report_document_change();
    }

    /// Reassigns source identities after tests replace the materialized panel list.
    #[cfg(test)]
    pub(crate) fn reindex_panels_for_test(&mut self) {
        for (index, panel) in self.data.panels.iter_mut().enumerate() {
            panel.id = PanelId::source(index);
        }
    }

    pub(crate) fn selected_panel_id(&self) -> Option<PanelId> {
        self.data.navigation.selected_panel_id()
    }

    pub(crate) fn selected_panel_index(&self) -> Option<usize> {
        self.selected_panel_id()
            .as_ref()
            .and_then(|id| self.panel_index(id))
    }

    pub(crate) fn panel_index(&self, id: &PanelId) -> Option<usize> {
        super::view_panel_index(&self.view(), id)
    }

    pub(crate) fn panel(&self, id: &PanelId) -> Option<&PanelRuntime> {
        self.data.panels.iter().find(|panel| &panel.id == id)
    }

    pub(crate) fn panel_mut(&mut self, id: &PanelId) -> Option<&mut PanelRuntime> {
        self.data.panels.iter_mut().find(|panel| &panel.id == id)
    }

    #[cfg(test)]
    pub(crate) fn visible_panel_indices(&self) -> Vec<usize> {
        self.data
            .layout
            .visible_panel_ids()
            .iter()
            .filter_map(|id| self.panel_index(id))
            .collect()
    }

    /// Builds the searchable projection of the current visible document.
    ///
    /// Labels are resolved here, where dashboard structure, panel specs, and
    /// presentation rules are available, so search never imports the UI.
    pub(crate) fn search_document(&self) -> SearchDocument {
        let items = self
            .data
            .layout
            .visible_items()
            .into_iter()
            .filter_map(|item| {
                let label = match &item.id {
                    DashboardItemId::Row(row_id) => self.data.layout.row(*row_id)?.title.clone(),
                    DashboardItemId::Tabs(group_id) => {
                        let group = self.data.layout.tabs(*group_id)?;
                        group
                            .active
                            .and_then(|index| group.tabs.get(index).map(|tab| (index, tab)))
                            .map_or_else(
                                || "No tabs".to_string(),
                                |(index, tab)| crate::dashboard::tab_title(&tab.title, index),
                            )
                    }
                    DashboardItemId::Panel(id) => self.panel(id)?.spec.title.clone(),
                };
                Some(SearchItem::new(item.id.clone(), label))
            })
            .collect();
        SearchDocument::new(items)
    }

    /// Marks the visible document as changed for derived projections.
    pub(super) fn report_document_change(&mut self) {
        self.data.document_changed = true;
    }

    /// Takes the pending document-change signal, if the document changed.
    pub(crate) fn take_document_change(&mut self) -> Option<DocumentChanged> {
        std::mem::take(&mut self.data.document_changed).then_some(DocumentChanged)
    }

    /// Reconciles derived projections after the document changed.
    pub(crate) fn apply_document_change(&mut self) {
        if self.take_document_change().is_some() {
            let document = self.search_document();
            self.data.search.reconcile(&document);
        }
    }

    // The remaining methods in this block are orchestration: they feed explicit
    // inputs to the dynamic feature and apply the returned delta to app state.
    // Reconciliation itself lives entirely in `app::dynamic`.

    pub(crate) fn configure_dynamic(&mut self) {
        self.data.dynamic = super::dynamic::DynamicDashboard::configure(
            &self.data.layout,
            &self.data.panels,
            self.data.step_policy,
            self.data.scrape_interval,
        );
        if self.data.dynamic.is_some() {
            let _ = self.reconcile_dynamic();
        }
    }

    pub(crate) fn reconcile_dynamic(&mut self) -> Vec<usize> {
        let Some(dynamic) = self.data.dynamic.as_mut() else {
            return Vec::new();
        };
        let delta = dynamic.reconcile(
            &mut self.data.layout,
            &mut self.data.panels,
            &self.data.variables,
            self.data.time.range(),
            self.data.time.view_end_ts(),
        );
        self.apply_dynamic_delta(delta)
    }

    pub(crate) fn evaluate_dynamic_visibility(&mut self) {
        let Some(dynamic) = self.data.dynamic.as_mut() else {
            return;
        };
        let delta = dynamic.refresh_visibility(
            &mut self.data.layout,
            &self.data.panels,
            &self.data.variables,
            self.data.time.range(),
        );
        if delta.document_changed {
            self.report_document_change();
        }
        self.finalize_dynamic_selection();
    }

    fn apply_dynamic_delta(&mut self, delta: super::dynamic::DynamicDelta) -> Vec<usize> {
        if delta.document_changed {
            self.report_document_change();
        }
        // Panel body scroll belongs to stable identity; drop entries for panels
        // that no longer exist after materialization.
        self.retain_panel_scroll();
        if self.selected_panel_id().is_none() {
            let selected = self.data.navigation.take_selected_item();
            self.data.navigation.set_selected_item(
                selected.and_then(|item| self.data.layout.nearest_visible_ancestor(item)),
            );
        }
        self.evaluate_dynamic_visibility();
        delta
            .newly_active_panels
            .iter()
            .filter_map(|id| self.panel_index(id))
            .collect()
    }

    fn finalize_dynamic_selection(&mut self) {
        self.data.navigation.reconcile(&self.data.layout);
        if self.selected_panel_index().is_none() {
            self.data.mode = match self.data.mode {
                AppMode::Fullscreen => AppMode::Normal,
                AppMode::FullscreenInspect => AppMode::Inspect,
                mode => mode,
            };
        }
    }

    fn retain_panel_scroll(&mut self) {
        let present = self
            .data
            .panels
            .iter()
            .map(|panel| panel.id.clone())
            .collect::<HashSet<_>>();
        self.data.panel_scroll.reconcile(&present, &[]);
    }

    #[cfg(test)]
    pub(crate) fn query_eligible_indices(&self) -> Vec<usize> {
        match &self.data.dynamic {
            None => self.visible_panel_indices(),
            Some(dynamic) => dynamic.eligible_indices(
                &self.data.panels,
                &self.data.variables,
                self.data.time.range(),
            ),
        }
    }

    #[cfg(test)]
    pub(crate) fn search_results(&self) -> Vec<DashboardItemId> {
        self.data.search.results(&self.search_document())
    }

    /// Selects the previous visible dashboard item.
    pub(crate) fn select_previous_item(&mut self) {
        self.data.navigation.select_previous(&self.data.layout);
        self.scroll_to_selected_panel();
    }

    /// Selects the next visible dashboard item.
    pub(crate) fn select_next_item(&mut self) {
        self.data.navigation.select_next(&self.data.layout);
        self.scroll_to_selected_panel();
    }

    fn ensure_selection_visible(&mut self) {
        self.data.navigation.ensure_visible(&self.data.layout);
        self.scroll_to_selected_panel();
    }

    /// Applies a navigation command to the document and returns newly visible
    /// panel indices.
    fn apply_navigation_command(&mut self, command: NavigationCommand) -> Option<Vec<usize>> {
        let newly_visible = match command {
            NavigationCommand::ToggleRow(row_id, collapsed) => {
                self.data.layout.row(row_id)?;
                self.data.layout.set_row_collapsed(row_id, collapsed)
            }
            NavigationCommand::ActivateTab(id, index) => {
                let valid = self
                    .data
                    .layout
                    .tabs(id)
                    .is_some_and(|group| index < group.tabs.len());
                if !valid {
                    return None;
                }
                self.data.layout.set_active_tab(id, index)
            }
        };
        self.report_document_change();
        self.reconcile_visible_annotation_targets();
        self.ensure_selection_visible();
        Some(
            newly_visible
                .into_iter()
                .filter_map(|id| self.panel_index(&id))
                .collect(),
        )
    }

    pub(crate) async fn set_selected_row_collapsed(
        &mut self,
        collapsed: bool,
    ) -> Result<Option<Vec<usize>>> {
        let Some(command) = self.data.navigation.collapse_row(collapsed) else {
            return Ok(None);
        };
        Ok(self.apply_navigation_command(command))
    }

    pub(crate) async fn toggle_selected_row(&mut self) -> Result<Option<Vec<usize>>> {
        let Some(command) = self.data.navigation.toggle_row(&self.data.layout) else {
            return Ok(None);
        };
        Ok(self.apply_navigation_command(command))
    }

    pub(crate) async fn activate_tab(
        &mut self,
        id: TabGroupId,
        index: usize,
    ) -> Result<Option<Vec<usize>>> {
        let Some(command) = self
            .data
            .navigation
            .activate_tab(&self.data.layout, id, index)
        else {
            return Ok(None);
        };
        Ok(self.apply_navigation_command(command))
    }

    pub(crate) async fn move_selected_tab(
        &mut self,
        direction: isize,
    ) -> Result<Option<Vec<usize>>> {
        let Some(command) = self
            .data
            .navigation
            .move_selected_tab(&self.data.layout, direction)
        else {
            return Ok(None);
        };
        Ok(self.apply_navigation_command(command))
    }

    pub(crate) fn enter_selected_tab(&mut self) {
        self.data.navigation.enter_tab(&self.data.layout);
    }

    /// Compatibility wrapper for panel-only fullscreen navigation.
    pub(crate) fn select_previous_panel(&mut self) {
        self.data
            .navigation
            .select_previous_panel(&self.data.layout);
        self.scroll_to_selected_panel();
    }

    /// Compatibility wrapper for panel-only fullscreen navigation.
    pub(crate) fn select_next_panel(&mut self) {
        self.data.navigation.select_next_panel(&self.data.layout);
        self.scroll_to_selected_panel();
    }

    /// Opens a cluster modal over the events supplied by the runtime render
    /// cache. The dashboard itself never retains render-owned output.
    pub(crate) fn open_annotation_cluster(
        &mut self,
        events: Vec<crate::annotations::AnnotationEvent>,
    ) {
        if let Some(modal) = crate::annotations::ClusterModalState::new(events) {
            self.data.annotation_modal = Some(crate::annotations::AnnotationModal::Cluster(modal));
        }
    }

    pub(crate) fn open_tag_filter_modal(&mut self) {
        if let Some(modal) = self.data.annotations.new_tag_filter_modal() {
            self.data.annotation_modal =
                Some(crate::annotations::AnnotationModal::TagFilter(modal));
        }
    }

    #[cfg(test)]
    pub(crate) async fn refresh_initial(&mut self) -> Result<()> {
        self.refresh_with(VariableUpdate::Load).await?;
        // Startup has no user selection to preserve; resolve options/conditions first.
        self.data
            .navigation
            .set_selected_item(self.data.layout.first_visible());
        Ok(())
    }

    /// Intervals for queries without panel query options, such as variables.
    pub(crate) fn default_intervals(&self) -> QueryIntervals {
        QueryIntervals::for_policy(
            self.data.time.range(),
            self.data.step_policy,
            self.data.scrape_interval,
            None,
            None,
        )
    }

    #[cfg(test)]
    pub(crate) async fn refresh(&mut self) -> Result<()> {
        self.refresh_with(VariableUpdate::TimeRangeChange).await
    }

    #[cfg(test)]
    pub(crate) async fn refresh_periodic(&mut self) -> Result<()> {
        self.refresh_with(VariableUpdate::Tick).await
    }

    #[cfg(test)]
    async fn refresh_with(&mut self, requested_update: VariableUpdate) -> Result<()> {
        let end_ts = chrono::Utc::now().timestamp() - self.data.time.time_offset().as_secs() as i64;
        self.refresh_at(requested_update, end_ts).await
    }

    /// Returns the displayed time window bounds.
    #[cfg(test)]
    pub(crate) fn time_bounds(&self) -> (f64, f64) {
        self.data.time.time_bounds()
    }

    /// Installs declarations and the runtime that resolves them.
    #[cfg(test)]
    pub(crate) fn install_variables(
        &mut self,
        declarations: VariableDeclarations,
        initial_values: HashMap<String, String>,
        overrides: HashMap<String, String>,
    ) {
        self.data.layout.set_variable_declarations(declarations);
        self.data.variables = VariableRuntime::from_declarations(
            self.data.layout.variable_declarations(),
            initial_values,
            overrides,
        );
    }

    #[cfg(test)]
    pub(crate) fn variable_warning(&self) -> Option<String> {
        self.data.variables.warning().map(str::to_owned)
    }

    /// Captures the inputs the in-flight queries need. Interaction state is
    /// deliberately not part of this record.
    pub(crate) fn refresh_snapshot(&self) -> RefreshSnapshot {
        RefreshSnapshot {
            prometheus: self.data.prometheus.clone(),
            panels: self.data.panels.clone(),
            variables: self.data.variables.clone(),
            dynamic: self.data.dynamic.clone(),
            layout: self.data.layout.clone(),
            step_policy: self.data.step_policy,
            scrape_interval: self.data.scrape_interval,
            range: self.data.time.range(),
            end_ts: chrono::Utc::now().timestamp() - self.data.time.time_offset().as_secs() as i64,
            update: VariableUpdate::Tick,
            activation: None,
        }
    }

    /// Completes an activation refresh in place for tests that exercise app
    /// behavior alone. Activation queries data without advancing the refresh
    /// clock or taking the annotation provider, matching the workspace path.
    #[cfg(test)]
    pub(crate) async fn refresh_after_activation(&mut self, indices: Vec<usize>) {
        let end_ts = self.data.time.view_end_ts();
        let mut snapshot = self.refresh_snapshot();
        snapshot.update = VariableUpdate::Tick;
        snapshot.end_ts = end_ts;
        snapshot.activation = Some(indices);
        let completion = snapshot.execute().await;
        let _ = self.apply_refresh_completion(completion);
    }

    /// Runs a full refresh in place: annotations refresh concurrently with the
    /// query snapshot, then only explicit completion data is merged back.
    #[cfg(test)]
    async fn refresh_at(&mut self, update: VariableUpdate, end_ts: i64) -> Result<()> {
        let range = self.data.time.range();
        let annotation_context =
            crate::annotations::AnnotationRefreshContext::from_unix_window(end_ts, range);
        let mut annotations = std::mem::replace(
            &mut self.data.annotations,
            crate::annotations::AnnotationState::from_path(None),
        );
        let mut snapshot = self.refresh_snapshot();
        snapshot.update = update;
        // Keep the caller's end timestamp: tests and manual refreshes can pin
        // the displayed window.
        snapshot.end_ts = end_ts;
        let annotation_refresh = annotations.refresh(&annotation_context);
        let (_, completion) = tokio::join!(annotation_refresh, snapshot.execute());
        self.data.annotations = annotations;
        let delta = self.apply_refresh_completion(completion);
        if delta.annotation_targets_changed {
            self.reconcile_visible_annotation_targets();
        }
        Ok(())
    }

    /// Merges query-owned results by stable panel identity while leaving every
    /// interaction and presentation preference owned by the live state.
    pub(crate) fn apply_refresh_completion(
        &mut self,
        completion: RefreshCompletion,
    ) -> RefreshDelta {
        // The workspace consumes `annotation` and `error` before merging; a
        // completion that reaches this method carries only query-owned data.
        let RefreshCompletion {
            panels,
            mut variables,
            variable_report,
            dynamic,
            layout,
            view_end_ts,
            completed_at,
            ..
        } = completion;
        variables.apply_report(variable_report);
        variables.reconcile_picker(&mut self.data.picker);

        let live_views = self
            .data
            .panels
            .iter()
            .map(|panel| (panel.id.clone(), panel.view.clone()))
            .collect::<HashMap<_, _>>();
        let selected = self.data.navigation.take_selected_item();
        let order = panels
            .iter()
            .map(|result| result.id.clone())
            .collect::<Vec<_>>();
        let merged = panels
            .into_iter()
            .map(|result| {
                let mut panel = PanelRuntime::from_spec(result.id.clone(), result.spec);
                panel.data = result.data;
                if let Some(view) = live_views.get(&result.id) {
                    panel.view = view.clone();
                    panel.view.retain_series(&panel.data.series);
                }
                (result.id, panel)
            })
            .collect::<HashMap<_, _>>();
        self.data.panels = order
            .into_iter()
            .filter_map(|id| merged.get(&id).cloned())
            .collect();
        self.retain_panel_scroll();
        self.data.layout = layout;
        self.data.dynamic = dynamic;
        self.data.variables = variables;
        self.data.time.set_view_end_ts(view_end_ts);
        self.data.last_refresh = completed_at;
        self.data.navigation.set_selected_item(
            selected
                .and_then(|item| self.data.layout.nearest_visible_ancestor(item))
                .or_else(|| self.data.layout.first_visible()),
        );
        if self.selected_panel_index().is_none() {
            self.data.mode = match self.data.mode {
                AppMode::Fullscreen => AppMode::Normal,
                AppMode::FullscreenInspect => AppMode::Inspect,
                mode => mode,
            };
        }

        self.report_document_change();
        RefreshDelta {
            annotation_targets_changed: true,
        }
    }

    pub(crate) fn reconcile_visible_annotation_targets(&mut self) {
        let visible_panels = self
            .data
            .layout
            .visible_panel_ids()
            .into_iter()
            .collect::<HashSet<_>>();
        let titles = self
            .data
            .panels
            .iter()
            .filter(|panel| visible_panels.contains(&panel.id))
            .filter(|panel| panel.spec.panel_type == PanelType::Graph)
            .map(|panel| panel.spec.title.clone())
            .collect::<Vec<_>>();
        self.data.annotations.reconcile_targets(&titles);
    }
}

#[cfg(test)]
mod tests;
