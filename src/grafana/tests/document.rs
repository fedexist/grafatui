//! Document import tests.

use super::*;

#[test]
fn rejects_unsupported_resource_versions() {
    for version in [
        "dashboard.grafana.app/v1",
        "dashboard.grafana.app/v2alpha1",
        "dashboard.grafana.app/v2beta1",
    ] {
        let json = format!(r#"{{"apiVersion":"{version}","kind":"Dashboard","spec":{{}}}}"#);
        let error = parse_grafana_dashboard(&json).unwrap_err().to_string();
        assert!(error.contains(version));
        assert!(error.contains("apiVersion"));
    }
}

#[test]
fn rejects_resource_envelope_without_api_version() {
    let error =
        parse_grafana_dashboard(r#"{"kind":"Dashboard","spec":{"title":"Incomplete resource"}}"#)
            .expect_err("resource-shaped JSON without apiVersion must be rejected")
            .to_string();

    assert!(
        error.contains("apiVersion"),
        "expected missing apiVersion error, got `{error}`"
    );
}

#[test]
fn rejects_unsupported_v2_layouts() {
    let json = minimal_v2_with_layout(serde_json::json!({"kind": "FutureLayout", "spec": {}}));
    let error = parse_grafana_dashboard(&json.to_string())
        .unwrap_err()
        .to_string();
    assert!(error.contains("FutureLayout"));
    assert!(error.contains("spec.layout.kind"));
}

#[test]
fn rejects_invalid_v2_resource_kind() {
    for kind in [None, Some("Folder")] {
        let mut json = valid_v2_resource();
        if let Some(kind) = kind {
            json["kind"] = serde_json::json!(kind);
        } else {
            json.as_object_mut().unwrap().remove("kind");
        }
        assert!(
            parse_grafana_dashboard(&json.to_string())
                .unwrap_err()
                .to_string()
                .contains("kind")
        );
    }
}

#[test]
fn rejects_missing_or_non_object_v2_spec() {
    for spec in [None, Some(serde_json::json!([]))] {
        let mut json = valid_v2_resource();
        if let Some(spec) = spec {
            json["spec"] = spec;
        } else {
            json.as_object_mut().unwrap().remove("spec");
        }
        assert!(
            parse_grafana_dashboard(&json.to_string())
                .unwrap_err()
                .to_string()
                .contains("spec")
        );
    }
}

#[test]
fn rejects_malformed_v2_time_settings_fields() {
    let mut non_object_settings = valid_v2_resource();
    non_object_settings["spec"]["timeSettings"] = serde_json::json!("30s");
    let error = parse_grafana_dashboard(&non_object_settings.to_string())
        .unwrap_err()
        .to_string();
    assert!(error.contains("spec.timeSettings"));

    let mut non_string_refresh = valid_v2_resource();
    non_string_refresh["spec"]["timeSettings"]["autoRefresh"] = serde_json::json!(30);
    let error = parse_grafana_dashboard(&non_string_refresh.to_string())
        .unwrap_err()
        .to_string();
    assert!(error.contains("spec.timeSettings.autoRefresh"));
}

/// `v2_grafana13_export.yaml` is `v2_grafana13_export.json` re-serialized as
/// YAML, the other format Grafana's "Export as code" offers for V2 resources.
#[test]
fn v2_yaml_resource_imports_like_its_json_equivalent() {
    let json = parse_grafana_dashboard(include_str!(
        "../../../tests/fixtures/grafana/v2_grafana13_export.json"
    ))
    .unwrap();
    let yaml = import_document(
        include_str!("../../../tests/fixtures/grafana/v2_grafana13_export.yaml"),
        DocumentFormat::Yaml,
    )
    .unwrap();

    assert_eq!(yaml.spec.title, json.spec.title);
    assert_eq!(yaml.spec.layout, json.spec.layout);
    assert_eq!(yaml.spec.initial_values, json.spec.initial_values);
    assert_eq!(yaml.spec.variables.classic, json.spec.variables.classic);
    assert_eq!(yaml.spec.refresh_rate_ms, json.spec.refresh_rate_ms);
    assert_eq!(yaml.diagnostics, json.diagnostics);
    let exprs = |import: &ImportedDashboard| -> Vec<Vec<String>> {
        import
            .spec
            .panels
            .iter()
            .map(|query| query.exprs.clone())
            .collect()
    };
    assert_eq!(exprs(&yaml), exprs(&json));
}

#[test]
fn document_format_follows_file_extension() {
    for (path, format) in [
        ("dash.json", DocumentFormat::Json),
        ("dash.JSON", DocumentFormat::Json),
        ("dash.yaml", DocumentFormat::Yaml),
        ("dash.yml", DocumentFormat::Yaml),
        ("dash", DocumentFormat::Json),
        ("dash.txt", DocumentFormat::Json),
    ] {
        assert_eq!(
            DocumentFormat::from_path(std::path::Path::new(path)),
            format,
            "{path}"
        );
    }
}

#[test]
fn json_files_report_json_errors_without_yaml_fallback() {
    let error = parse_document(
        "apiVersion: dashboard.grafana.app/v2\n",
        DocumentFormat::Json,
    )
    .unwrap_err();
    assert!(format!("{error:#}").contains("parsing Grafana dashboard JSON"));
}

#[test]
fn unknown_extensions_remain_strict_json() {
    let format = DocumentFormat::from_path(std::path::Path::new("dashboard.txt"));
    let error = parse_document("apiVersion: dashboard.grafana.app/v2\n", format).unwrap_err();
    let error = format!("{error:#}");
    assert!(error.contains("parsing Grafana dashboard JSON"), "{error}");
    assert!(!error.contains("or YAML"), "{error}");
}

#[test]
fn yaml_documents_must_be_mappings() {
    let error = parse_document("- a\n- b\n", DocumentFormat::Yaml).unwrap_err();
    assert!(error.to_string().contains("expected a mapping"), "{error}");
}

#[test]
fn yaml_requires_exact_v2_resource() {
    for (document, expected) in [
        ("title: Classic dashboard\npanels: []\n", "apiVersion"),
        (
            "apiVersion: dashboard.grafana.app/v1\nkind: Dashboard\nspec: {}\n",
            "dashboard.grafana.app/v1",
        ),
    ] {
        let error = import_document(document, DocumentFormat::Yaml)
            .expect_err(expected)
            .to_string();
        assert!(error.contains(expected), "expected {expected}, got {error}");
    }
}

#[test]
fn yaml_rejects_multiple_documents() {
    let error = parse_document(
        "apiVersion: dashboard.grafana.app/v2\nkind: Dashboard\nspec: {}\n---\napiVersion: dashboard.grafana.app/v2\nkind: Dashboard\nspec: {}\n",
        DocumentFormat::Yaml,
    )
    .unwrap_err();
    assert!(format!("{error:#}").contains("YAML"), "{error:#}");
}
