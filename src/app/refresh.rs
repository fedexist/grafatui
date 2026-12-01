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

//! Explicit data flow for one dashboard refresh.
//!
//! A [`RefreshSnapshot`] carries only the inputs the in-flight queries need.
//! A [`RefreshCompletion`] carries only the results those queries produced,
//! keyed by stable [`PanelId`]. Interaction state (selection, mode, search,
//! scroll, view options) is never captured; `AppState::apply_refresh_completion`
//! merges query-owned results into the live state and returns a [`RefreshDelta`]
//! describing the derived projections that need reconciliation.

use super::dynamic::{DynamicDashboard, DynamicDelta, active_variable_scopes};
use super::fetch::{PanelFetchContext, fetch_panel_data};
use super::panel::{PanelData, PanelRuntime};
use super::query::{QueryIntervals, StepPolicy};
use super::variables::{VariableRefreshContext, VariableReport, VariableRuntime, VariableUpdate};
use crate::annotations::{AnnotationProvider, ProviderPoll};
use crate::dashboard::{DashboardModel, PanelId, PanelSpec, VariableScopeId};
use crate::prom;
use std::collections::HashSet;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Query-owned inputs captured when a refresh starts.
///
/// This record deliberately excludes interaction and presentation state. It
/// holds the documents and runtime values the queries read, plus the time and
/// query policy those queries run under.
pub(crate) struct RefreshSnapshot {
    pub(crate) prometheus: prom::PromClient,
    pub(crate) panels: Vec<PanelRuntime>,
    pub(crate) variables: VariableRuntime,
    pub(crate) dynamic: Option<DynamicDashboard>,
    pub(crate) layout: DashboardModel,
    pub(crate) step_policy: StepPolicy,
    pub(crate) scrape_interval: Duration,
    pub(crate) range: Duration,
    pub(crate) end_ts: i64,
    pub(crate) update: VariableUpdate,
    pub(crate) activation: Option<Vec<usize>>,
}

impl RefreshSnapshot {
    /// Runs the captured query work and returns only its results.
    pub(crate) async fn execute(mut self) -> RefreshCompletion {
        let end_ts = self.end_ts;
        let variable_update = if self.variables.is_loaded() {
            self.update
        } else {
            VariableUpdate::Load
        };
        let intervals = QueryIntervals::for_policy(
            self.range,
            self.step_policy,
            self.scrape_interval,
            None,
            None,
        );
        let active_scopes = self.active_variable_scopes();

        let variable_report = self
            .variables
            .refresh(
                &self.prometheus,
                self.layout.variable_declarations(),
                &active_scopes,
                VariableRefreshContext {
                    update: variable_update,
                    range: self.range,
                    intervals,
                    end_ts,
                },
            )
            .await;

        let initial = !self.variables.is_loaded();
        let newly_active = self.reconcile_dynamic();
        let activation = self.activation.take();
        let eligible = self.query_eligible_indices();
        let mut requested = match activation {
            Some(indices) => {
                let mut merged = indices;
                merged.extend(newly_active);
                merged
            }
            None => eligible.clone(),
        };
        requested.retain(|index| eligible.contains(index));
        requested.sort_unstable();
        requested.dedup();
        self.fetch_panels(end_ts, &requested).await;

        if initial {
            self.variables.mark_loaded();
        }
        self.evaluate_dynamic_visibility();

        RefreshCompletion {
            panels: self
                .panels
                .into_iter()
                .map(|panel| RefreshPanelData {
                    id: panel.id,
                    spec: panel.spec,
                    data: panel.data,
                })
                .collect(),
            variables: self.variables,
            variable_report,
            dynamic: self.dynamic,
            layout: self.layout,
            annotation: None,
            view_end_ts: end_ts,
            completed_at: Instant::now(),
            error: None,
        }
    }

    fn active_variable_scopes(&self) -> HashSet<VariableScopeId> {
        active_variable_scopes(self.dynamic.as_ref(), &self.layout)
    }

    fn reconcile_dynamic(&mut self) -> Vec<usize> {
        let Some(dynamic) = self.dynamic.as_mut() else {
            return Vec::new();
        };
        dynamic
            .reconcile(
                &mut self.layout,
                &mut self.panels,
                &self.variables,
                self.range,
                self.end_ts,
            )
            .newly_active_panels
            .into_iter()
            .filter_map(|id| self.panels.iter().position(|panel| panel.id == id))
            .collect()
    }

    fn evaluate_dynamic_visibility(&mut self) -> DynamicDelta {
        let Some(dynamic) = self.dynamic.as_mut() else {
            return DynamicDelta::default();
        };
        dynamic.refresh_visibility(&mut self.layout, &self.panels, &self.variables, self.range)
    }

    fn query_eligible_indices(&self) -> Vec<usize> {
        match &self.dynamic {
            None => self
                .layout
                .visible_panel_ids()
                .iter()
                .filter_map(|id| self.panels.iter().position(|panel| &panel.id == id))
                .collect(),
            Some(dynamic) => dynamic.eligible_indices(&self.panels, &self.variables, self.range),
        }
    }

    async fn fetch_panels(&mut self, end_ts: i64, indices: &[usize]) {
        let context = PanelFetchContext {
            prometheus: &self.prometheus,
            range: self.range,
            step_policy: self.step_policy,
            scrape_interval: self.scrape_interval,
            end_ts,
            variables: &self.variables,
        };
        fetch_panel_data(&context, self.dynamic.as_mut(), &mut self.panels, indices).await;
    }
}

/// One panel's query-owned result, keyed by its stable identity.
pub(crate) struct RefreshPanelData {
    pub(crate) id: PanelId,
    pub(crate) spec: Arc<PanelSpec>,
    pub(crate) data: PanelData,
}

/// Explicit results of one refresh. No interaction state is carried here.
pub(crate) struct RefreshCompletion {
    pub(crate) panels: Vec<RefreshPanelData>,
    pub(crate) variables: VariableRuntime,
    pub(crate) variable_report: VariableReport,
    pub(crate) dynamic: Option<DynamicDashboard>,
    pub(crate) layout: DashboardModel,
    pub(crate) annotation: Option<(Box<dyn AnnotationProvider>, ProviderPoll)>,
    pub(crate) view_end_ts: i64,
    pub(crate) completed_at: Instant,
    pub(crate) error: Option<String>,
}

/// Derived work the composition root performs after a successful merge.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct RefreshDelta {
    /// Annotation targets should be reconciled against the merged panels.
    pub(crate) annotation_targets_changed: bool,
}
