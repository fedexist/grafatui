use super::*;

#[test]
fn conditions_repeat_binding_overrides_section_and_dashboard_values() {
    use crate::dashboard::{Condition, Conditions, Operator};
    let mut app = repeated_app(&["a", "b"]);
    let mut declarations = app.layout.variable_declarations().clone();
    let local = VariableDeclaration {
        picker: None,
        name: "node".into(),
        all: false,
        all_value: Some(".*".into()),
        repeatable: true,
        query: None,
        saved: SavedSelection {
            values: vec!["x".into(), "y".into()],
            texts: vec!["X".into(), "Y".into()],
            options: vec![
                VariableOption {
                    value: "a".into(),
                    text: "A".into(),
                },
                VariableOption {
                    value: "b".into(),
                    text: "B".into(),
                },
            ],
        },
    };
    let row_region = VariableDeclaration {
        picker: None,
        name: "region".into(),
        all: false,
        all_value: Some(".*".into()),
        repeatable: false,
        query: None,
        saved: SavedSelection {
            values: vec!["row".into()],
            texts: vec!["Row".into()],
            options: vec![],
        },
    };
    let west_region = VariableDeclaration {
        picker: None,
        name: "region".into(),
        all: false,
        all_value: Some(".*".into()),
        repeatable: false,
        query: None,
        saved: SavedSelection {
            values: vec!["west".into()],
            texts: vec!["West".into()],
            options: vec![],
        },
    };
    declarations.scopes.push(VariableScope {
        parent: Some(0),
        variables: vec![local, row_region],
    });
    declarations.scopes.push(VariableScope {
        parent: Some(1),
        variables: vec![west_region],
    });
    declarations.panel_scopes[0] = 2;
    app.install_variables(
        declarations,
        HashMap::from([("region".to_string(), "west".to_string())]),
        HashMap::new(),
    );
    let dynamic = app.dynamic.as_mut().unwrap();
    dynamic.templates[0].spec_mut().title = "$region $node".into();
    dynamic.behaviors.get_mut(&0).unwrap().conditions = Some(Conditions {
        show: true,
        all: true,
        items: vec![
            Condition::Variable {
                name: "node".into(),
                operator: Operator::Equals,
                value: "x".into(),
            },
            Condition::Variable {
                name: "region".into(),
                operator: Operator::Equals,
                value: "west".into(),
            },
        ],
    });
    app.reconcile_dynamic();
    assert_eq!(app.panels[0].spec.title, "West X");
    assert_eq!(app.panels[1].spec.title, "West Y");
    assert_eq!(app.visible_panel_indices(), vec![0, 2]);
    assert_eq!(app.query_eligible_indices(), vec![0, 2]);
    let dynamic = app.dynamic.as_ref().unwrap();
    assert_eq!(dynamic.values_for(0, &app.variables)["node"], "x");
    assert_eq!(dynamic.values_for(0, &app.variables)["region"], "west");
    assert_eq!(dynamic.values_for(2, &app.variables)["region"], "west"); // global fallback remains untouched
    assert_eq!(app.variables.lookup(0, "node").unwrap().values, ["a", "b"]);
}
