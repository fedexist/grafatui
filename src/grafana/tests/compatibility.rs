//! Compatibility import tests.

use super::*;

#[test]
fn normalized_layout_references_only_imported_panel_indices() {
    let dashboard = model::Dashboard {
        title: "Rows".into(),
        layout: vec![model::LayoutNode::Row(model::Row {
            variables: Vec::new(),
            title: "Group".into(),
            collapsed: false,
            hidden_header: false,
            source_path: "layout.row".into(),
            children: vec![
                test_model_panel("piechart", None),
                test_model_panel("timeseries", Some("up")),
            ],
        })],
        ..model::Dashboard::default()
    };
    let imported = crate::grafana::import::finish(dashboard).unwrap();
    assert_eq!(imported.spec.panels.len(), 1);
    assert_eq!(visible_indices(&imported.spec.layout), vec![0]);
    assert_eq!(imported.spec.skipped_panels, 1);
}
