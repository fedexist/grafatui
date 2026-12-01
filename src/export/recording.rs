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

//! Recording lifecycle: start, capture, cap, and finalize one dashboard's
//! frame sequence. Manifest schema and file naming live here.

use super::output::{timestamp_id, timestamp_rfc3339, write_atomic, write_outputs};
use super::svg;
use super::{ExportFormat, ExportSession};
use crate::app::DashboardView;
use anyhow::{Context, Result};
use ratatui::layout::Rect;
use serde::Serialize;
use std::fs;
use std::path::PathBuf;
use std::time::Instant;

#[derive(Debug)]
pub(crate) struct RecordingState {
    pub(crate) dir: PathBuf,
    pub(crate) frame_count: usize,
    pub(crate) max_frames: usize,
    pub(crate) last_svg: Option<String>,
    pub(crate) frames: Vec<RecordingFrame>,
    pub(crate) started_at: String,
    pub(crate) started_instant: Instant,
    pub(crate) viewport: RecordingViewport,
}

#[derive(Debug, Serialize)]
pub(crate) struct RecordingFrame {
    pub(crate) index: usize,
    pub(crate) captured_at: String,
    pub(crate) elapsed_ms: u128,
    pub(crate) files: Vec<String>,
}

#[derive(Debug, Serialize)]
pub(crate) struct RecordingViewport {
    width: u16,
    height: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum RecordingCompletionReason {
    Stopped,
    Quit,
    Capped,
}

#[derive(Debug, Serialize)]
struct RecordingManifest {
    version: u8,
    started_at: String,
    completed_at: String,
    format: ExportFormat,
    viewport: RecordingViewport,
    changed_only: bool,
    frame_count: usize,
    max_frames: usize,
    completed_reason: RecordingCompletionReason,
    frames: Vec<RecordingFrame>,
}
pub(crate) fn toggle_recording(
    view: &DashboardView<'_>,
    session: &mut ExportSession,
    viewport: Rect,
) -> Result<()> {
    if session.is_recording() {
        stop_recording(session, RecordingCompletionReason::Stopped)
    } else {
        start_recording(view, session, viewport)
    }
}

pub(crate) fn capture_recording_frame(
    view: &DashboardView<'_>,
    session: &mut ExportSession,
    viewport: Rect,
) -> Result<()> {
    let Some((frame_count, max_frames, dir, last_svg)) =
        session.recording.as_ref().map(|recording| {
            (
                recording.frame_count,
                recording.max_frames,
                recording.dir.clone(),
                recording.last_svg.clone(),
            )
        })
    else {
        return Ok(());
    };
    if frame_count >= max_frames {
        session.set_status(format!(
            "Recording capped at {frame_count}/{max_frames} frames in {}; press Ctrl+E or q to save",
            dir.display()
        ));
        return Ok(());
    }

    let svg = svg::render_svg_recording(view, viewport, true);
    if last_svg.as_deref() == Some(svg.as_str()) {
        return Ok(());
    }

    let frame_index = frame_count + 1;
    let stem = format!("frame-{frame_index:06}");
    let format = session.options.format;
    let paths = write_outputs(&svg, &dir, &stem, format)?;
    let captured_at = timestamp_rfc3339();
    let elapsed_ms = session.recording.as_ref().map_or(0, |recording| {
        recording.started_instant.elapsed().as_millis()
    });
    let files = paths
        .iter()
        .filter_map(|path| {
            path.file_name()
                .map(|name| name.to_string_lossy().to_string())
        })
        .collect::<Vec<_>>();

    if let Some(recording) = session.recording.as_mut() {
        recording.frame_count = frame_index;
        recording.last_svg = Some(svg);
        recording.frames.push(RecordingFrame {
            index: frame_index,
            captured_at,
            elapsed_ms,
            files,
        });
    }
    session.set_status(format!("Recording frame {frame_index}"));
    Ok(())
}

pub(crate) fn start_recording(
    view: &DashboardView<'_>,
    session: &mut ExportSession,
    viewport: Rect,
) -> Result<()> {
    let started_at = timestamp_rfc3339();
    let dir = session
        .options
        .dir
        .join(format!("grafatui-recording-{}", timestamp_id()));
    fs::create_dir_all(&dir)
        .with_context(|| format!("failed to create recording directory {}", dir.display()))?;
    let max_frames = session.options.record_max_frames;
    session.recording = Some(RecordingState {
        dir,
        frame_count: 0,
        max_frames,
        last_svg: None,
        frames: Vec::new(),
        started_at,
        started_instant: Instant::now(),
        viewport: RecordingViewport {
            width: viewport.width,
            height: viewport.height,
        },
    });
    session.set_status("Recording started");
    capture_recording_frame(view, session, viewport)
}

pub(crate) fn stop_recording(
    session: &mut ExportSession,
    reason: RecordingCompletionReason,
) -> Result<()> {
    let Some(recording) = session.recording.take() else {
        return Ok(());
    };

    let completed_reason = if recording.frame_count >= recording.max_frames {
        RecordingCompletionReason::Capped
    } else {
        reason
    };
    let format = session.options.format;
    let manifest = RecordingManifest {
        version: 1,
        started_at: recording.started_at,
        completed_at: timestamp_rfc3339(),
        format,
        viewport: recording.viewport,
        changed_only: true,
        frame_count: recording.frame_count,
        max_frames: recording.max_frames,
        completed_reason,
        frames: recording.frames,
    };
    let manifest_path = recording.dir.join("manifest.json");
    let json = serde_json::to_string_pretty(&manifest)?;
    write_atomic(&manifest_path, json.as_bytes())?;
    let capped = if completed_reason == RecordingCompletionReason::Capped {
        ", capped"
    } else {
        ""
    };
    session.set_status(format!(
        "Recording saved {} ({}/{} frames{capped})",
        recording.dir.display(),
        recording.frame_count,
        recording.max_frames
    ));
    Ok(())
}
