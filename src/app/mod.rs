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

mod dynamic;
mod fetch;
mod navigation;
mod panel;
pub(crate) mod panel_scroll;
mod query;
pub(crate) mod refresh;
mod search;
mod state;
mod theme;
mod time;
pub(crate) mod variables;

pub(crate) use theme::Theme;

#[cfg(test)]
pub(crate) use panel::test_runtime;
pub(crate) use panel::{PanelRuntime, SeriesView, YAxisMode, default_queries};
pub(crate) use query::{DEFAULT_SCRAPE_INTERVAL, QueryIntervals, resolve_step_policy};
pub(crate) use refresh::RefreshCompletion;
pub(crate) use search::SearchAcceptance;
pub(crate) use state::{
    AppCommand, AppMode, AppState, DashboardView, RefreshSchedule, RefreshWindow, RuntimeConfig,
    WorkspaceView, view_default_intervals, view_is_live, view_is_selected, view_panel,
    view_panel_index, view_search_document, view_selected_panel_id, view_time_bounds,
    view_variable_warning,
};
