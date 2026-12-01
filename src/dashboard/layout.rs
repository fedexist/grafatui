//! Source layout topology and visibility traversal.
//!
//! Panels keep their source indices; rows, tab groups, and AutoGrid groups add
//! the structure that decides which panel indices are currently visible.

use super::{PanelId, autogrid};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct RowId(pub(crate) usize);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct TabGroupId(pub(crate) usize);

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum DashboardItemId {
    Row(RowId),
    Tabs(TabGroupId),
    Panel(PanelId),
}

impl DashboardItemId {
    #[cfg(test)]
    pub(crate) const fn panel(index: usize) -> Self {
        Self::Panel(PanelId::Source(index))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum DashboardLayoutItem {
    Row(DashboardRow),
    Tabs(DashboardTabs),
    AutoGrid(autogrid::DashboardAutoGrid),
    Panel(PanelId),
}

impl DashboardLayoutItem {
    pub(crate) const fn panel(index: usize) -> Self {
        Self::Panel(PanelId::Source(index))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DashboardTab {
    pub(crate) title: String,
    pub(crate) children: Vec<DashboardLayoutItem>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DashboardTabs {
    pub(crate) id: TabGroupId,
    pub(crate) tabs: Vec<DashboardTab>,
    pub(crate) active: Option<usize>,
}

impl DashboardTabs {
    pub(crate) fn new(id: TabGroupId, tabs: Vec<DashboardTab>) -> Self {
        let active = (!tabs.is_empty()).then_some(0);
        Self { id, tabs, active }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DashboardRow {
    pub(crate) id: RowId,
    pub(crate) title: String,
    pub(crate) collapsed: bool,
    pub(crate) hidden_header: bool,
    pub(crate) children: Vec<DashboardLayoutItem>,
}

impl DashboardRow {
    pub(crate) fn new(
        id: RowId,
        title: impl Into<String>,
        collapsed: bool,
        hidden_header: bool,
        children: Vec<DashboardLayoutItem>,
    ) -> Self {
        Self {
            id,
            title: title.into(),
            collapsed,
            hidden_header,
            children,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct VisibleDashboardItem {
    pub(crate) id: DashboardItemId,
    pub(crate) depth: usize,
}

impl VisibleDashboardItem {
    #[cfg(test)]
    pub(super) const fn panel(index: usize, depth: usize) -> Self {
        Self {
            id: DashboardItemId::panel(index),
            depth,
        }
    }

    pub(super) const fn with_id(id: PanelId, depth: usize) -> Self {
        Self {
            id: DashboardItemId::Panel(id),
            depth,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct DashboardLayout {
    pub(crate) items: Vec<DashboardLayoutItem>,
}

impl DashboardLayout {
    pub(crate) fn new(items: Vec<DashboardLayoutItem>) -> Self {
        Self { items }
    }

    pub(crate) fn flat(panel_count: usize) -> Self {
        Self::new((0..panel_count).map(DashboardLayoutItem::panel).collect())
    }
}

pub(super) fn auto_grid_settings_for_panel(
    layout: &DashboardLayout,
    id: &PanelId,
) -> Option<(autogrid::AutoGridOptions, Option<bool>)> {
    fn find(
        items: &[DashboardLayoutItem],
        id: &PanelId,
    ) -> Option<(autogrid::AutoGridOptions, Option<bool>)> {
        for item in items {
            let found = match item {
                DashboardLayoutItem::AutoGrid(group) => group
                    .items
                    .iter()
                    .find(|p| &p.id == id)
                    .map(|p| (group.options, p.fit_content)),
                DashboardLayoutItem::Row(row) => find(&row.children, id),
                DashboardLayoutItem::Tabs(group) => {
                    group.tabs.iter().find_map(|tab| find(&tab.children, id))
                }
                DashboardLayoutItem::Panel(_) => None,
            };
            if found.is_some() {
                return found;
            }
        }
        None
    }
    find(&layout.items, id)
}

pub(super) fn row(layout: &DashboardLayout, id: RowId) -> Option<&DashboardRow> {
    find_row(&layout.items, id)
}

pub(super) fn tabs(layout: &DashboardLayout, id: TabGroupId) -> Option<&DashboardTabs> {
    find_tabs(&layout.items, id)
}

pub(super) fn visible_items(layout: &DashboardLayout) -> Vec<VisibleDashboardItem> {
    let mut visible = Vec::new();
    collect_visible_items(&layout.items, 0, &mut visible);
    visible
}

pub(super) fn visible_panel_ids(layout: &DashboardLayout) -> Vec<PanelId> {
    panel_ids_of(visible_items(layout))
}

fn panel_ids_of(items: Vec<VisibleDashboardItem>) -> Vec<PanelId> {
    items
        .into_iter()
        .filter_map(|item| match item.id {
            DashboardItemId::Panel(id) => Some(id),
            DashboardItemId::Row(_) | DashboardItemId::Tabs(_) => None,
        })
        .collect()
}

fn newly_visible(before: &[PanelId], after: &[PanelId]) -> Vec<PanelId> {
    after
        .iter()
        .filter(|panel| !before.contains(panel))
        .cloned()
        .collect()
}

pub(super) fn set_row_collapsed(
    layout: &mut DashboardLayout,
    id: RowId,
    collapsed: bool,
) -> Vec<PanelId> {
    let before = visible_panel_ids(layout);
    let Some(row) = find_row_mut(&mut layout.items, id) else {
        return Vec::new();
    };
    row.collapsed = collapsed;
    let after = visible_panel_ids(layout);
    newly_visible(&before, &after)
}

pub(super) fn set_active_tab(
    layout: &mut DashboardLayout,
    id: TabGroupId,
    index: usize,
) -> Vec<PanelId> {
    let Some(group) = tabs(layout, id) else {
        return Vec::new();
    };
    if index >= group.tabs.len() {
        return Vec::new();
    }
    if group.active == Some(index) {
        return Vec::new();
    }
    let before = visible_panel_ids(layout);
    find_tabs_mut(&mut layout.items, id)
        .expect("known tab group")
        .active = Some(index);
    let after = visible_panel_ids(layout);
    newly_visible(&before, &after)
}

pub(super) fn first_tab_descendant(
    layout: &DashboardLayout,
    id: TabGroupId,
) -> Option<DashboardItemId> {
    let group = tabs(layout, id)?;
    let tab = group.active.and_then(|index| group.tabs.get(index))?;
    let mut visible = Vec::new();
    collect_visible_items(&tab.children, 0, &mut visible);
    visible.first().map(|item| item.id.clone())
}

pub(super) fn first_visible(layout: &DashboardLayout) -> Option<DashboardItemId> {
    visible_items(layout).first().map(|item| item.id.clone())
}

pub(super) fn nearest_visible_ancestor(
    layout: &DashboardLayout,
    id: DashboardItemId,
) -> Option<DashboardItemId> {
    let visible = visible_items(layout);
    if visible.iter().any(|item| item.id == id) {
        return Some(id);
    }

    let mut ancestors = Vec::new();
    if find_ancestors(&layout.items, &id, &mut ancestors) {
        for ancestor in ancestors.into_iter().rev() {
            if visible.iter().any(|item| item.id == ancestor) {
                return Some(ancestor);
            }
        }
    }

    first_visible(layout)
}

fn find_row(items: &[DashboardLayoutItem], id: RowId) -> Option<&DashboardRow> {
    for item in items {
        if let DashboardLayoutItem::Row(row) = item {
            if row.id == id {
                return Some(row);
            }
            if let Some(found) = find_row(&row.children, id) {
                return Some(found);
            }
        } else if let DashboardLayoutItem::Tabs(group) = item {
            for tab in &group.tabs {
                if let Some(found) = find_row(&tab.children, id) {
                    return Some(found);
                }
            }
        }
    }
    None
}

fn find_row_mut(items: &mut [DashboardLayoutItem], id: RowId) -> Option<&mut DashboardRow> {
    for item in items {
        if let DashboardLayoutItem::Row(row) = item {
            if row.id == id {
                return Some(row);
            }
            if let Some(found) = find_row_mut(&mut row.children, id) {
                return Some(found);
            }
        } else if let DashboardLayoutItem::Tabs(group) = item {
            for tab in &mut group.tabs {
                if let Some(found) = find_row_mut(&mut tab.children, id) {
                    return Some(found);
                }
            }
        }
    }
    None
}

fn find_tabs(items: &[DashboardLayoutItem], id: TabGroupId) -> Option<&DashboardTabs> {
    for item in items {
        match item {
            DashboardLayoutItem::Tabs(group) => {
                if group.id == id {
                    return Some(group);
                }
                for tab in &group.tabs {
                    if let Some(found) = find_tabs(&tab.children, id) {
                        return Some(found);
                    }
                }
            }
            DashboardLayoutItem::Row(row) => {
                if let Some(found) = find_tabs(&row.children, id) {
                    return Some(found);
                }
            }
            DashboardLayoutItem::Panel(_) | DashboardLayoutItem::AutoGrid(_) => {}
        }
    }
    None
}

fn find_tabs_mut(items: &mut [DashboardLayoutItem], id: TabGroupId) -> Option<&mut DashboardTabs> {
    for item in items {
        match item {
            DashboardLayoutItem::Tabs(group) => {
                if group.id == id {
                    return Some(group);
                }
                for tab in &mut group.tabs {
                    if let Some(found) = find_tabs_mut(&mut tab.children, id) {
                        return Some(found);
                    }
                }
            }
            DashboardLayoutItem::Row(row) => {
                if let Some(found) = find_tabs_mut(&mut row.children, id) {
                    return Some(found);
                }
            }
            DashboardLayoutItem::Panel(_) | DashboardLayoutItem::AutoGrid(_) => {}
        }
    }
    None
}

fn collect_visible_items(
    items: &[DashboardLayoutItem],
    depth: usize,
    visible: &mut Vec<VisibleDashboardItem>,
) {
    for item in items {
        match item {
            DashboardLayoutItem::AutoGrid(group) => {
                visible.extend(
                    group
                        .items
                        .iter()
                        .map(|item| VisibleDashboardItem::with_id(item.id.clone(), depth)),
                );
            }
            DashboardLayoutItem::Panel(id) => {
                visible.push(VisibleDashboardItem::with_id(id.clone(), depth))
            }
            DashboardLayoutItem::Row(row) if row.hidden_header => {
                collect_visible_items(&row.children, depth, visible);
            }
            DashboardLayoutItem::Row(row) => {
                visible.push(VisibleDashboardItem {
                    id: DashboardItemId::Row(row.id),
                    depth,
                });
                if !row.collapsed {
                    collect_visible_items(&row.children, depth + 1, visible);
                }
            }
            DashboardLayoutItem::Tabs(group) => {
                visible.push(VisibleDashboardItem {
                    id: DashboardItemId::Tabs(group.id),
                    depth,
                });
                if let Some(tab) = group.active.and_then(|index| group.tabs.get(index)) {
                    collect_visible_items(&tab.children, depth + 1, visible);
                }
            }
        }
    }
}

fn find_ancestors(
    items: &[DashboardLayoutItem],
    target: &DashboardItemId,
    ancestors: &mut Vec<DashboardItemId>,
) -> bool {
    for item in items {
        match item {
            DashboardLayoutItem::AutoGrid(group) => {
                if group
                    .items
                    .iter()
                    .any(|item| target == &DashboardItemId::Panel(item.id.clone()))
                {
                    return true;
                }
            }
            DashboardLayoutItem::Panel(id) if target == &DashboardItemId::Panel(id.clone()) => {
                return true;
            }
            DashboardLayoutItem::Row(row) => {
                if target == &DashboardItemId::Row(row.id) {
                    return true;
                }
                ancestors.push(DashboardItemId::Row(row.id));
                if find_ancestors(&row.children, target, ancestors) {
                    return true;
                }
                ancestors.pop();
            }
            DashboardLayoutItem::Tabs(group) => {
                if target == &DashboardItemId::Tabs(group.id) {
                    return true;
                }
                ancestors.push(DashboardItemId::Tabs(group.id));
                for tab in &group.tabs {
                    if find_ancestors(&tab.children, target, ancestors) {
                        return true;
                    }
                }
                ancestors.pop();
            }
            DashboardLayoutItem::Panel(_) => {}
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(values: Vec<PanelId>) -> Vec<usize> {
        values.into_iter().map(|id| id.source_index()).collect()
    }

    fn visible_panel_indices(layout: &DashboardLayout) -> Vec<usize> {
        ids(visible_panel_ids(layout))
    }

    #[test]
    fn auto_grid_is_transparent_to_visibility_and_ancestors() {
        use super::super::autogrid::{AutoGridOptions, DashboardAutoGrid};
        let row = RowId(0);
        let mut layout = DashboardLayout::new(vec![DashboardLayoutItem::Row(DashboardRow::new(
            row,
            "Section",
            false,
            false,
            vec![DashboardLayoutItem::AutoGrid(DashboardAutoGrid {
                options: AutoGridOptions::default(),
                items: autogrid::test_items(vec![2, 0]),
            })],
        ))]);
        assert_eq!(visible_panel_indices(&layout), vec![2, 0]);
        assert_eq!(visible_items(&layout)[1], VisibleDashboardItem::panel(2, 1));
        assert_eq!(first_visible(&layout), Some(DashboardItemId::Row(row)));
        set_row_collapsed(&mut layout, row, true);
        assert!(visible_panel_indices(&layout).is_empty());
        assert_eq!(
            nearest_visible_ancestor(&layout, DashboardItemId::panel(2)),
            Some(DashboardItemId::Row(row))
        );
        assert_eq!(ids(set_row_collapsed(&mut layout, row, false)), vec![2, 0]);
    }

    #[test]
    fn tabs_switch_returns_only_revealed_panels() {
        let id = TabGroupId(0);
        let mut layout = DashboardLayout::new(vec![DashboardLayoutItem::Tabs(DashboardTabs::new(
            id,
            vec![
                DashboardTab {
                    title: "A".into(),
                    children: vec![DashboardLayoutItem::panel(0)],
                },
                DashboardTab {
                    title: "B".into(),
                    children: vec![DashboardLayoutItem::panel(1)],
                },
            ],
        ))]);
        assert_eq!(visible_panel_indices(&layout), vec![0]);
        assert_eq!(ids(set_active_tab(&mut layout, id, 1)), vec![1]);
        assert_eq!(visible_panel_indices(&layout), vec![1]);
        assert!(set_active_tab(&mut layout, id, 1).is_empty());
        assert_eq!(
            nearest_visible_ancestor(&layout, DashboardItemId::panel(0)),
            Some(DashboardItemId::Tabs(id))
        );
    }

    #[test]
    fn nested_tab_and_row_state_survive_outer_switches() {
        let outer_id = TabGroupId(0);
        let inner_id = TabGroupId(1);
        let mut layout = DashboardLayout::new(vec![DashboardLayoutItem::Tabs(DashboardTabs::new(
            outer_id,
            vec![
                DashboardTab {
                    title: "Nested".into(),
                    children: vec![DashboardLayoutItem::Tabs(DashboardTabs::new(
                        inner_id,
                        vec![
                            DashboardTab {
                                title: "First".into(),
                                children: vec![DashboardLayoutItem::Row(DashboardRow::new(
                                    RowId(0),
                                    "Collapsed",
                                    true,
                                    false,
                                    vec![DashboardLayoutItem::panel(0)],
                                ))],
                            },
                            DashboardTab {
                                title: "Second".into(),
                                children: vec![DashboardLayoutItem::panel(1)],
                            },
                        ],
                    ))],
                },
                DashboardTab {
                    title: "Other".into(),
                    children: vec![DashboardLayoutItem::panel(2)],
                },
            ],
        ))]);
        set_active_tab(&mut layout, inner_id, 1);
        set_active_tab(&mut layout, outer_id, 1);
        set_active_tab(&mut layout, outer_id, 0);

        assert_eq!(tabs(&layout, inner_id).unwrap().active, Some(1));
        assert!(row(&layout, RowId(0)).unwrap().collapsed);
        assert_eq!(visible_panel_indices(&layout), vec![1]);
    }

    #[test]
    fn empty_tab_groups_remain_visible_and_safe_to_enter() {
        let id = TabGroupId(0);
        let layout = DashboardLayout::new(vec![DashboardLayoutItem::Tabs(DashboardTabs::new(
            id,
            vec![],
        ))]);

        assert_eq!(first_visible(&layout), Some(DashboardItemId::Tabs(id)));
        assert_eq!(tabs(&layout, id).unwrap().active, None);
        assert_eq!(first_tab_descendant(&layout, id), None);
        assert!(visible_panel_indices(&layout).is_empty());
    }

    #[test]
    fn collapsed_parent_hides_descendants_and_preserves_nested_state() {
        let nested = DashboardRow::new(
            RowId(2),
            "Nested",
            true,
            false,
            vec![DashboardLayoutItem::panel(2)],
        );
        let parent = DashboardRow::new(
            RowId(1),
            "Parent",
            false,
            false,
            vec![
                DashboardLayoutItem::panel(0),
                DashboardLayoutItem::Row(nested),
                DashboardLayoutItem::panel(1),
            ],
        );
        let mut layout = DashboardLayout::new(vec![DashboardLayoutItem::Row(parent)]);

        assert_eq!(visible_panel_indices(&layout), vec![0, 1]);
        set_row_collapsed(&mut layout, RowId(1), true);
        assert_eq!(visible_panel_indices(&layout), Vec::<usize>::new());
        assert_eq!(
            ids(set_row_collapsed(&mut layout, RowId(1), false)),
            vec![0, 1]
        );
        assert!(row(&layout, RowId(2)).unwrap().collapsed);
    }

    #[test]
    fn hidden_header_is_transparent_even_when_marked_collapsed() {
        let hidden = DashboardRow::new(
            RowId(1),
            "Hidden",
            true,
            true,
            vec![DashboardLayoutItem::panel(0)],
        );
        let layout = DashboardLayout::new(vec![DashboardLayoutItem::Row(hidden)]);
        assert_eq!(visible_panel_indices(&layout), vec![0]);
        assert_eq!(
            visible_items(&layout),
            vec![VisibleDashboardItem::panel(0, 0)]
        );
    }

    #[test]
    fn flat_layout_lists_each_panel_at_root_depth() {
        let layout = DashboardLayout::flat(3);

        assert_eq!(visible_panel_indices(&layout).len(), 3);
        assert_eq!(
            visible_items(&layout),
            vec![
                VisibleDashboardItem::panel(0, 0),
                VisibleDashboardItem::panel(1, 0),
                VisibleDashboardItem::panel(2, 0),
            ]
        );
        assert_eq!(first_visible(&layout), Some(DashboardItemId::panel(0)));
    }

    #[test]
    fn expanding_a_collapsed_row_reveals_panels_in_source_order() {
        let row = DashboardRow::new(
            RowId(1),
            "Collapsed",
            true,
            false,
            vec![DashboardLayoutItem::panel(3), DashboardLayoutItem::panel(1)],
        );
        let mut layout = DashboardLayout::new(vec![DashboardLayoutItem::Row(row)]);

        assert_eq!(
            ids(set_row_collapsed(&mut layout, RowId(1), false)),
            vec![3, 1]
        );
        assert_eq!(visible_panel_indices(&layout), vec![3, 1]);
    }

    #[test]
    fn unknown_rows_do_not_change_the_layout() {
        let mut layout = DashboardLayout::flat(1);

        assert!(set_row_collapsed(&mut layout, RowId(99), true).is_empty());
        assert_eq!(visible_panel_indices(&layout), vec![0]);
    }

    #[test]
    fn nearest_visible_ancestor_prefers_the_target_then_visible_rows_then_first_item() {
        let collapsed_child = DashboardRow::new(
            RowId(2),
            "Child",
            true,
            false,
            vec![DashboardLayoutItem::panel(2)],
        );
        let parent = DashboardRow::new(
            RowId(1),
            "Parent",
            false,
            false,
            vec![DashboardLayoutItem::Row(collapsed_child)],
        );
        let layout = DashboardLayout::new(vec![
            DashboardLayoutItem::panel(0),
            DashboardLayoutItem::Row(parent),
        ]);

        assert_eq!(
            nearest_visible_ancestor(&layout, DashboardItemId::panel(0)),
            Some(DashboardItemId::panel(0))
        );
        assert_eq!(
            nearest_visible_ancestor(&layout, DashboardItemId::panel(2)),
            Some(DashboardItemId::Row(RowId(2)))
        );
        assert_eq!(
            nearest_visible_ancestor(&layout, DashboardItemId::panel(99)),
            Some(DashboardItemId::panel(0))
        );
    }
}
