//! Scroll offset and capacity policy for panel bodies.
#[derive(Debug, Clone, Copy)]
pub(crate) struct PanelBodyMetrics {
    pub(crate) total: u64,
    pub(crate) capacity: u16,
    pub(crate) document_offset: u64,
}

impl PanelBodyMetrics {
    pub(crate) fn max_local_offset(self) -> u64 {
        self.total
            .saturating_sub(self.document_offset)
            .saturating_sub(u64::from(self.capacity))
    }
}

pub(crate) fn panel_body_offset(
    total: u64,
    document_offset: u64,
    local_offset: u64,
    capacity: u16,
) -> u64 {
    document_offset
        .saturating_add(local_offset)
        .min(total.saturating_sub(u64::from(capacity)))
}
