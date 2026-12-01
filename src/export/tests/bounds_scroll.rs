use super::content_fit::{fitted_app, rows};
use super::*;
use crate::app::panel_scroll::BodyScrollAction;
use crate::dashboard::DashboardLayoutItem;
use crate::runtime::panel_scroll::{reconcile_panel_body_scroll, scroll_selected_body};

fn bounded_app() -> (AppState, ExportSession) {
    let (mut app, session) = fitted_app();
    let DashboardLayoutItem::AutoGrid(ref mut g) = app.layout.test_layout_mut().items[0] else {
        panic!()
    };
    g.options.max_height = Some(10);
    (app, session)
}

#[test]
fn bounds_scroll_exports_preserve_defaults_and_capture_windows() {
    let (mut app, _session) = bounded_app();
    let viewport = Rect::new(0, 0, 100, 40);
    assert_eq!(
        ui::visible_dashboard_rects(viewport, &app.view())[0].rect,
        Rect::new(1, 4, 98, 10)
    );
    let svg = render_svg(&app.view(), viewport);
    for n in 1..=6 {
        assert!(svg.contains(&format!("row{n:02}")));
    }
    assert!(!svg.contains("row07"));
    scroll_selected_body(viewport, &mut app, BodyScrollAction::End);
    let svg = render_svg(&app.view(), viewport);
    for n in 15..=20 {
        assert!(svg.contains(&format!("row{n:02}")));
    }
    for n in 1..=14 {
        assert!(!svg.contains(&format!("row{n:02}")));
    }
    assert!(svg.contains(r#"x="10" y="72" width="980" height="180""#));
    app.mode = AppMode::Fullscreen;
    reconcile_panel_body_scroll(viewport, &mut app);
    let svg = render_svg(&app.view(), viewport);
    assert_eq!(app.panel_scroll.offset(&app.panels[0].id), 0);
    assert!(svg.contains("row20"));
    assert!(svg.contains("row01"));
    let dir = test_export_dir("bounds-scroll-png");
    fs::create_dir_all(&dir).unwrap();
    write_png(&svg, &dir.join("frame.png")).unwrap();
    assert!(
        fs::read(dir.join("frame.png"))
            .unwrap()
            .starts_with(b"\x89PNG")
    );
    fs::remove_dir_all(dir).unwrap();
}
#[test]
fn bounds_scroll_exports_error_wrap_and_style() {
    let (mut app, _session) = bounded_app();
    let viewport = Rect::new(0, 0, 12, 24);
    app.panels[0].data.series.clear();
    app.panels[0].data.last_error = Some("one two three four".into());
    let default_svg = render_svg(&app.view(), viewport);
    assert!(default_svg.contains("one two"));
    app.theme.text = Color::Rgb(4, 5, 6);
    let svg = render_svg(&app.view(), viewport);
    assert!(svg.contains("A - ERROR"));
    for (y, line) in [(105, "one two"), (123, "three"), (141, "four")] {
        assert!(svg.contains(&format!(r##"x="20.00" y="{y}.00" fill="#040506" font-size="13.0" text-anchor="start">{line}</text>"##)),"{svg}");
    }
    app.panels[0].data.last_error = Some(
        (0..20)
            .map(|n| format!("<error{n:02}&>"))
            .collect::<Vec<_>>()
            .join("\n"),
    );
    let viewport = Rect::new(0, 0, 100, 40);
    reconcile_panel_body_scroll(viewport, &mut app);
    scroll_selected_body(viewport, &mut app, BodyScrollAction::End);
    app.theme.text = Theme::default().text;
    let svg = render_svg(&app.view(), viewport);
    assert!(svg.contains("&lt;error12&amp;&gt;"));
    assert!(svg.contains("&lt;error19&amp;&gt;"));
    assert!(!svg.contains("error11"));
    assert!(!svg.contains("<error"));
    let DashboardLayoutItem::AutoGrid(ref mut g) = app.layout.test_layout_mut().items[0] else {
        panic!()
    };
    g.options.fit_content = false;
    let svg = render_svg(&app.view(), viewport);
    assert!(svg.contains(r##"fill="#cc3333""##));
    assert!(!svg.contains("A - ERROR"));
}
#[test]
fn bounds_scroll_recording_tracks_body_noops_and_content_changes() {
    let (mut app, mut session) = bounded_app();
    let viewport = Rect::new(0, 0, 100, 40);

    toggle_recording(&app.view(), &mut session, viewport).unwrap();
    let dir = session
        .recording_dir()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf();
    assert_eq!(session.frame_count(), 1);
    for (action, count) in [
        (BodyScrollAction::Down, 2),
        (BodyScrollAction::End, 3),
        (BodyScrollAction::End, 3),
    ] {
        scroll_selected_body(viewport, &mut app, action);
        capture_recording_frame(&app.view(), &mut session, viewport).unwrap();
        assert_eq!(session.frame_count(), count);
    }
    app.panels[0].data.series = rows(1);
    reconcile_panel_body_scroll(viewport, &mut app);
    capture_recording_frame(&app.view(), &mut session, viewport).unwrap();
    assert_eq!(session.frame_count(), 4);
    app.panels[0].data.series.clear();
    app.panels[0].data.last_error = Some("one two three four".into());
    reconcile_panel_body_scroll(viewport, &mut app);
    capture_recording_frame(&app.view(), &mut session, viewport).unwrap();
    assert_eq!(session.frame_count(), 5);
    let viewport = Rect::new(0, 0, 12, 24);
    reconcile_panel_body_scroll(viewport, &mut app);
    capture_recording_frame(&app.view(), &mut session, viewport).unwrap();
    assert_eq!(session.frame_count(), 6);
    stop_recording(&mut session, RecordingCompletionReason::Quit).unwrap();
    fs::remove_dir_all(dir).unwrap();
}
