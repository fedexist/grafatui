//! Persistent panel body state, independent of dashboard scrolling.
//!
//! This module owns scroll offsets keyed by stable panel identity. It consumes
//! geometry supplied by the caller, so it depends on neither `AppState` nor the
//! UI layer.

use crate::dashboard::PanelId;
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PanelBodyIdentity {
    Table,
    Error(String),
}

#[derive(Debug, Clone)]
pub(crate) struct PanelBodyScroll {
    pub(crate) identity: PanelBodyIdentity,
    pub(crate) offset: u64,
}

/// Geometry for one scrollable panel body, supplied by the layout layer.
#[derive(Debug, Clone)]
pub(crate) struct PanelBodyGeometry {
    pub(crate) id: PanelId,
    pub(crate) identity: PanelBodyIdentity,
    pub(crate) capacity: u16,
    pub(crate) max_local_offset: u64,
}

#[derive(Debug, Clone, Copy)]
pub(crate) enum BodyScrollAction {
    Up,
    Down,
    PageUp,
    PageDown,
    Home,
    End,
}

/// Scroll offsets for scrollable panel bodies.
///
/// Document-level scroll is interaction state owned by `AppState`; this type
/// keeps only body offsets keyed by stable panel identity.
#[derive(Debug, Clone, Default)]
pub(crate) struct PanelScrollState {
    bodies: HashMap<PanelId, PanelBodyScroll>,
}

impl PanelScrollState {
    /// Scroll offset of a panel body, defaulting to zero when unknown.
    pub(crate) fn offset(&self, id: &PanelId) -> u64 {
        self.bodies.get(id).map_or(0, |state| state.offset)
    }

    /// Whether a panel body has any stored state.
    #[cfg(test)]
    pub(crate) fn contains(&self, id: &PanelId) -> bool {
        self.bodies.contains_key(id)
    }

    /// Stored panel body state, when present.
    #[cfg(test)]
    pub(crate) fn body(&self, id: &PanelId) -> Option<&PanelBodyScroll> {
        self.bodies.get(id)
    }

    /// Stored identity of a panel body, when present.
    #[cfg(test)]
    pub(crate) fn identity(&self, id: &PanelId) -> Option<&PanelBodyIdentity> {
        self.bodies.get(id).map(|state| &state.identity)
    }

    /// Drops state for panels no longer present and refreshes identity/bounds
    /// for the supplied bodies without changing focus.
    pub(crate) fn reconcile(
        &mut self,
        present: &HashSet<PanelId>,
        geometries: &[PanelBodyGeometry],
    ) {
        self.bodies.retain(|id, _| present.contains(id));
        for geometry in geometries {
            let state = self
                .bodies
                .entry(geometry.id.clone())
                .or_insert_with(|| PanelBodyScroll {
                    identity: geometry.identity.clone(),
                    offset: 0,
                });
            if state.identity != geometry.identity {
                state.identity = geometry.identity.clone();
                state.offset = 0;
            }
            if geometry.capacity > 0 {
                state.offset = state.offset.min(geometry.max_local_offset);
            }
        }
    }

    /// Scrolls one panel body using the supplied geometry. Returns false when
    /// the body is not scrollable.
    pub(crate) fn scroll(
        &mut self,
        geometry: &PanelBodyGeometry,
        action: BodyScrollAction,
    ) -> bool {
        let Some(state) = self.bodies.get_mut(&geometry.id) else {
            return false;
        };
        if geometry.capacity == 0 {
            return false;
        }
        let maximum = geometry.max_local_offset;
        let page = u64::from(geometry.capacity);
        state.offset = match action {
            BodyScrollAction::Up => state.offset.saturating_sub(1),
            BodyScrollAction::Down => state.offset.saturating_add(1).min(maximum),
            BodyScrollAction::PageUp => state.offset.saturating_sub(page),
            BodyScrollAction::PageDown => state.offset.saturating_add(page).min(maximum),
            BodyScrollAction::Home => 0,
            BodyScrollAction::End => maximum,
        };
        true
    }

    /// Installs a body offset directly (used by tests and snapshot restore).
    #[cfg(test)]
    pub(crate) fn insert_body(&mut self, id: PanelId, body: PanelBodyScroll) {
        self.bodies.insert(id, body);
    }

    /// Number of stored panel bodies.
    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.bodies.len()
    }

    /// Whether no panel bodies are stored.
    #[cfg(test)]
    pub(crate) fn is_empty(&self) -> bool {
        self.bodies.is_empty()
    }

    /// Clears all stored panel bodies.
    #[cfg(test)]
    pub(crate) fn clear(&mut self) {
        self.bodies.clear();
    }
}
