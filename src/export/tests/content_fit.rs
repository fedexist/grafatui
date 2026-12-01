use super::*;
use crate::dashboard::{AutoGridOptions, DashboardAutoGrid, test_items};
use crate::dashboard::{DashboardItemId, DashboardLayout, DashboardLayoutItem};

pub(super) fn rows(count: usize) -> Vec<SeriesView> {
    (1..=count)
        .map(|i| SeriesView {
            query_index: 0,
            name: format!("row{i:02}"),
            display_name: None,
            value: Some(i as f64),
            points: vec![],
        })
        .collect()
}
pub(super) fn fitted_app() -> (AppState, ExportSession) {
    let (mut app, session) = test_app(ExportOptions {
        dir: test_export_dir("content-fit"),
        format: ExportFormat::Both,
        record_max_frames: 10,
    });
    app.time.set_view_end_ts(1_783_080_000);
    app.panels[0].spec_mut().title = "A".into();
    app.panels[0].spec_mut().panel_type = PanelType::Table;
    app.panels[0].data.series = rows(20);
    app.apply_layout(DashboardLayout::new(vec![DashboardLayoutItem::AutoGrid(
        DashboardAutoGrid {
            options: AutoGridOptions {
                fit_content: true,
                min_height: Some(0),
                match_row_heights: false,
                ..Default::default()
            },
            items: test_items(vec![0]),
        },
    )]));
    (app, session)
}

#[test]
fn content_fit_export_keeps_last_measured_row() {
    let (mut app, _session) = fitted_app();
    let viewport = Rect::new(0, 0, 100, 40);
    let rect = ui::visible_dashboard_rects(viewport, &app.view())[0].rect;
    assert_eq!(rect, Rect::new(1, 4, 98, 24));
    let svg = render_svg(&app.view(), viewport);
    for i in 1..=20 {
        assert!(svg.contains(&format!("row{i:02}")), "missing row{i:02}");
    }
    assert!(svg.contains(r#"x="10" y="72" width="980" height="432""#));
    let dir = test_export_dir("content-fit-png");
    fs::create_dir_all(&dir).unwrap();
    write_png(&svg, &dir.join("table.png")).unwrap();
    assert!(
        fs::read(dir.join("table.png"))
            .unwrap()
            .starts_with(b"\x89PNG")
    );
    fs::remove_dir_all(dir).unwrap();
    app.document_scroll = 3;
    let svg = render_svg(&app.view(), Rect::new(0, 0, 100, 24));
    assert!(svg.contains("row20"));
    assert!(!svg.contains("row01"));
    assert!(!svg.contains("row09"));
    assert!(svg.contains("row10"));
    app.document_scroll = 0;
    app.panels[0].data.series = rows(1);
    app.panels[0].data.series[0].name = "<name&>".into();
    app.panels[0].data.series[0].value = None;
    app.panels[0].spec_mut().display.no_value = Some("<missing&>".into());
    let svg = render_svg(&app.view(), viewport);
    assert!(svg.contains("&lt;name&amp;&gt;"));
    assert!(svg.contains("&lt;missing&amp;&gt;"));
    app.panels[0].data.series.clear();
    app.panels[0].data.last_error = Some("<error&>".into());
    let svg = render_svg(&app.view(), viewport);
    assert!(svg.contains("&lt;error&amp;&gt;"));
}

#[test]
fn content_fit_recording_tracks_data_and_resize() {
    let (mut app, mut session) = fitted_app();
    let template = app.panels[0].clone();
    app.panels = (0..4)
        .map(|i| {
            let mut p = template.clone();
            p.spec_mut().title = ["A", "B", "C", "D"][i].into();
            p.data.series = rows([3, 20, 1, 0][i]);
            if i == 2 {
                p.spec_mut().panel_type = PanelType::Stat;
            }
            p
        })
        .collect();
    app.reindex_panels_for_test();
    let DashboardLayoutItem::AutoGrid(ref mut group) = app.layout.test_layout_mut().items[0] else {
        panic!()
    };
    group.items = test_items(vec![0, 1, 2, 3]);
    let viewport = Rect::new(0, 0, 100, 48);
    for (x, y, w, h) in [
        (10, 72, 490, 126),
        (500, 72, 490, 432),
        (10, 504, 490, 306),
        (500, 504, 490, 54),
    ] {
        assert!(
            render_svg(&app.view(), viewport)
                .contains(&format!(r#"x="{x}" y="{y}" width="{w}" height="{h}""#))
        );
    }

    toggle_recording(&app.view(), &mut session, viewport).unwrap();
    let dir = session
        .recording_dir()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf();
    assert_eq!(session.frame_count(), 1);
    app.panels[1].data.series = rows(25);
    capture_recording_frame(&app.view(), &mut session, viewport).unwrap();
    assert_eq!(session.frame_count(), 2);
    app.panels[1].data.series = rows(1);
    capture_recording_frame(&app.view(), &mut session, viewport).unwrap();
    assert_eq!(session.frame_count(), 3);
    app.navigation
        .set_selected_item(Some(DashboardItemId::panel(3)));
    capture_recording_frame(&app.view(), &mut session, Rect::new(0, 0, 140, 48)).unwrap();
    assert_eq!(session.frame_count(), 4);
    capture_recording_frame(&app.view(), &mut session, Rect::new(0, 0, 140, 48)).unwrap();
    assert_eq!(session.frame_count(), 4);
    stop_recording(&mut session, RecordingCompletionReason::Quit).unwrap();
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn content_fit_export_preserves_numeric_missing_and_threshold_colors() {
    use crate::dashboard::panel::{ThresholdMode, ThresholdStep, Thresholds};
    let (mut app, _session) = fitted_app();
    app.theme.palette[0] = Color::Rgb(1, 2, 3);
    app.theme.text = Color::Rgb(4, 5, 6);
    app.panels[0].data.series = rows(3);
    app.panels[0].set_series_visible(0, false);
    app.panels[0].data.series[2].value = None;
    app.panels[0].spec_mut().display.no_value = Some("missing".into());
    for fit in [false, true] {
        let DashboardLayoutItem::AutoGrid(ref mut group) = app.layout.test_layout_mut().items[0]
        else {
            panic!()
        };
        group.options.fit_content = fit;
        app.panels[0].spec_mut().thresholds = None;
        let svg = render_svg(&app.view(), Rect::new(0, 0, 100, 40));
        assert!(!svg.contains("row01"));
        assert!(
            svg.contains(r##"fill="#010203" font-size="11.0" text-anchor="start">2.00</text>"##),
            "numeric default color changed"
        );
        assert!(
            svg.contains(r##"fill="#040506" font-size="11.0" text-anchor="start">missing</text>"##)
        );
        app.panels[0].spec_mut().thresholds = Some(Thresholds {
            mode: ThresholdMode::Absolute,
            steps: vec![ThresholdStep {
                value: None,
                color: Color::Rgb(7, 8, 9),
            }],
            style: None,
        });
        let svg = render_svg(&app.view(), Rect::new(0, 0, 100, 40));
        assert!(
            svg.contains(r##"fill="#070809" font-size="11.0" text-anchor="start">2.00</text>"##)
        );
        assert!(
            svg.contains(r##"fill="#040506" font-size="11.0" text-anchor="start">missing</text>"##)
        );
    }
}
