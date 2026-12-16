use super::*;
use crate::{
    app::Theme,
    app::{SeriesView, default_queries},
    dashboard::{
        AutoGridOptions, DashboardAutoGrid, DashboardItemId, DashboardLayout, DashboardLayoutItem,
        DashboardSpec, SavedSelection, VariableDeclaration, VariableDeclarations, VariableOption,
        VariableScope,
        panel::{PanelOptions, PanelType},
        test_items,
    },
};
use std::time::Duration;

/// Installs a root-scoped repeatable "node" variable with the given saved
/// selection and options.
fn node_declarations(
    values: &[&str],
    options: &[(&str, &str)],
    all: bool,
    query: Option<crate::dashboard::QueryVariable>,
) -> VariableDeclarations {
    let node = VariableDeclaration {
        picker: None,
        name: "node".into(),
        all,
        all_value: Some(".*".into()),
        repeatable: true,
        query,
        saved: SavedSelection {
            values: values.iter().map(|v| v.to_string()).collect(),
            texts: values.iter().map(|v| v.to_uppercase()).collect(),
            options: options
                .iter()
                .map(|(value, text)| VariableOption {
                    value: value.to_string(),
                    text: text.to_string(),
                })
                .collect(),
        },
    };
    VariableDeclarations {
        scopes: vec![VariableScope {
            parent: None,
            variables: vec![node],
        }],
        panel_scopes: vec![0, 0],
        classic: vec![],
    }
}

fn repeated_app(values: &[&str]) -> AppState {
    repeated_app_with(node_declarations(
        values,
        &[("a", "A"), ("b", "B")],
        false,
        None,
    ))
}

fn repeated_app_with(declarations: VariableDeclarations) -> AppState {
    let mut panels = default_queries(vec![
        "up{node=\"$node\",region=\"$region\"}[$__interval]".into(),
        "up".into(),
    ]);
    panels[0].spec_mut().title = "Load $node".into();
    panels[0].spec_mut().legends = vec![Some("{{instance}}".into())];
    panels[0].spec_mut().panel_type = PanelType::Table;
    panels[0].spec_mut().options = PanelOptions::None;
    panels[1].spec_mut().title = "Summary".into();
    let mut app = AppState::new_test(
        crate::prom::PromClient::new("http://127.0.0.1:1".into()),
        Duration::from_secs(300),
        Duration::from_secs(15),
        Duration::from_secs(30),
        "Dynamic".into(),
        panels,
        0,
        Theme::from_str("default"),
        "dashed-line".into(),
    );
    app.theme.border_selected = ratatui::style::Color::Cyan;
    let runtime = crate::app::variables::VariableRuntime::from_declarations(
        &declarations,
        HashMap::from([("region".to_string(), "west".to_string())]),
        HashMap::new(),
    );
    app.layout.set_variable_declarations(declarations);
    app.variables = runtime;
    let mut grid = DashboardAutoGrid {
        options: AutoGridOptions {
            fit_content: true,
            min_height: Some(0),
            max_height: Some(10),
            min_column_width: 20,
            ..Default::default()
        },
        items: test_items(vec![0, 1]),
    };
    grid.items[0].behavior = AutoGridBehavior {
        repeat: Some("node".into()),
        ..Default::default()
    };
    app.apply_layout(DashboardLayout::new(vec![DashboardLayoutItem::AutoGrid(
        grid,
    )]));
    app.configure_dynamic();
    app.time.set_view_end_ts(1_783_080_000);
    app
}

#[test]
fn dynamic_returns_delta() {
    // The dynamic feature is self-contained: no input routing, UI, or search
    // update callback may leak into it.
    let source = include_str!("../dynamic.rs");
    for forbidden in ["crate::input", "crate::ui", "update_search_results"] {
        assert!(
            !source.contains(forbidden),
            "dynamic must not depend on {forbidden}"
        );
    }
    let mut app = repeated_app(&["a", "b"]);
    app.variables.select(
        0,
        "node",
        vec!["a".into(), "b".into(), "c".into()],
        vec!["A".into(), "B".into(), "C".into()],
    );
    let delta = {
        let data = app.data_mut();
        let dynamic = data.dynamic.as_mut().expect("dynamic dashboard");
        dynamic.reconcile(
            &mut data.layout,
            &mut data.panels,
            &data.variables,
            data.time.range(),
            data.time.view_end_ts(),
        )
    };
    assert!(
        delta.document_changed,
        "reconciliation reports document impact"
    );
    assert!(
        delta
            .newly_active_panels
            .iter()
            .any(|id| id.source_index() == 0),
        "new repeat instances are reported by stable identity"
    );
    assert!(delta.selection_changed, "visible identity set changed");
}

mod conditions;
mod repeats;
mod variables;
