//! Table row preparation shared by the terminal and export renderers.
use crate::app::PanelRuntime;
use ratatui::style::Color;

pub(crate) struct TableRowContent<'a> {
    pub(crate) name: &'a str,
    pub(crate) value: String,
    pub(crate) color: Option<Color>,
    /// SVG uses distinct default colors for numeric and missing values.
    pub(crate) has_value: bool,
}

pub(crate) fn prepare_table_rows(panel: &PanelRuntime) -> Vec<TableRowContent<'_>> {
    panel
        .data
        .series
        .iter()
        .filter(|s| panel.series_visible(s))
        .map(|s| TableRowContent {
            name: s.label(),
            value: panel.spec.display.format_value(s.value),
            color: s.value.and_then(|value| panel.get_color_for_value(value)),
            has_value: s.value.is_some(),
        })
        .collect()
}
