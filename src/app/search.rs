//! Search state and pure projection over the visible dashboard document.
//!
//! Search results are derived from a [`SearchDocument`] composed by the app:
//! the document carries visible item identities and already-resolved
//! presentation labels, so matching stays here and never imports the dashboard
//! model, the variable runtime, or the UI.

use crate::dashboard::DashboardItemId;

/// How accepting a search item changes the application mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SearchAcceptance {
    /// Rows and tab groups focus an item in the normal dashboard mode.
    Normal,
    /// Panels open their fullscreen presentation.
    Fullscreen,
}

impl SearchAcceptance {
    fn for_item(item: &DashboardItemId) -> Self {
        match item {
            DashboardItemId::Row(_) | DashboardItemId::Tabs(_) => Self::Normal,
            DashboardItemId::Panel(_) => Self::Fullscreen,
        }
    }
}

/// One searchable dashboard item with its resolved presentation label.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SearchItem {
    pub(crate) id: DashboardItemId,
    pub(crate) label: String,
    pub(crate) acceptance: SearchAcceptance,
}

impl SearchItem {
    pub(crate) fn new(id: DashboardItemId, label: impl Into<String>) -> Self {
        let acceptance = SearchAcceptance::for_item(&id);
        Self {
            id,
            label: label.into(),
            acceptance,
        }
    }
}

/// Visible dashboard items and the labels used to match them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct SearchDocument {
    items: Vec<SearchItem>,
}

impl SearchDocument {
    pub(crate) fn new(items: Vec<SearchItem>) -> Self {
        Self { items }
    }

    pub(crate) fn items(&self) -> &[SearchItem] {
        &self.items
    }

    pub(crate) fn item(&self, id: &DashboardItemId) -> Option<&SearchItem> {
        self.items.iter().find(|item| item.id == *id)
    }
}

/// Reports that the visible dashboard document changed, so derived projections
/// such as search must be reconciled by their owner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct DocumentChanged;

/// Filters the document for a non-empty case-insensitive query.
pub(crate) fn project(document: &SearchDocument, query: &str) -> Vec<DashboardItemId> {
    if query.is_empty() {
        return Vec::new();
    }
    let query = query.to_lowercase();
    document
        .items()
        .iter()
        .filter(|item| item.label.to_lowercase().contains(&query))
        .map(|item| item.id.clone())
        .collect()
}

/// Search query and selected result position.
///
/// Results are deliberately not stored: they are projected from the current
/// [`SearchDocument`] every time they are read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct SearchState {
    query: String,
    selected: usize,
}

impl SearchState {
    /// Opens a fresh search.
    pub(crate) fn open(&mut self) {
        self.cancel();
    }

    /// Appends one typed character.
    pub(crate) fn edit(&mut self, character: char) {
        self.query.push(character);
        self.selected = 0;
    }

    /// Removes the last typed character.
    pub(crate) fn backspace(&mut self) {
        self.query.pop();
        self.selected = 0;
    }

    /// Closes the search and discards the query and selection.
    pub(crate) fn cancel(&mut self) {
        self.query.clear();
        self.selected = 0;
    }

    /// Accepts the selected result, clears the search, and returns that item.
    pub(crate) fn accept(&mut self, document: &SearchDocument) -> Option<SearchItem> {
        let results = self.results(document);
        let id = results
            .get(clamped_position(self.selected, results.len()))?
            .clone();
        let item = document.item(&id)?.clone();
        self.cancel();
        Some(item)
    }

    pub(crate) fn query(&self) -> &str {
        &self.query
    }

    /// Clamps the selected position after the document changed.
    pub(crate) fn reconcile(&mut self, document: &SearchDocument) {
        self.selected = clamped_position(self.selected, self.results(document).len());
    }

    pub(crate) fn results(&self, document: &SearchDocument) -> Vec<DashboardItemId> {
        project(document, &self.query)
    }

    /// Selected result position clamped to the current projection.
    pub(crate) fn selected_position(&self, document: &SearchDocument) -> Option<usize> {
        let length = self.results(document).len();
        (length > 0).then(|| clamped_position(self.selected, length))
    }
}

fn clamped_position(selected: usize, length: usize) -> usize {
    selected.min(length.saturating_sub(1))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dashboard::{DashboardItemId, RowId, TabGroupId};

    fn document() -> SearchDocument {
        SearchDocument::new(vec![
            SearchItem::new(DashboardItemId::Row(RowId(0)), "Load overview"),
            SearchItem::new(DashboardItemId::Tabs(TabGroupId(0)), "CPU detail"),
            SearchItem::new(DashboardItemId::panel(0), "CPU usage"),
            SearchItem::new(DashboardItemId::panel(1), "Memory usage"),
        ])
    }

    #[test]
    fn search_projection_matches_resolved_labels_case_insensitively() {
        let document = document();

        assert_eq!(
            project(&document, "CPU"),
            vec![
                DashboardItemId::Tabs(TabGroupId(0)),
                DashboardItemId::panel(0)
            ]
        );
        assert_eq!(
            project(&document, "overview"),
            vec![DashboardItemId::Row(RowId(0))]
        );
        assert_eq!(
            project(&document, "USAGE"),
            vec![DashboardItemId::panel(0), DashboardItemId::panel(1)]
        );
    }

    #[test]
    fn search_projection_ignores_empty_queries_and_unknown_text() {
        let document = document();

        assert!(project(&document, "").is_empty());
        assert!(project(&document, "missing").is_empty());
    }

    #[test]
    fn search_projection_rebuilds_after_query_edits() {
        let document = document();
        let mut search = SearchState::default();

        search.open();
        for character in "mem".chars() {
            search.edit(character);
        }
        assert_eq!(search.results(&document), vec![DashboardItemId::panel(1)]);

        search.cancel();
        for character in "cpu u".chars() {
            search.edit(character);
        }
        assert_eq!(search.results(&document), vec![DashboardItemId::panel(0)]);

        search.cancel();
        assert_eq!(search.query(), "");
        assert!(search.results(&document).is_empty());
    }

    #[test]
    fn search_projection_clamps_a_selection_removed_by_document_changes() {
        let mut document = document();
        let mut search = SearchState::default();
        for character in "usage".chars() {
            search.edit(character);
        }
        search.selected = 1;
        assert_eq!(search.selected_position(&document), Some(1));

        document = SearchDocument::new(vec![SearchItem::new(
            DashboardItemId::panel(0),
            "CPU usage",
        )]);
        search.reconcile(&document);

        assert_eq!(search.selected_position(&document), Some(0));
        assert_eq!(
            search.accept(&document).map(|item| item.id),
            Some(DashboardItemId::panel(0))
        );
    }

    #[test]
    fn search_acceptance_preserves_row_tab_and_panel_modes() {
        let document = document();
        let mut search = SearchState::default();

        search.edit('o');
        let row = search.accept(&document).expect("row result");
        assert_eq!(row.id, DashboardItemId::Row(RowId(0)));
        assert_eq!(row.acceptance, SearchAcceptance::Normal);

        for character in "cpu d".chars() {
            search.edit(character);
        }
        let tabs = search.accept(&document).expect("tabs result");
        assert_eq!(tabs.id, DashboardItemId::Tabs(TabGroupId(0)));
        assert_eq!(tabs.acceptance, SearchAcceptance::Normal);

        for character in "usage".chars() {
            search.edit(character);
        }
        let panel = search.accept(&document).expect("panel result");
        assert_eq!(panel.id, DashboardItemId::panel(0));
        assert_eq!(panel.acceptance, SearchAcceptance::Fullscreen);

        assert_eq!(search.query(), "");
        assert!(search.results(&document).is_empty());
    }
}
