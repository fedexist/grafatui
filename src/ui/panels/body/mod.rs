//! Panel body measurement and windowing shared by terminal and export renderers.
mod error;
mod scroll;
mod table;

pub(crate) use error::error_body_window;
pub(crate) use scroll::{PanelBodyMetrics, panel_body_offset};
pub(crate) use table::prepare_table_rows;

use crate::app::PanelRuntime;
use crate::dashboard::panel::PanelType;

pub(crate) fn measure_panel_content(panel: &PanelRuntime, outer_width: u16) -> Option<u64> {
    if panel.spec.panel_type != PanelType::Table {
        return None;
    }
    if outer_width.saturating_sub(2) == 0 {
        return Some(2);
    }
    if let Some(error) = &panel.data.last_error
        && panel.data.series.is_empty()
    {
        return Some(
            error::error_body_window(error, outer_width - 2, 0, 0)
                .total_lines
                .saturating_add(2),
        );
    }
    let rows = panel
        .data
        .series
        .iter()
        .filter(|s| panel.series_visible(s))
        .count() as u64;
    Some(if rows == 0 { 3 } else { rows.saturating_add(4) })
}

pub(crate) fn panel_body_metrics(
    panel: &PanelRuntime,
    outer_width: u16,
    outer_height: u16,
    document_offset: u64,
) -> PanelBodyMetrics {
    let inner_width = outer_width.saturating_sub(2);
    let (total, capacity) = if let Some(error) = &panel.data.last_error
        && panel.data.series.is_empty()
    {
        (
            error::error_body_window(error, inner_width, 0, 0).total_lines,
            outer_height.saturating_sub(2),
        )
    } else {
        (
            panel
                .data
                .series
                .iter()
                .filter(|s| panel.series_visible(s))
                .count() as u64,
            outer_height.saturating_sub(4),
        )
    };
    PanelBodyMetrics {
        total,
        capacity: if inner_width == 0 { 0 } else { capacity },
        document_offset,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::SeriesView;

    #[test]
    fn retained_table_data_keeps_row_measurements_when_latest_query_failed() {
        let mut panel = crate::app::default_queries(vec!["up".to_string()]).remove(0);
        panel.spec_mut().panel_type = PanelType::Table;
        panel.data.last_error = Some("query failed".to_string());
        panel.data.notices.stale_queries = 1;
        panel.data.series = (0..3)
            .map(|index| SeriesView {
                query_index: 0,
                name: format!("row{index}"),
                display_name: None,
                value: Some(index as f64),
                points: vec![],
            })
            .collect();

        assert_eq!(measure_panel_content(&panel, 40), Some(7));
        let metrics = panel_body_metrics(&panel, 40, 12, 0);
        assert_eq!(metrics.total, 3);
        assert_eq!(metrics.capacity, 8);
    }
}
