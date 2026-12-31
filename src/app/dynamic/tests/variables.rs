use super::*;

/// A saved selection copied from the "node" variable, with a new name/query.
fn local_declaration(
    name: &str,
    query: Option<crate::dashboard::QueryVariable>,
) -> VariableDeclaration {
    VariableDeclaration {
        picker: None,
        name: name.into(),
        all: false,
        all_value: Some(".*".into()),
        repeatable: true,
        query,
        saved: SavedSelection {
            values: vec!["a".into()],
            texts: vec!["A".into()],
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
    }
}

fn install_variables(
    app: &mut AppState,
    declarations: &VariableDeclarations,
    overrides: HashMap<String, String>,
) {
    app.install_variables(
        declarations.clone(),
        HashMap::from([("region".to_string(), "west".to_string())]),
        overrides,
    );
}

#[tokio::test]
async fn initial_dynamic_refresh_selects_first_resolved_instance() {
    use crate::dashboard::{Condition, Conditions, Operator};
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpListener,
    };
    let query = crate::dashboard::QueryVariable {
        name: "node".into(),
        query: "label_values(instance)".into(),
        regex: None,
        sort: Default::default(),
        query_path: "spec.variables".into(),
        refresh: Default::default(),
    };
    let mut app = repeated_app_with(node_declarations(&["$__all"], &[], true, Some(query)));
    app.dynamic
        .as_mut()
        .unwrap()
        .behaviors
        .get_mut(&0)
        .unwrap()
        .conditions = Some(Conditions {
        show: true,
        all: true,
        items: vec![Condition::Variable {
            name: "node".into(),
            operator: Operator::Matches,
            value: ".+".into(),
        }],
    });
    app.reconcile_dynamic();
    assert_eq!(app.selected_panel_index(), Some(1));
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    app.prometheus =
        crate::prom::PromClient::new(format!("http://{}", listener.local_addr().unwrap()));
    let server = tokio::spawn(async move {
        for n in 0..4 {
            let (mut s, _) = listener.accept().await.unwrap();
            let mut b = [0; 4096];
            let _ = s.read(&mut b).await.unwrap();
            let body = if n == 0 {
                r#"{"status":"success","data":["a","b"]}"#
            } else {
                r#"{"status":"success","data":{"resultType":"matrix","result":[]}}"#
            };
            s.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",body.len(),body).as_bytes()).await.unwrap();
        }
    });
    tokio::time::timeout(Duration::from_secs(3), app.refresh_initial())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(app.selected_panel_index(), Some(0));
    assert_eq!(app.panels[0].spec.title, "Load a");
    tokio::time::timeout(Duration::from_secs(3), server)
        .await
        .unwrap()
        .unwrap();
}

#[test]
fn titles_use_root_overrides_without_overriding_local_labels() {
    let node = VariableDeclaration {
        picker: None,
        name: "node".into(),
        all: false,
        all_value: Some(".*".into()),
        repeatable: true,
        query: None,
        saved: SavedSelection {
            values: vec!["a".into()],
            texts: vec!["A".into()],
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
    let root_env = VariableDeclaration {
        picker: None,
        name: "env".into(),
        all: false,
        all_value: Some(".*".into()),
        repeatable: false,
        query: None,
        saved: SavedSelection {
            values: vec!["staging".into()],
            texts: vec!["Staging".into()],
            options: vec![],
        },
    };
    let root = VariableDeclarations {
        scopes: vec![VariableScope {
            parent: None,
            variables: vec![node, root_env],
        }],
        panel_scopes: vec![0, 0],
        classic: vec![],
    };
    let overrides = HashMap::from([("env".to_string(), "prod".to_string())]);
    let mut app = repeated_app_with(root.clone());
    install_variables(&mut app, &root, overrides.clone());
    app.dynamic.as_mut().unwrap().templates[0].spec_mut().title = "Load $node $env".into();
    app.dynamic.as_mut().unwrap().templates[1].spec_mut().title = "Summary $env".into();
    app.reconcile_dynamic();
    assert_eq!(app.panels[0].spec.title, "Load A prod");
    assert_eq!(app.panels[1].spec.title, "Summary prod");
    assert_eq!(
        app.dynamic.as_ref().unwrap().values_for(0, &app.variables)["env"],
        "prod"
    );

    // A section-local variable with the same name wins for its panels; the
    // root pin never rewrites it.
    let mut scoped = root.clone();
    let local_env = VariableDeclaration {
        picker: None,
        name: "env".into(),
        all: false,
        all_value: Some(".*".into()),
        repeatable: false,
        query: None,
        saved: SavedSelection {
            values: vec!["local".into()],
            texts: vec!["Local label".into()],
            options: vec![],
        },
    };
    scoped.scopes.push(VariableScope {
        parent: Some(0),
        variables: vec![local_env],
    });
    scoped.panel_scopes[0] = 1;
    install_variables(&mut app, &scoped, overrides);
    app.reconcile_dynamic();
    assert_eq!(app.panels[0].spec.title, "Load A Local label");
    assert_eq!(
        app.dynamic.as_ref().unwrap().values_for(0, &app.variables)["env"],
        "local"
    );
}

#[tokio::test]
async fn local_variable_refresh_obeys_parent_activation_even_when_items_are_hidden() {
    use crate::dashboard::{Condition, Conditions, Operator};
    use crate::dashboard::{DashboardRow, DashboardTab, DashboardTabs, RowId, TabGroupId};
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpListener,
    };
    fn section_query(section: &str) -> crate::dashboard::QueryVariable {
        crate::dashboard::QueryVariable {
            name: if section == "parent" {
                "parent"
            } else {
                "scope"
            }
            .into(),
            query: if section == "parent" {
                "label_values(up{section=\"parent\"}, instance)".into()
            } else {
                format!("label_values(up{{section=\"{section}\",parent=\"$parent\"}}, instance)")
            },
            regex: None,
            sort: Default::default(),
            query_path: "fixture".into(),
            refresh: Default::default(),
        }
    }
    let mut app = repeated_app_with(node_declarations(
        &["a"],
        &[("a", "A"), ("b", "B")],
        false,
        None,
    ));
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    app.prometheus =
        crate::prom::PromClient::new(format!("http://{}", listener.local_addr().unwrap()));
    let (tx, mut requests) = tokio::sync::mpsc::unbounded_channel();
    let server = tokio::spawn(async move {
        loop {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut buf = [0; 4096];
            let n = socket.read(&mut buf).await.unwrap();
            let request = String::from_utf8_lossy(&buf[..n]);
            let url = reqwest::Url::parse(&format!(
                "http://localhost{}",
                request.split_whitespace().nth(1).unwrap()
            ))
            .unwrap();
            let query = url
                .query_pairs()
                .find(|(k, _)| k == "match[]")
                .unwrap()
                .1
                .to_string();
            let node = if query.contains("first") {
                "first-node"
            } else if query.contains("second") {
                "second-node"
            } else {
                "parent-node"
            };
            tx.send(query).unwrap();
            let body = serde_json::json!({"status":"success","data":[node]}).to_string();
            socket.write_all(format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nContent-Type: application/json\r\nConnection: close\r\n\r\n{}",body.len(),body).as_bytes()).await.unwrap();
        }
    });
    let declarations = VariableDeclarations {
        scopes: vec![
            VariableScope {
                parent: None,
                variables: vec![local_declaration("node", None)],
            },
            VariableScope {
                parent: Some(0),
                variables: vec![local_declaration("parent", Some(section_query("parent")))],
            },
            VariableScope {
                parent: Some(1),
                variables: vec![local_declaration("scope", Some(section_query("first")))],
            },
            VariableScope {
                parent: Some(1),
                variables: vec![local_declaration("scope", Some(section_query("second")))],
            },
        ],
        panel_scopes: vec![2, 3],
        classic: vec![],
    };
    install_variables(&mut app, &declarations, HashMap::new());
    for panel in &mut app.panels {
        panel.spec_mut().exprs.clear();
    }
    let dynamic = app.dynamic.as_mut().unwrap();
    for panel in &mut dynamic.templates {
        panel.spec_mut().exprs.clear();
    }
    dynamic.behaviors.get_mut(&0).unwrap().conditions = Some(Conditions {
        show: true,
        all: true,
        items: vec![Condition::Variable {
            name: "node".into(),
            operator: Operator::Equals,
            value: "never".into(),
        }],
    });
    dynamic.layout = DashboardModel::from_spec(DashboardSpec {
        layout: DashboardLayout::new(vec![DashboardLayoutItem::Row(DashboardRow::new(
            RowId(0),
            "Outer",
            false,
            false,
            vec![DashboardLayoutItem::Tabs(DashboardTabs::new(
                TabGroupId(0),
                vec![
                    DashboardTab {
                        title: "First".into(),
                        children: vec![DashboardLayoutItem::AutoGrid(DashboardAutoGrid {
                            options: AutoGridOptions::default(),
                            items: test_items(vec![0]),
                        })],
                    },
                    DashboardTab {
                        title: "Second".into(),
                        children: vec![DashboardLayoutItem::panel(1)],
                    },
                ],
            ))],
        ))]),
        ..Default::default()
    });
    *app.layout.test_layout_mut() = dynamic.layout.layout().clone();
    app.reconcile_dynamic();
    assert!(app.visible_panel_indices().is_empty());
    tokio::time::timeout(Duration::from_secs(3), app.refresh())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(requests.try_recv().unwrap(), "up{section=\"parent\"}");
    assert_eq!(
        requests.try_recv().unwrap(),
        "up{section=\"first\",parent=\"parent-node\"}"
    );
    assert!(
        requests.try_recv().is_err(),
        "inactive tab variable must not be queried"
    );
    assert_eq!(
        app.variables.lookup(2, "scope").unwrap().values,
        ["first-node"]
    );
    assert_eq!(app.variables.lookup(3, "scope").unwrap().values, ["a"]);
    let indices = tokio::time::timeout(Duration::from_secs(3), app.activate_tab(TabGroupId(0), 1))
        .await
        .unwrap()
        .unwrap();
    app.refresh_after_activation(indices.unwrap()).await;
    assert_eq!(
        requests.try_recv().unwrap(),
        "up{section=\"second\",parent=\"parent-node\"}"
    );
    assert!(requests.try_recv().is_err());
    assert_eq!(
        app.variables.lookup(2, "scope").unwrap().values,
        ["first-node"]
    );
    assert_eq!(
        app.variables.lookup(3, "scope").unwrap().values,
        ["second-node"]
    );
    app.layout.set_row_collapsed(RowId(0), true);
    app.refresh().await.unwrap();
    assert!(requests.try_recv().is_err());
    server.abort();
}
