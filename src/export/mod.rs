/*
 * Copyright 2026 Federico D'Ambrosio
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *     http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */

//! Image export and frame recording. The entry points take a read-only
//! dashboard view plus the per-dashboard session that owns export state.

mod output;
pub(crate) mod recording;
mod svg;

#[cfg(test)]
pub(crate) use recording::RecordingFrame;
pub(crate) use recording::{
    RecordingCompletionReason, RecordingState, capture_recording_frame, stop_recording,
    toggle_recording,
};

use crate::app::DashboardView;
use anyhow::{Result, anyhow};
use clap::ValueEnum;
use ratatui::layout::Rect;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize, ValueEnum)]
#[serde(rename_all = "lowercase")]
pub(crate) enum ExportFormat {
    #[default]
    Svg,
    Png,
    Both,
}

#[derive(Debug, Clone)]
pub(crate) struct ExportOptions {
    pub(crate) dir: PathBuf,
    pub(crate) format: ExportFormat,
    pub(crate) record_max_frames: usize,
}

impl Default for ExportOptions {
    fn default() -> Self {
        Self {
            dir: PathBuf::from("./grafatui-exports"),
            format: ExportFormat::Svg,
            record_max_frames: 300,
        }
    }
}

impl ExportOptions {
    pub(crate) fn validate(self) -> Result<Self> {
        if self.record_max_frames == 0 {
            return Err(anyhow!("record_max_frames must be greater than 0"));
        }
        Ok(self)
    }
}

/// Per-dashboard export state. Options and the active recording belong to one
/// dashboard slot; the status text is a transient output slot that runtime
/// moves into its own session status after each export step.
#[derive(Debug, Default)]
pub(crate) struct ExportSession {
    options: ExportOptions,
    recording: Option<RecordingState>,
    status: Option<String>,
}

impl ExportSession {
    pub(crate) fn new(options: ExportOptions) -> Self {
        Self {
            options,
            recording: None,
            status: None,
        }
    }

    pub(crate) fn is_recording(&self) -> bool {
        self.recording.is_some()
    }

    #[cfg(test)]
    pub(crate) fn recording_dir(&self) -> Option<&std::path::Path> {
        self.recording
            .as_ref()
            .map(|recording| recording.dir.as_path())
    }

    #[cfg(test)]
    pub(crate) fn frame_count(&self) -> usize {
        self.recording
            .as_ref()
            .map_or(0, |recording| recording.frame_count)
    }

    #[cfg(test)]
    pub(crate) fn recording_frames(&self) -> &[RecordingFrame] {
        self.recording
            .as_ref()
            .map_or(&[], |recording| &recording.frames)
    }

    #[cfg(test)]
    pub(crate) fn last_svg(&self) -> Option<&str> {
        self.recording
            .as_ref()
            .and_then(|recording| recording.last_svg.as_deref())
    }

    #[cfg(test)]
    pub(crate) fn status(&self) -> Option<&str> {
        self.status.as_deref()
    }

    pub(crate) fn take_status(&mut self) -> Option<String> {
        self.status.take()
    }

    pub(crate) fn set_status(&mut self, status: impl Into<String>) {
        self.status = Some(status.into());
    }
}

/// Renders and writes the current dashboard once.
pub(crate) fn export_current(
    view: &DashboardView<'_>,
    session: &mut ExportSession,
    viewport: Rect,
) -> Result<()> {
    let svg = svg::render_svg_recording(view, viewport, session.is_recording());
    let stem = format!("grafatui-{}", output::timestamp_id());
    let paths = output::write_outputs(&svg, &session.options.dir, &stem, session.options.format)?;
    session.set_status(format!("Exported {}", output::display_paths(&paths)));
    Ok(())
}

/// Test-only rendering entry point: it starts from a clean (non-recording)
/// export state so cross-layer suites can assert SVG output without owning an
/// `ExportSession`. Production code goes through `export_current`, which uses
/// the session's real recording state; renderer internals stay private to
/// `svg` and are not duplicated here.
#[cfg(test)]
pub(crate) fn render_svg(view: &DashboardView<'_>, viewport: Rect) -> String {
    svg::render_svg_recording(view, viewport, false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::Theme;
    use crate::app::{AppMode, AppState, PanelRuntime, SeriesView};
    use crate::dashboard::panel::PanelType;
    use crate::dashboard::panel::{
        GraphAxisPlacement, GraphDrawStyle, GraphOptions, GraphPointMode, GraphStackingMode,
        PanelOptions,
    };
    use crate::dashboard::{
        DashboardItemId, DashboardLayout, DashboardLayoutItem, DashboardRow, DashboardTab,
        DashboardTabs, RowId, TabGroupId,
    };
    use crate::export::output::{system_fonts, timestamp_id, write_atomic, write_png};
    use crate::export::svg::FONT_SIZE;
    use crate::export::svg::primitives::*;
    use crate::export::{ExportSession, recording::start_recording};
    use crate::ui;
    use ratatui::style::Color;
    use std::fs;
    use std::sync::Arc;

    fn test_panel(start: f64) -> PanelRuntime {
        let mut panel = crate::app::test_runtime("CPU <main>");
        panel.data.series = vec![SeriesView {
            query_index: 0,
            name: "usage & total".to_string(),
            display_name: None,
            value: Some(10.0),
            points: vec![(start, 0.0), (start + 50.0, 50.0), (start + 100.0, 100.0)],
        }];
        panel.data.last_samples = 3;
        panel
    }

    #[test]
    fn stale_panel_export_keeps_data_and_marks_the_title() {
        let mut app = test_app_with_panel_type(PanelType::Graph);
        app.panels[0].spec_mut().exprs = vec!["up".to_string()];
        app.panels[0].data.series[0].query_index = 0;
        app.panels[0].data.last_error =
            Some("query_range failed for `up`: bad expression".to_string());
        app.panels[0].data.notices.stale_queries = 1;

        let svg = render_svg(&app.view(), Rect::new(0, 0, 100, 40));

        assert!(
            svg.contains("CPU &lt;main&gt; ⚠ stale: queries failed"),
            "{svg}"
        );
        assert!(svg.contains("usage &amp; total"), "{svg}");
        assert!(!svg.contains("query_range failed"), "{svg}");
    }

    fn test_export_dir(name: &str) -> PathBuf {
        let suffix = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!("grafatui-{name}-{}-{suffix}", std::process::id()))
    }

    fn test_app(export: ExportOptions) -> (AppState, ExportSession) {
        let prom = crate::prom::PromClient::new("http://localhost:9090".to_string());
        let now = chrono::Utc::now().timestamp() as f64;
        let range = std::time::Duration::from_secs(100);
        let app = AppState::new_test(
            prom,
            range,
            std::time::Duration::from_secs(10),
            std::time::Duration::from_secs(1),
            "Dash & Main".to_string(),
            vec![test_panel(now - range.as_secs_f64())],
            0,
            Theme::default(),
            "dashed-line".to_string(),
        );
        (app, ExportSession::new(export))
    }

    mod bounds_scroll;
    #[path = "content_fit.rs"]
    mod content_fit;

    #[test]
    fn auto_grid_export_uses_visible_projection_and_records_resize() {
        use crate::dashboard::{AutoGridOptions, DashboardAutoGrid};
        let dir = test_export_dir("auto-grid");
        let (mut app, mut session) = test_app(ExportOptions {
            dir: dir.clone(),
            format: ExportFormat::Both,
            record_max_frames: 10,
        });
        app.time.set_view_end_ts(1_783_080_000);
        app.panels = (0..4)
            .map(|index| {
                let mut panel = test_panel(1_783_079_900.0);
                panel.spec_mut().title = ["A", "B", "C", "D"][index].into();
                panel.spec_mut().panel_type = PanelType::Stat;
                panel.data.series[0].value = Some((index + 1) as f64);
                panel
            })
            .collect();
        app.reindex_panels_for_test();
        app.apply_layout(DashboardLayout::new(vec![DashboardLayoutItem::AutoGrid(
            DashboardAutoGrid {
                options: AutoGridOptions::default(),
                items: crate::dashboard::test_items(vec![0, 1, 2, 3]),
            },
        )]));
        let viewport = Rect::new(0, 0, 140, 40);
        let svg = render_svg(&app.view(), viewport);
        assert!(svg.contains(r#"width="1400" height="720""#));
        // Hand-derived positions after the dashboard's border/header/footer margins.
        for (x, y, w, h) in [
            (10.0, 72.0, 460.0, 324.0),
            (470.0, 72.0, 460.0, 324.0),
            (930.0, 72.0, 460.0, 324.0),
            (10.0, 396.0, 460.0, 270.0),
        ] {
            assert!(svg.contains(&format!(
                r#"<rect x="{x:.0}" y="{y:.0}" width="{w:.0}" height="{h:.0}""#
            )));
        }
        toggle_recording(&app.view(), &mut session, viewport).unwrap();
        assert_eq!(session.frame_count(), 1);
        let narrow = Rect::new(0, 0, 100, 40);
        capture_recording_frame(&app.view(), &mut session, narrow).unwrap();
        assert_eq!(session.frame_count(), 2);
        capture_recording_frame(&app.view(), &mut session, narrow).unwrap();
        assert_eq!(session.frame_count(), 2);
        assert!(
            session
                .recording_dir()
                .unwrap()
                .join("frame-000001.png")
                .exists()
        );
        toggle_recording(&app.view(), &mut session, narrow).unwrap();
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn fill_screen_export_records_width_and_height_changes() {
        use crate::dashboard::{AutoGridOptions, DashboardAutoGrid};
        let dir = test_export_dir("fill-screen");
        let (mut app, mut session) = test_app(ExportOptions {
            dir: dir.clone(),
            format: ExportFormat::Both,
            record_max_frames: 10,
        });
        app.time.set_view_end_ts(1_783_080_000);
        app.panels = (0..4)
            .map(|index| {
                let mut panel = test_panel(1_783_079_900.0);
                panel.spec_mut().title = ["A", "B", "C", "D"][index].into();
                panel.spec_mut().panel_type = PanelType::Stat;
                panel.data.series[0].value = Some((index + 1) as f64);
                panel
            })
            .collect();
        app.reindex_panels_for_test();
        app.apply_layout(DashboardLayout::new(vec![DashboardLayoutItem::AutoGrid(
            DashboardAutoGrid {
                options: AutoGridOptions {
                    fill_screen: true,
                    ..Default::default()
                },
                items: crate::dashboard::test_items(vec![0, 1, 2, 3]),
            },
        )]));
        let viewport = Rect::new(0, 0, 140, 48);
        let svg = render_svg(&app.view(), viewport);
        assert!(svg.contains(r#"width="1400" height="864""#));
        // Hand-derived positions after the dashboard's border/header/footer margins.
        for (x, y, w, h) in [
            (10.0, 72.0, 460.0, 378.0),
            (470.0, 72.0, 460.0, 378.0),
            (930.0, 72.0, 460.0, 378.0),
            (10.0, 450.0, 460.0, 360.0),
        ] {
            assert!(svg.contains(&format!(
                r#"<rect x="{x:.0}" y="{y:.0}" width="{w:.0}" height="{h:.0}""#
            )));
        }
        toggle_recording(&app.view(), &mut session, viewport).unwrap();
        assert_eq!(session.frame_count(), 1);
        let narrow = Rect::new(0, 0, 100, 48);
        capture_recording_frame(&app.view(), &mut session, narrow).unwrap();
        assert_eq!(session.frame_count(), 2);
        let taller = Rect::new(0, 0, 100, 60);
        capture_recording_frame(&app.view(), &mut session, taller).unwrap();
        assert_eq!(session.frame_count(), 3);
        capture_recording_frame(&app.view(), &mut session, taller).unwrap();
        assert_eq!(session.frame_count(), 3);
        for frame in 1..=3 {
            assert!(
                session
                    .recording_dir()
                    .unwrap()
                    .join(format!("frame-{frame:06}.png"))
                    .exists()
            );
            assert!(
                session
                    .recording_dir()
                    .unwrap()
                    .join(format!("frame-{frame:06}.svg"))
                    .exists()
            );
        }
        toggle_recording(&app.view(), &mut session, narrow).unwrap();
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn atomic_writes_replace_files_and_leave_nothing_behind_on_failure() {
        let dir = std::env::temp_dir().join(format!(
            "grafatui-atomic-{}-{}",
            std::process::id(),
            timestamp_id()
        ));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("frame.svg");

        write_atomic(&path, b"first").unwrap();
        write_atomic(&path, b"second").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"second");

        // Renaming onto a directory fails; the temporary file must not linger.
        let occupied = dir.join("occupied");
        fs::create_dir_all(occupied.join("inner")).unwrap();
        assert!(write_atomic(&occupied, b"data").is_err());

        let mut names: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        assert_eq!(names, ["frame.svg", "occupied"]);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn system_fonts_are_loaded_once() {
        assert!(Arc::ptr_eq(&system_fonts(), &system_fonts()));
    }

    #[test]
    fn svg_tab_switch_changes_frame_and_escapes_active_title() {
        let recording_dir = test_export_dir("tabs-recording");
        let (mut app, mut session) = test_app(ExportOptions {
            dir: recording_dir.clone(),
            format: ExportFormat::Svg,
            record_max_frames: 10,
        });
        app.time.set_view_end_ts(1_783_080_000);
        let id = TabGroupId(0);
        app.apply_layout(DashboardLayout::new(vec![DashboardLayoutItem::Tabs(
            DashboardTabs::new(
                id,
                vec![
                    DashboardTab {
                        title: "CPU & load".into(),
                        children: vec![],
                    },
                    DashboardTab {
                        title: "Memory <rss>".into(),
                        children: vec![],
                    },
                ],
            ),
        )]));
        let viewport = Rect::new(0, 0, 100, 40);

        let before = render_svg(&app.view(), viewport);
        start_recording(&app.view(), &mut session, viewport).unwrap();
        assert_eq!(session.frame_count(), 1);
        app.layout.set_active_tab(id, 1);
        let after = render_svg(&app.view(), viewport);
        capture_recording_frame(&app.view(), &mut session, viewport).unwrap();
        assert_eq!(session.frame_count(), 2);

        assert_ne!(before, after);
        assert!(before.contains("CPU &amp; load"));
        assert!(after.contains("Memory &lt;rss&gt;"));
        assert!(after.contains("No supported panels in this tab"));
        app.layout.set_active_tab(id, 1);
        assert_eq!(render_svg(&app.view(), viewport), after);
        capture_recording_frame(&app.view(), &mut session, viewport).unwrap();
        assert_eq!(session.frame_count(), 2);
        if let Ok(root) = std::env::var("GRAFATUI_TABS_CAPTURE_DIR") {
            let directory = std::path::PathBuf::from(root).join("tabs-export");
            std::fs::create_dir_all(&directory).unwrap();
            std::fs::write(directory.join("tabs-export-100x40.svg"), &after).unwrap();
            write_png(&after, &directory.join("tabs-export-100x40.png")).unwrap();
        }
        std::fs::remove_dir_all(recording_dir).unwrap();
    }

    fn test_app_with_panel_type(panel_type: PanelType) -> AppState {
        let (mut app, _session) = test_app(ExportOptions::default());
        app.panels[0].spec_mut().panel_type = panel_type;
        app
    }

    fn nested_row_export_app() -> AppState {
        let (mut app, _session) = test_app(ExportOptions {
            dir: test_export_dir("nested-row"),
            format: ExportFormat::Svg,
            record_max_frames: 10,
        });
        let end_ts = app.time.view_end_ts();
        app.panels.push(test_panel(end_ts as f64 - 100.0));
        app.panels[0].spec_mut().title = "Visible child".to_string();
        app.panels[1].spec_mut().title = "Collapsed child".to_string();
        *app.layout.test_layout_mut() =
            DashboardLayout::new(vec![DashboardLayoutItem::Row(DashboardRow::new(
                RowId(0),
                "Expanded",
                false,
                false,
                vec![
                    DashboardLayoutItem::panel(0),
                    DashboardLayoutItem::Row(DashboardRow::new(
                        RowId(1),
                        "Nested",
                        true,
                        false,
                        vec![DashboardLayoutItem::panel(1)],
                    )),
                ],
            ))]);
        app.navigation
            .set_selected_item(Some(DashboardItemId::Row(RowId(0))));
        app
    }

    fn targeted(
        timestamp: f64,
        text: &str,
        tags: &[&str],
        titles: &[&str],
    ) -> crate::annotations::AnnotationEvent {
        crate::annotations::AnnotationEvent {
            time: chrono::DateTime::<chrono::Utc>::from_timestamp_millis(
                (timestamp * 1_000.0).round() as i64,
            )
            .unwrap(),
            text: text.to_string(),
            tags: tags.iter().map(|tag| (*tag).to_string()).collect(),
            target: crate::annotations::AnnotationTarget::PanelTitles(
                titles.iter().map(|title| (*title).to_string()).collect(),
            ),
        }
    }

    fn global(timestamp: f64, text: &str, tags: &[&str]) -> crate::annotations::AnnotationEvent {
        let mut event = crate::annotations::test_event_at(timestamp, text);
        event.tags = tags.iter().map(|tag| (*tag).to_string()).collect();
        event
    }

    fn panel_svg_section<'a>(svg: &'a str, title: &str, next_title: Option<&str>) -> &'a str {
        let start = svg
            .find(&format!(">{title}</text>"))
            .unwrap_or_else(|| panic!("missing panel title {title}"));
        let section = &svg[start..];
        match next_title {
            Some(next_title) => {
                &section[..section
                    .find(&format!(">{next_title}</text>"))
                    .unwrap_or_else(|| panic!("missing next panel title {next_title}"))]
            }
            None => section,
        }
    }

    fn assert_panel_title_offset(app: &mut AppState, viewport: Rect, index: usize) {
        let (rect, _) = ui::visible_panel_rects(viewport, &app.view())
            .into_iter()
            .find(|(_, panel_index)| *panel_index == index)
            .unwrap_or_else(|| panic!("panel {index} is not visible"));
        let rect = scaled_rect(rect);
        let title = &app.panels[index].spec.title;
        let svg = render_svg(&app.view(), viewport);
        let title_element = format!(
            r#"<text x="{:.2}" y="{:.2}" fill="{}" font-size="{FONT_SIZE:.1}" text-anchor="start">{}</text>"#,
            rect.left + 8.0,
            rect.top + 18.0,
            color_hex(app.theme.title, "#00c8ff"),
            escape_xml(title),
        );
        assert!(svg.contains(&title_element));
    }

    #[test]
    fn test_escape_xml() {
        assert_eq!(escape_xml("<a&b\"c'>"), "&lt;a&amp;b&quot;c&apos;&gt;");
    }

    #[test]
    fn test_escape_xml_replaces_invalid_xml_1_0_characters() {
        assert_eq!(
            escape_xml(
                "\u{0}\u{1}\t\n\r \u{d7ff}\u{e000}\u{fffd}\u{fffe}\u{ffff}\u{10000}\u{10ffff}&"
            ),
            "��\t\n\r \u{d7ff}\u{e000}\u{fffd}��\u{10000}\u{10ffff}&amp;"
        );
    }

    #[test]
    fn test_map_coordinates_respect_bounds() {
        let plot = PlotRect {
            left: 10.0,
            top: 20.0,
            width: 100.0,
            height: 50.0,
        };
        assert_eq!(map_x(50.0, [0.0, 100.0], plot), 60.0);
        assert_eq!(map_y(50.0, [0.0, 100.0], plot), 45.0);
    }

    #[test]
    fn test_value_ticks_are_interior() {
        let ticks = value_ticks(329.0, 1287.0);
        assert!(ticks.contains(&500.0));
        assert!(ticks.contains(&1000.0));
        assert!(!ticks.contains(&329.0));
        assert!(!ticks.contains(&1287.0));
    }

    #[test]
    fn test_time_ticks_choose_expected_boundaries() {
        let two_hours = time_ticks(11.0 * 3600.0 + 22.0 * 60.0, 13.0 * 3600.0 + 22.0 * 60.0);
        assert_eq!(two_hours, vec![12.0 * 3600.0, 13.0 * 3600.0]);

        let one_hour = time_ticks(12.0 * 3600.0 + 22.0 * 60.0, 13.0 * 3600.0 + 22.0 * 60.0);
        assert_eq!(one_hour, vec![12.5 * 3600.0, 13.0 * 3600.0]);

        let five_minutes = time_ticks(12.0 * 3600.0 + 22.0 * 60.0, 12.0 * 3600.0 + 27.0 * 60.0);
        assert_eq!(
            five_minutes,
            vec![
                12.0 * 3600.0 + 23.0 * 60.0,
                12.0 * 3600.0 + 24.0 * 60.0,
                12.0 * 3600.0 + 25.0 * 60.0,
                12.0 * 3600.0 + 26.0 * 60.0
            ]
        );
    }

    #[test]
    fn test_svg_contains_escaped_text_and_axes() {
        let (app, _session) = test_app(ExportOptions::default());

        let svg = render_svg(&app.view(), Rect::new(0, 0, 100, 40));
        assert!(svg.starts_with("<svg "));
        assert!(svg.contains("Dash &amp; Main"));
        assert!(svg.contains("CPU &lt;main&gt;"));
        assert!(svg.contains("<line "));
        assert!(svg.contains("<path "));
    }

    #[test]
    fn svg_renders_rows_and_omits_collapsed_descendants() {
        let app = nested_row_export_app();

        let svg = render_svg(&app.view(), Rect::new(0, 0, 100, 40));

        assert!(svg.contains("▼ Expanded"));
        assert!(svg.contains("▶   Nested"));
        assert!(svg.contains("Visible child"));
        assert!(!svg.contains("Collapsed child"));
    }

    #[test]
    fn svg_selected_row_uses_theme_style_and_escapes_title() {
        let mut app = nested_row_export_app();
        *app.layout.test_layout_mut() =
            DashboardLayout::new(vec![DashboardLayoutItem::Row(DashboardRow::new(
                RowId(0),
                "Expanded <&>",
                false,
                false,
                vec![DashboardLayoutItem::panel(0)],
            ))]);

        let svg = render_svg(&app.view(), Rect::new(0, 0, 100, 40));

        assert!(svg.contains("▼ Expanded &lt;&amp;&gt;"));
        assert!(svg.contains(r##"stroke="#d6c343" stroke-width="2.00""##));
        assert!(svg.contains(r#"font-weight="bold""#));
        assert!(svg.contains("panels=1/2"));
    }

    #[test]
    fn svg_keeps_hidden_header_rows_transparent() {
        let mut app = nested_row_export_app();
        *app.layout.test_layout_mut() =
            DashboardLayout::new(vec![DashboardLayoutItem::Row(DashboardRow::new(
                RowId(0),
                "Hidden row",
                true,
                true,
                vec![DashboardLayoutItem::panel(0)],
            ))]);

        let svg = render_svg(&app.view(), Rect::new(0, 0, 100, 40));

        assert!(svg.contains("Visible child"));
        assert!(!svg.contains("Hidden row"));
        assert!(svg.contains("panels=1/2"));
    }

    #[test]
    fn toggling_a_header_only_row_changes_the_recorded_frame() {
        let (mut app, mut session) = test_app(ExportOptions {
            dir: test_export_dir("header-only-row-recording"),
            format: ExportFormat::Svg,
            record_max_frames: 10,
        });
        *app.layout.test_layout_mut() = DashboardLayout::new(vec![DashboardLayoutItem::Row(
            DashboardRow::new(RowId(0), "Header only", false, false, vec![]),
        )]);
        app.navigation
            .set_selected_item(Some(DashboardItemId::Row(RowId(0))));
        start_recording(&app.view(), &mut session, Rect::new(0, 0, 100, 40)).unwrap();
        let expanded_svg = session.last_svg().unwrap().to_owned();

        app.layout.set_row_collapsed(RowId(0), true);
        capture_recording_frame(&app.view(), &mut session, Rect::new(0, 0, 100, 40)).unwrap();

        assert!(expanded_svg.contains("▼ Header only"));
        assert!(session.last_svg().unwrap().contains("▶ Header only"));
        assert_ne!(session.last_svg().unwrap(), expanded_svg);
        assert_eq!(session.frame_count(), 2);
    }

    #[test]
    fn test_graph_export_uses_refreshed_time_bounds() {
        let (mut app, _session) = test_app(ExportOptions::default());
        app.time.set_view_end_ts(1_700_000_000);
        app.time.set_range(std::time::Duration::from_secs(100));
        app.panels[0].data.series[0].points = vec![
            (1_699_999_900.0, 0.0),
            (1_699_999_950.0, 50.0),
            (1_700_000_000.0, 100.0),
        ];

        let svg = render_svg(&app.view(), Rect::new(0, 0, 100, 40));

        assert!(svg.contains(&ui::format_time(1_699_999_900.0)));
        assert!(svg.contains(&ui::format_time(1_700_000_000.0)));
    }

    #[test]
    fn annotation_target_and_filter_are_shared_by_svg() {
        let viewport = Rect::new(0, 0, 160, 50);
        let (mut app, _session) = test_app(ExportOptions::default());
        let mut memory = test_panel(app.time.view_end_ts() as f64 - 100.0);
        memory.id = crate::dashboard::PanelId::source(1);
        app.panels.push(memory);
        app.apply_layout(DashboardLayout::flat(2));
        app.panels[0].spec_mut().title = "CPU".to_string();
        app.panels[1].spec_mut().title = "Memory".to_string();
        app.time.set_view_end_ts(100);
        app.time.set_range(std::time::Duration::from_secs(100));
        app.time.set_cursor(50.0);
        app.annotations = crate::annotations::AnnotationState::from_events_for_test(vec![
            targeted(50.0, "cpu deploy", &["deploy"], &["CPU"]),
            targeted(50.0, "memory incident", &["incident"], &["Memory"]),
            global(50.0, "global deploy", &["deploy"]),
        ]);
        app.annotations
            .set_filter(crate::annotations::TagFilter::from_selected([
                "deploy".to_string()
            ]));

        assert_panel_title_offset(&mut app, viewport, 0);
        assert_panel_title_offset(&mut app, viewport, 1);
        let svg = render_svg(&app.view(), viewport);
        let cpu = panel_svg_section(&svg, "CPU", Some("Memory"));
        let memory = panel_svg_section(&svg, "Memory", None);

        assert_eq!(cpu.matches(r#"data-role="annotation-marker""#).count(), 1);
        assert!(cpu.contains(r#"data-role="annotation-count">2</text>"#));
        assert!(cpu.contains("cpu deploy"));
        assert!(cpu.contains("global deploy"));
        assert!(!cpu.contains("memory incident"));

        assert_eq!(
            memory.matches(r#"data-role="annotation-marker""#).count(),
            1
        );
        assert!(memory.contains(r#"data-role="annotation-count">•</text>"#));
        assert!(memory.contains("global deploy"));
        assert!(!memory.contains("cpu deploy"));
        assert!(!memory.contains("memory incident"));
    }

    #[test]
    fn annotation_modals_are_omitted_and_latest_snapshot_is_exported() {
        let viewport = Rect::new(0, 0, 120, 50);
        let (mut app, _session) = test_app(ExportOptions::default());
        app.time.set_view_end_ts(100);
        app.time.set_range(std::time::Duration::from_secs(100));
        app.time.set_cursor(50.0);
        app.open_annotation_cluster(vec![global(50.0, "old modal event", &[])]);
        app.annotations = crate::annotations::AnnotationState::from_events_for_test(vec![global(
            50.0,
            "latest snapshot event",
            &["draft-only-tag"],
        )]);
        let svg = render_svg(&app.view(), viewport);
        assert!(!svg.contains("old modal event"));
        assert!(svg.contains("latest snapshot event"));
        assert!(!svg.contains("annotations modal"));

        app.open_tag_filter_modal();
        let Some(crate::annotations::AnnotationModal::TagFilter(modal)) =
            app.annotation_modal.as_mut()
        else {
            panic!("tag filter modal should open");
        };
        modal.toggle_selected();

        app.time.clear_cursor();
        let svg = render_svg(&app.view(), viewport);
        assert!(!svg.contains("Filter annotations by tag"));
        assert!(!svg.contains("draft-only-tag"));
    }

    #[test]
    fn recording_changes_only_after_filter_apply_or_clear() {
        let dir = test_export_dir("annotation-filter-recording");
        let viewport = Rect::new(0, 0, 120, 50);
        let export = ExportOptions {
            dir: dir.clone(),
            format: ExportFormat::Svg,
            record_max_frames: 10,
        };
        let (mut app, mut session) = test_app(export);
        app.time.set_view_end_ts(100);
        app.time.set_range(std::time::Duration::from_secs(100));
        app.annotations = crate::annotations::AnnotationState::from_events_for_test(vec![
            global(50.0, "deploy event", &["deploy"]),
            global(75.0, "incident event", &["incident"]),
        ]);

        toggle_recording(&app.view(), &mut session, viewport).unwrap();
        assert_eq!(session.frame_count(), 1);

        app.open_tag_filter_modal();
        let draft = match app.annotation_modal.as_mut() {
            Some(crate::annotations::AnnotationModal::TagFilter(modal)) => {
                modal.toggle_selected();
                modal.draft().clone()
            }
            _ => panic!("tag filter modal should open"),
        };
        capture_recording_frame(&app.view(), &mut session, viewport).unwrap();
        assert_eq!(session.frame_count(), 1);

        app.annotations.set_filter(draft);
        capture_recording_frame(&app.view(), &mut session, viewport).unwrap();
        assert_eq!(session.frame_count(), 2);

        app.annotations
            .set_filter(crate::annotations::TagFilter::default());
        capture_recording_frame(&app.view(), &mut session, viewport).unwrap();
        assert_eq!(session.frame_count(), 3);

        toggle_recording(&app.view(), &mut session, viewport).unwrap();
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn graph_export_renders_visible_annotations_and_exact_cluster_count() {
        let mut app = test_app_with_panel_type(PanelType::Graph);
        app.time.set_view_end_ts(100);
        app.time.set_range(std::time::Duration::from_secs(100));
        app.annotations = crate::annotations::AnnotationState::from_events_for_test(vec![
            crate::annotations::test_event_at(50.0, "deploy"),
            crate::annotations::test_event_at(50.01, "rollback"),
            crate::annotations::test_event_at(50.02, "resolved"),
        ]);
        app.time.set_cursor(50.0);

        let svg = render_svg(&app.view(), Rect::new(0, 0, 120, 50));

        assert_eq!(svg.matches(r#"data-role="annotation-marker""#).count(), 1);
        assert!(svg.contains(r#"data-role="annotation-count">3</text>"#));
        assert_eq!(svg.matches(r#"data-role="annotation-detail""#).count(), 2);
        assert!(svg.contains("3 events near 1970-01-01 00:00:50 UTC"));
        assert!(svg.contains("deploy · rollback · resolved"));
    }

    #[test]
    fn graph_export_bounds_large_annotation_details_with_ellipsis() {
        let mut app = test_app_with_panel_type(PanelType::Graph);
        app.time.set_view_end_ts(100);
        app.time.set_range(std::time::Duration::from_secs(100));
        app.annotations = crate::annotations::AnnotationState::from_events_for_test(
            (0..100)
                .map(|index| {
                    crate::annotations::test_event_at(
                        50.0,
                        &format!("event-{index:03}-{}", "x".repeat(200)),
                    )
                })
                .collect(),
        );
        app.time.set_cursor(50.0);

        let svg = render_svg(&app.view(), Rect::new(0, 0, 120, 50));
        let detail_lines = svg
            .split(r#"data-role="annotation-detail""#)
            .skip(1)
            .map(|suffix| {
                suffix
                    .split_once('>')
                    .unwrap()
                    .1
                    .split_once("</text>")
                    .unwrap()
                    .0
            })
            .collect::<Vec<_>>();

        assert_eq!(detail_lines.len(), 2);
        assert!(detail_lines[0].starts_with("100 events near"));
        assert!(detail_lines[1].starts_with("event-000-"));
        assert!(detail_lines[1].ends_with('…'));
        assert!(!detail_lines[1].contains("event-001-"));
        assert!(detail_lines.iter().all(|line| line.chars().count() <= 120));
    }

    #[test]
    fn graph_export_routes_inclusive_fractional_annotations_and_escapes_active_details() {
        let mut app = test_app_with_panel_type(PanelType::Graph);
        app.time.set_view_end_ts(100);
        app.time.set_range(std::time::Duration::from_secs(100));
        app.theme.border_selected = Color::Rgb(1, 2, 3);
        let active_time = chrono::DateTime::parse_from_rfc3339("1970-01-01T00:00:50.123456789Z")
            .unwrap()
            .with_timezone(&chrono::Utc);
        let active_timestamp = active_time.timestamp() as f64
            + f64::from(active_time.timestamp_subsec_nanos()) / 1_000_000_000.0;
        app.annotations = crate::annotations::AnnotationState::from_events_for_test(vec![
            crate::annotations::test_event_at(0.0, "start"),
            crate::annotations::AnnotationEvent {
                time: active_time,
                text: "deploy <prod> & \"main\"".to_string(),
                tags: vec!["api&edge".to_string(), "<blue>".to_string()],
                target: crate::annotations::AnnotationTarget::All,
            },
            crate::annotations::test_event_at(100.0, "end"),
        ]);
        app.time.set_cursor(active_timestamp);

        let svg = render_svg(&app.view(), Rect::new(0, 0, 120, 50));

        assert_eq!(svg.matches(r#"data-role="annotation-marker""#).count(), 3);
        let active_marker = svg
            .split(r#"data-role="annotation-marker""#)
            .nth(2)
            .unwrap()
            .split("/>")
            .next()
            .unwrap();
        assert!(active_marker.contains(r##"stroke="#010203""##));
        assert!(svg.contains("1970-01-01 00:00:50.123 UTC"));
        assert!(!svg.contains("1970-01-01 00:00:50.123456789 UTC"));
        assert!(
            svg.contains("deploy &lt;prod&gt; &amp; &quot;main&quot; [api&amp;edge, &lt;blue&gt;]")
        );
        assert!(!svg.contains("usage &amp; total ("));
    }

    #[test]
    fn graph_export_omits_hidden_annotations_and_non_graph_markers() {
        let mut hidden = test_app_with_panel_type(PanelType::Graph);
        hidden.annotations = crate::annotations::AnnotationState::from_events_for_test(vec![
            crate::annotations::test_event_at(hidden.time.view_end_ts() as f64, "deploy"),
        ]);
        hidden.annotations.toggle_visibility();
        assert!(
            !render_svg(&hidden.view(), Rect::new(0, 0, 120, 50))
                .contains(r#"data-role="annotation-marker""#)
        );

        let mut stat = test_app_with_panel_type(PanelType::Stat);
        stat.annotations = crate::annotations::AnnotationState::from_events_for_test(vec![
            crate::annotations::test_event_at(stat.time.view_end_ts() as f64, "deploy"),
        ]);
        assert!(
            !render_svg(&stat.view(), Rect::new(0, 0, 120, 50))
                .contains(r#"data-role="annotation-marker""#)
        );

        let mut unknown = test_app_with_panel_type(PanelType::Unknown);
        unknown.annotations = crate::annotations::AnnotationState::from_events_for_test(vec![
            crate::annotations::test_event_at(unknown.time.view_end_ts() as f64, "deploy"),
        ]);
        assert!(
            !render_svg(&unknown.view(), Rect::new(0, 0, 120, 50))
                .contains(r#"data-role="annotation-marker""#)
        );
    }

    #[test]
    fn graph_export_orders_annotations_after_area_and_before_primary_data() {
        let mut app = test_app_with_panel_type(PanelType::Graph);
        app.panels[0].spec_mut().options = PanelOptions::Graph(GraphOptions {
            draw_style: GraphDrawStyle::Line,
            show_points: GraphPointMode::Always,
            fill_opacity: Some(30),
            axis_placement: GraphAxisPlacement::Visible,
            line_interpolation: None,
            stacking: GraphStackingMode::Off,
        });
        app.annotations = crate::annotations::AnnotationState::from_events_for_test(vec![
            crate::annotations::test_event_at(app.time.view_end_ts() as f64, "deploy"),
        ]);

        let svg = render_svg(&app.view(), Rect::new(0, 0, 120, 50));
        let area = svg.find(r#"data-role="graph-area""#).unwrap();
        let annotation = svg.find(r#"data-role="annotation-marker""#).unwrap();
        let line = svg.find(r#"data-role="graph-line""#).unwrap();
        let point = svg.find(r#"data-role="graph-point""#).unwrap();

        assert!(area < annotation);
        assert!(annotation < line);
        assert!(annotation < point);
    }

    #[test]
    fn test_graph_export_renders_points_area_and_bars() {
        let mut points_app = test_app_with_panel_type(PanelType::Graph);
        points_app.panels[0].spec_mut().options = PanelOptions::Graph(GraphOptions {
            draw_style: GraphDrawStyle::Points,
            show_points: GraphPointMode::Auto,
            fill_opacity: None,
            axis_placement: GraphAxisPlacement::Visible,
            line_interpolation: None,
            stacking: GraphStackingMode::Off,
        });
        let points_svg = render_svg(&points_app.view(), Rect::new(0, 0, 120, 50));
        assert!(points_svg.contains(r#"data-role="graph-point""#));

        let mut area_app = test_app_with_panel_type(PanelType::Graph);
        area_app.panels[0].spec_mut().options = PanelOptions::Graph(GraphOptions {
            draw_style: GraphDrawStyle::Line,
            show_points: GraphPointMode::Never,
            fill_opacity: Some(30),
            axis_placement: GraphAxisPlacement::Visible,
            line_interpolation: None,
            stacking: GraphStackingMode::Off,
        });
        let area_svg = render_svg(&area_app.view(), Rect::new(0, 0, 120, 50));
        assert!(area_svg.contains(r#"data-role="graph-area""#));
        assert!(area_svg.contains("fill-opacity=\"0.30\""));

        let mut bars_app = test_app_with_panel_type(PanelType::Graph);
        bars_app.panels[0].spec_mut().options = PanelOptions::Graph(GraphOptions {
            draw_style: GraphDrawStyle::Bars,
            show_points: GraphPointMode::Auto,
            fill_opacity: None,
            axis_placement: GraphAxisPlacement::Visible,
            line_interpolation: None,
            stacking: GraphStackingMode::Off,
        });
        let bars_svg = render_svg(&bars_app.view(), Rect::new(0, 0, 120, 50));
        assert!(bars_svg.contains(r#"data-role="graph-bar""#));
    }

    #[test]
    fn test_graph_export_skips_non_finite_style_points() {
        let mut points_app = test_app_with_panel_type(PanelType::Graph);
        points_app.panels[0].spec_mut().options = PanelOptions::Graph(GraphOptions {
            draw_style: GraphDrawStyle::Points,
            show_points: GraphPointMode::Auto,
            fill_opacity: None,
            axis_placement: GraphAxisPlacement::Visible,
            line_interpolation: None,
            stacking: GraphStackingMode::Off,
        });
        let points_start = points_app.panels[0].data.series[0].points[0].0;
        points_app.panels[0].data.series[0].points = vec![
            (points_start, 0.0),
            (f64::NAN, 50.0),
            (points_start + 50.0, f64::NAN),
            (points_start + 100.0, 100.0),
        ];
        let points_svg = render_svg(&points_app.view(), Rect::new(0, 0, 120, 50));
        assert!(!points_svg.contains("NaN"));

        let mut area_app = test_app_with_panel_type(PanelType::Graph);
        area_app.panels[0].spec_mut().options = PanelOptions::Graph(GraphOptions {
            draw_style: GraphDrawStyle::Line,
            show_points: GraphPointMode::Never,
            fill_opacity: Some(30),
            axis_placement: GraphAxisPlacement::Visible,
            line_interpolation: None,
            stacking: GraphStackingMode::Off,
        });
        let area_start = area_app.panels[0].data.series[0].points[0].0;
        area_app.panels[0].data.series[0].points = vec![
            (area_start, 0.0),
            (f64::NAN, 50.0),
            (area_start + 50.0, f64::NAN),
            (area_start + 100.0, 100.0),
        ];
        let area_svg = render_svg(&area_app.view(), Rect::new(0, 0, 120, 50));
        assert!(!area_svg.contains("NaN"));

        let mut bars_app = test_app_with_panel_type(PanelType::Graph);
        bars_app.panels[0].spec_mut().options = PanelOptions::Graph(GraphOptions {
            draw_style: GraphDrawStyle::Bars,
            show_points: GraphPointMode::Auto,
            fill_opacity: None,
            axis_placement: GraphAxisPlacement::Visible,
            line_interpolation: None,
            stacking: GraphStackingMode::Off,
        });
        let bars_start = bars_app.panels[0].data.series[0].points[0].0;
        bars_app.panels[0].data.series[0].points = vec![
            (bars_start, 0.0),
            (f64::NAN, 50.0),
            (bars_start + 50.0, f64::NAN),
            (bars_start + 100.0, 100.0),
        ];
        let bars_svg = render_svg(&bars_app.view(), Rect::new(0, 0, 120, 50));
        assert!(!bars_svg.contains("NaN"));
    }

    #[test]
    fn test_non_graph_panel_exports_render_representative_svg() {
        let cases = [
            (PanelType::Stat, "usage &amp; total", "<path "),
            (PanelType::Gauge, "10%", "100.00"),
            (PanelType::BarGauge, "usage &amp; total", "10.00"),
            (PanelType::Table, "Series", "Value"),
            (PanelType::Heatmap, "#cc3333", "#33c8cc"),
        ];

        for (panel_type, first, second) in cases {
            let app = test_app_with_panel_type(panel_type);
            let svg = render_svg(&app.view(), Rect::new(0, 0, 100, 40));

            assert!(svg.contains("CPU &lt;main&gt;"));
            assert!(svg.contains(first), "{panel_type:?} missing {first}");
            assert!(svg.contains(second), "{panel_type:?} missing {second}");
            assert!(!svg.contains("No data"));
        }
    }

    #[test]
    fn imported_display_label_is_escaped_in_svg_without_changing_identity() {
        for panel_type in [
            PanelType::Graph,
            PanelType::Stat,
            PanelType::Gauge,
            PanelType::BarGauge,
            PanelType::Table,
            PanelType::Heatmap,
        ] {
            let mut app = test_app_with_panel_type(panel_type);
            app.panels[0].data.series[0].display_name = Some("Display & label".into());
            let original_name = app.panels[0].data.series[0].name.clone();
            let svg = render_svg(&app.view(), Rect::new(0, 0, 100, 40));
            assert!(svg.contains("Display &amp; label"), "{panel_type:?}: {svg}");
            assert!(!svg.contains(&original_name), "{panel_type:?}: {svg}");
            assert_eq!(app.panels[0].data.series[0].name, original_name);
        }

        let app = test_app_with_panel_type(PanelType::Graph);
        let svg = render_svg(&app.view(), Rect::new(0, 0, 100, 40));
        assert!(svg.contains("usage &amp; total"));
    }

    #[test]
    fn summary_panel_exports_use_reduced_scalar() {
        for panel_type in [PanelType::Stat, PanelType::Gauge, PanelType::BarGauge] {
            let mut app = test_app_with_panel_type(panel_type);
            app.panels[0].data.series[0].value = Some(4.0);
            app.panels[0].data.series[0].points = vec![(0.0, 1.0), (1.0, 3.0), (2.0, 8.0)];
            let svg = render_svg(&app.view(), Rect::new(0, 0, 100, 40));
            assert!(svg.contains("4.00"), "{panel_type:?}: {svg}");
            assert!(!svg.contains(">8.00<"), "{panel_type:?}: {svg}");
        }
    }

    #[test]
    fn test_export_uses_panel_display_format_for_stat_and_table_values() {
        let mut stat_app = test_app_with_panel_type(PanelType::Stat);
        stat_app.panels[0].spec_mut().display = crate::dashboard::panel::DisplayFormat {
            unit: Some("bytes".to_string()),
            decimals: Some(1),
            no_value: None,
            value_mappings: vec![],
        };
        stat_app.panels[0].data.series[0].value = Some(1536.0);

        let stat_svg = render_svg(&stat_app.view(), Rect::new(0, 0, 100, 40));
        assert!(stat_svg.contains("1.5KiB"));

        stat_app.panels[0].spec_mut().display.no_value = Some("n/a".to_string());
        stat_app.panels[0].data.series[0].value = None;
        let stat_no_value_svg = render_svg(&stat_app.view(), Rect::new(0, 0, 100, 40));
        assert!(stat_no_value_svg.contains("n/a"));

        let mut table_app = test_app_with_panel_type(PanelType::Table);
        table_app.panels[0].spec_mut().display = crate::dashboard::panel::DisplayFormat {
            unit: Some("percentunit".to_string()),
            decimals: Some(0),
            no_value: Some("n/a".to_string()),
            value_mappings: vec![],
        };
        table_app.panels[0].data.series[0].value = Some(0.42);
        table_app.panels[0].data.series.push(SeriesView {
            query_index: 0,
            name: "missing".to_string(),
            display_name: None,
            value: None,
            points: vec![],
        });

        let table_svg = render_svg(&table_app.view(), Rect::new(0, 0, 100, 40));
        assert!(table_svg.contains("42%"));
        assert!(table_svg.contains("n/a"));
    }

    #[test]
    fn test_export_uses_exact_value_mappings_for_panels_and_graph_legend() {
        for panel_type in [
            PanelType::Gauge,
            PanelType::BarGauge,
            PanelType::Table,
            PanelType::Stat,
            PanelType::Graph,
        ] {
            let mut app = test_app_with_panel_type(panel_type);
            app.panels[0].spec_mut().display.value_mappings =
                vec![crate::dashboard::panel::ValueMapping {
                    matcher: crate::dashboard::panel::MappingMatch::Range(1.0..=1.0),
                    text: "Healthy".to_string(),
                }];
            app.panels[0].data.series[0].value = Some(1.0);

            let svg = render_svg(&app.view(), Rect::new(0, 0, 100, 40));

            assert!(svg.contains("Healthy"), "{panel_type:?}: {svg}");
            assert_eq!(app.panels[0].data.series[0].value, Some(1.0));
        }
    }

    #[test]
    fn special_values_distinguish_null_nan_and_empty_panels() {
        let dashboard = crate::grafana::load_grafana_dashboard(std::path::Path::new(
            "tests/fixtures/grafana/special_values.json",
        ))
        .unwrap();
        let display = &dashboard.spec.panels[0].display;
        for kind in [
            PanelType::Stat,
            PanelType::Gauge,
            PanelType::BarGauge,
            PanelType::Table,
            PanelType::Graph,
        ] {
            for (value, expected) in [
                (None, "Offline"),
                (Some(f64::NAN), "Invalid"),
                (None, "No data"),
            ] {
                if expected == "No data" && !matches!(kind, PanelType::Stat | PanelType::Gauge) {
                    continue;
                }

                let mut app = test_app_with_panel_type(kind);
                app.panels[0].spec_mut().display = display.clone();
                if expected == "No data" {
                    app.panels[0].data.series.clear();
                } else {
                    app.panels[0].data.series[0].value = value;
                }
                let svg = render_svg(&app.view(), Rect::new(0, 0, 100, 40));
                assert!(svg.contains(expected), "{kind:?}: {expected}");
                assert!(
                    !svg.contains("NaN")
                        && !svg.contains("Zero")
                        && !svg.contains("Fallback")
                        && !svg.contains("(0%)")
                );
            }
        }
    }

    #[test]
    fn test_png_rasterization_writes_non_empty_file() {
        let (mut app, _session) = test_app(ExportOptions::default());
        app.annotations = crate::annotations::AnnotationState::from_events_for_test(vec![
            crate::annotations::test_event_at(app.time.view_end_ts() as f64, "deploy"),
        ]);
        let svg = render_svg(&app.view(), Rect::new(0, 0, 100, 40));
        assert!(svg.contains(r#"data-role="annotation-marker""#));
        let dir = test_export_dir("png");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("snapshot.png");

        write_png(&svg, &path).unwrap();

        assert!(fs::metadata(&path).unwrap().len() > 0);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn annotation_xml_controls_are_safe_for_svg_png_and_recording() {
        let dir = test_export_dir("annotation-xml");
        let export = ExportOptions {
            dir: dir.clone(),
            format: ExportFormat::Both,
            record_max_frames: 10,
        };
        let (mut app, mut session) = test_app(export);
        app.time.set_view_end_ts(100);
        app.time.set_range(std::time::Duration::from_secs(100));
        let mut event = crate::annotations::test_event_at(
            50.0,
            "deploy\t\n\r Ω😀\u{0}\u{1}\u{fffe}\u{ffff} complete",
        );
        event.tags = vec!["valid\u{10000}".to_string(), "bad\u{8}".to_string()];
        app.annotations = crate::annotations::AnnotationState::from_events_for_test(vec![event]);
        app.time.set_cursor(50.0);
        let viewport = Rect::new(0, 0, 120, 50);

        let svg = render_svg(&app.view(), viewport);
        assert!(!svg.chars().any(|character| {
            matches!(
                character,
                '\u{0}' | '\u{1}' | '\u{8}' | '\u{fffe}' | '\u{ffff}'
            )
        }));
        assert!(svg.contains("\t\n\r Ω😀"));
        assert!(svg.contains("valid\u{10000}"));
        assert!(svg.contains('�'));
        let options = resvg::usvg::Options::default();
        resvg::usvg::Tree::from_data(svg.as_bytes(), &options).unwrap();

        toggle_recording(&app.view(), &mut session, viewport).unwrap();
        assert_eq!(session.frame_count(), 1);
        assert_eq!(session.recording_frames()[0].files.len(), 2);
        assert!(
            fs::metadata(session.recording_dir().unwrap().join("frame-000001.svg"))
                .unwrap()
                .len()
                > 0
        );
        assert!(
            fs::metadata(session.recording_dir().unwrap().join("frame-000001.png"))
                .unwrap()
                .len()
                > 0
        );
        toggle_recording(&app.view(), &mut session, viewport).unwrap();

        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn test_recording_writes_manifest_and_skips_duplicates() {
        let dir = test_export_dir("recording");
        let export = ExportOptions {
            dir: dir.clone(),
            format: ExportFormat::Svg,
            record_max_frames: 10,
        };
        let (mut app, mut session) = test_app(export);
        let viewport = Rect::new(0, 0, 100, 40);

        toggle_recording(&app.view(), &mut session, viewport).unwrap();
        capture_recording_frame(&app.view(), &mut session, viewport).unwrap();
        assert_eq!(session.frame_count(), 1);

        app.panels[0].data.series[0].value = Some(42.0);
        app.panels[0].data.series[0]
            .points
            .push((chrono::Utc::now().timestamp() as f64, 42.0));
        capture_recording_frame(&app.view(), &mut session, viewport).unwrap();
        assert_eq!(session.frame_count(), 2);

        toggle_recording(&app.view(), &mut session, viewport).unwrap();

        let recording_dir = fs::read_dir(&dir).unwrap().next().unwrap().unwrap().path();
        let manifest = recording_dir.join("manifest.json");
        assert!(manifest.exists());
        let json: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(manifest).unwrap()).unwrap();
        assert_eq!(json["version"], 1);
        assert_eq!(json["format"], "svg");
        assert_eq!(json["changed_only"], true);
        assert_eq!(json["frame_count"], 2);
        assert_eq!(json["max_frames"], 10);
        assert_eq!(json["completed_reason"], "stopped");
        assert_eq!(json["viewport"]["width"], viewport.width);
        assert_eq!(json["viewport"]["height"], viewport.height);
        assert!(json["started_at"].as_str().unwrap().contains('T'));
        assert!(json["completed_at"].as_str().unwrap().contains('T'));
        assert_eq!(json["frames"].as_array().unwrap().len(), 2);
        assert_eq!(json["frames"][1]["index"], 2);
        assert!(
            json["frames"][1]["captured_at"]
                .as_str()
                .unwrap()
                .contains('T')
        );
        assert!(json["frames"][1]["elapsed_ms"].as_u64().is_some());
        assert_eq!(json["frames"][1]["files"][0], "frame-000002.svg");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn test_export_options_reject_zero_recording_frames() {
        let export = ExportOptions {
            record_max_frames: 0,
            ..ExportOptions::default()
        };

        let err = export.validate().unwrap_err();

        assert!(
            err.to_string().contains("record_max_frames"),
            "unexpected error: {err}"
        );
    }

    #[test]
    fn test_recording_frame_cap_prevents_extra_frames() {
        let dir = test_export_dir("recording-cap");
        let export = ExportOptions {
            dir: dir.clone(),
            format: ExportFormat::Svg,
            record_max_frames: 1,
        };
        let (mut app, mut session) = test_app(export);
        let viewport = Rect::new(0, 0, 100, 40);

        toggle_recording(&app.view(), &mut session, viewport).unwrap();
        app.panels[0].data.series[0].value = Some(42.0);
        app.panels[0].data.series[0]
            .points
            .push((chrono::Utc::now().timestamp() as f64, 42.0));
        capture_recording_frame(&app.view(), &mut session, viewport).unwrap();

        assert_eq!(session.frame_count(), 1);
        assert_eq!(session.recording_frames().len(), 1);
        let status = session.status().unwrap();
        assert!(status.contains("Recording capped at 1/1 frames"));
        assert!(status.contains(&dir.display().to_string()));
        assert!(status.contains("press Ctrl+E or q to save"));

        toggle_recording(&app.view(), &mut session, viewport).unwrap();

        let recording_dir = fs::read_dir(&dir).unwrap().next().unwrap().unwrap().path();
        let manifest = recording_dir.join("manifest.json");
        let json: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(manifest).unwrap()).unwrap();
        assert_eq!(json["frame_count"], 1);
        assert_eq!(json["max_frames"], 1);
        assert_eq!(json["completed_reason"], "capped");
        assert_eq!(json["frames"].as_array().unwrap().len(), 1);
        fs::remove_dir_all(dir).unwrap();
    }
}
