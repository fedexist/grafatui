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

//! Selection and presentation options that are owned by the interaction layer.
//!
//! Navigation owns the currently selected document item and answers questions
//! about it. It never mutates the document: callers pass the visible document
//! in, and navigation returns the item that should be selected next. Row and
//! tab changes are returned as commands for the document to apply.

use crate::dashboard::{DashboardItemId, DashboardModel, RowId, TabGroupId};

/// Selection state for the visible dashboard document.
#[derive(Debug, Clone, Default)]
pub(crate) struct NavigationState {
    selected_item: Option<DashboardItemId>,
}

/// A document change requested through navigation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NavigationCommand {
    ToggleRow(RowId, bool),
    ActivateTab(TabGroupId, usize),
}

impl NavigationState {
    pub(crate) fn new(selected_item: Option<DashboardItemId>) -> Self {
        Self { selected_item }
    }

    pub(crate) fn selected_item(&self) -> Option<DashboardItemId> {
        self.selected_item.clone()
    }

    pub(crate) fn set_selected_item(&mut self, item: Option<DashboardItemId>) {
        self.selected_item = item;
    }

    pub(crate) fn take_selected_item(&mut self) -> Option<DashboardItemId> {
        self.selected_item.take()
    }

    pub(crate) fn is_selected(&self, id: &DashboardItemId) -> bool {
        self.selected_item.as_ref() == Some(id)
    }

    pub(crate) fn selected_row_id(&self) -> Option<RowId> {
        match &self.selected_item {
            Some(DashboardItemId::Row(id)) => Some(*id),
            Some(DashboardItemId::Panel(_) | DashboardItemId::Tabs(_)) | None => None,
        }
    }

    pub(crate) fn selected_tab_group_id(&self) -> Option<TabGroupId> {
        match &self.selected_item {
            Some(DashboardItemId::Tabs(id)) => Some(*id),
            Some(DashboardItemId::Panel(_) | DashboardItemId::Row(_)) | None => None,
        }
    }

    pub(crate) fn selected_panel_id(&self) -> Option<crate::dashboard::PanelId> {
        match &self.selected_item {
            Some(DashboardItemId::Panel(id)) => Some(id.clone()),
            Some(DashboardItemId::Row(_) | DashboardItemId::Tabs(_)) | None => None,
        }
    }

    /// Selects the previous visible dashboard item.
    pub(crate) fn select_previous(&mut self, document: &DashboardModel) {
        self.move_selection(document, -1);
    }

    /// Selects the next visible dashboard item.
    pub(crate) fn select_next(&mut self, document: &DashboardModel) {
        self.move_selection(document, 1);
    }

    fn move_selection(&mut self, document: &DashboardModel, direction: isize) {
        let visible = document.visible_items();
        let Some(first) = visible.first() else {
            self.selected_item = None;
            return;
        };
        let Some(selected) = self.selected_item.clone() else {
            self.selected_item = Some(first.id.clone());
            return;
        };
        let Some(current) = visible.iter().position(|item| item.id == selected) else {
            self.selected_item = Some(first.id.clone());
            return;
        };
        let next = current
            .saturating_add_signed(direction)
            .min(visible.len() - 1);
        self.selected_item = Some(visible[next].id.clone());
    }

    /// Ensures the selected item is still visible, falling back to its nearest
    /// visible ancestor and then to the first visible item.
    pub(crate) fn ensure_visible(&mut self, document: &DashboardModel) {
        self.selected_item = self
            .selected_item
            .take()
            .and_then(|item| document.nearest_visible_ancestor(item))
            .or_else(|| document.first_visible());
    }

    /// Reconciles selection after a document change.
    pub(crate) fn reconcile(&mut self, document: &DashboardModel) {
        let visible = document.visible_items();
        if !visible
            .iter()
            .any(|item| Some(&item.id) == self.selected_item.as_ref())
        {
            self.selected_item = document.first_visible();
        }
    }

    /// Selects the panel preceding the selected panel among visible panels.
    pub(crate) fn select_previous_panel(&mut self, document: &DashboardModel) {
        self.move_panel_selection(document, -1);
    }

    /// Selects the panel following the selected panel among visible panels.
    pub(crate) fn select_next_panel(&mut self, document: &DashboardModel) {
        self.move_panel_selection(document, 1);
    }

    fn move_panel_selection(&mut self, document: &DashboardModel, direction: isize) {
        let panels = document.visible_panel_ids();
        let Some(first) = panels.first().cloned() else {
            self.selected_item = None;
            return;
        };
        let Some(current) = self.selected_panel_id() else {
            self.selected_item = Some(DashboardItemId::Panel(first));
            return;
        };
        let Some(index) = panels.iter().position(|panel| *panel == current) else {
            self.selected_item = Some(DashboardItemId::Panel(first));
            return;
        };
        let next = index.saturating_add_signed(direction).min(panels.len() - 1);
        self.selected_item = Some(DashboardItemId::Panel(panels[next].clone()));
    }

    /// Computes the row toggle requested for the selected row.
    pub(crate) fn toggle_row(&self, document: &DashboardModel) -> Option<NavigationCommand> {
        let row_id = self.selected_row_id()?;
        let row = document.row(row_id)?;
        Some(NavigationCommand::ToggleRow(row_id, !row.collapsed))
    }

    /// Computes the row collapse command for the selected row.
    pub(crate) fn collapse_row(&self, collapse: bool) -> Option<NavigationCommand> {
        self.selected_row_id()
            .map(|id| NavigationCommand::ToggleRow(id, collapse))
    }

    /// Computes the tab activation command for the given tab group.
    pub(crate) fn activate_tab(
        &mut self,
        document: &DashboardModel,
        id: TabGroupId,
        index: usize,
    ) -> Option<NavigationCommand> {
        let group = document.tabs(id)?;
        if index >= group.tabs.len() {
            return None;
        }
        self.selected_item = Some(DashboardItemId::Tabs(id));
        Some(NavigationCommand::ActivateTab(id, index))
    }

    /// Computes the tab activation command for moving the selected tab group.
    pub(crate) fn move_selected_tab(
        &self,
        document: &DashboardModel,
        direction: isize,
    ) -> Option<NavigationCommand> {
        let id = self.selected_tab_group_id()?;
        let group = document.tabs(id)?;
        let active = group.active?;
        let next = active
            .saturating_add_signed(direction)
            .min(group.tabs.len().saturating_sub(1));
        Some(NavigationCommand::ActivateTab(id, next))
    }

    /// Enters the first descendant of the selected tab group.
    pub(crate) fn enter_tab(&mut self, document: &DashboardModel) {
        let Some(id) = self.selected_tab_group_id() else {
            return;
        };
        if let Some(item) = document.first_tab_descendant(id) {
            self.selected_item = Some(item);
        }
    }
}

/// Presentation toggles that do not belong to the dashboard document.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ViewOptions {
    debug_bar: bool,
    autogrid_enabled: bool,
}

impl Default for ViewOptions {
    fn default() -> Self {
        Self {
            debug_bar: false,
            autogrid_enabled: true,
        }
    }
}

impl ViewOptions {
    pub(crate) fn debug_bar(&self) -> bool {
        self.debug_bar
    }

    pub(crate) fn autogrid_enabled(&self) -> bool {
        self.autogrid_enabled
    }

    #[cfg(test)]
    pub(crate) fn set_debug_bar(&mut self, enabled: bool) {
        self.debug_bar = enabled;
    }

    pub(crate) fn set_autogrid_enabled(&mut self, enabled: bool) {
        self.autogrid_enabled = enabled;
    }

    pub(crate) fn toggle_debug_bar(&mut self) {
        self.debug_bar = !self.debug_bar;
    }

    pub(crate) fn toggle_autogrid(&mut self) {
        self.autogrid_enabled = !self.autogrid_enabled;
    }
}
