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

//! Time window, panning, and inspection cursor state.
//!
//! This module owns the numbers that describe what part of the time axis is
//! displayed and where the inspection cursor sits. It does not depend on the
//! application, the dashboard, or the UI: callers supply the step used to move
//! the cursor.

use std::time::Duration;

const MIN_RANGE: Duration = Duration::from_secs(10);
const MAX_RANGE: Duration = Duration::from_secs(7 * 24 * 3600);

#[derive(Debug, Clone)]
pub(crate) struct TimeState {
    range: Duration,
    time_offset: Duration,
    view_end_ts: i64,
    cursor_x: Option<f64>,
}

impl TimeState {
    pub(crate) fn new(range: Duration, view_end_ts: i64) -> Self {
        Self {
            range,
            time_offset: Duration::ZERO,
            view_end_ts,
            cursor_x: None,
        }
    }

    /// Displayed range width.
    pub(crate) fn range(&self) -> Duration {
        self.range
    }

    /// Offset of the displayed window from "now".
    pub(crate) fn time_offset(&self) -> Duration {
        self.time_offset
    }

    /// End timestamp used by the currently rendered data.
    pub(crate) fn view_end_ts(&self) -> i64 {
        self.view_end_ts
    }

    /// Inspection cursor position, when inspection is active.
    pub(crate) fn cursor_x(&self) -> Option<f64> {
        self.cursor_x
    }

    /// Replaces the rendered end timestamp after a refresh.
    pub(crate) fn set_view_end_ts(&mut self, end_ts: i64) {
        self.view_end_ts = end_ts;
    }

    /// Replaces the displayed range.
    #[cfg(test)]
    pub(crate) fn set_range(&mut self, range: Duration) {
        self.range = range;
    }

    /// Replaces the pan offset.
    #[cfg(test)]
    pub(crate) fn set_time_offset(&mut self, offset: Duration) {
        self.time_offset = offset;
    }

    /// Removes the inspection cursor.
    pub(crate) fn clear_cursor(&mut self) {
        self.cursor_x = None;
    }

    /// Places the inspection cursor at a timestamp derived from the window.
    pub(crate) fn set_cursor(&mut self, timestamp: f64) {
        self.cursor_x = Some(timestamp);
    }

    /// Zoom in: halve the time range.
    pub(crate) fn zoom_in(&mut self) {
        self.range /= 2;
        if self.range < MIN_RANGE {
            self.range = MIN_RANGE;
        }
    }

    /// Zoom out: double the time range.
    pub(crate) fn zoom_out(&mut self) {
        self.range *= 2;
        self.range = self.range.min(MAX_RANGE);
    }

    /// Pan left: shift the time window backward by a quarter of its range.
    pub(crate) fn pan_left(&mut self) {
        let shift = self.range / 4;
        self.time_offset = self.time_offset.saturating_add(shift);
    }

    /// Pan right: shift the time window forward toward "now".
    pub(crate) fn pan_right(&mut self) {
        let shift = self.range / 4;
        if self.time_offset > shift {
            self.time_offset = self.time_offset.saturating_sub(shift);
        } else {
            self.time_offset = Duration::ZERO;
        }
    }

    /// Reset to live mode.
    pub(crate) fn reset_live(&mut self) {
        self.time_offset = Duration::ZERO;
    }

    /// Whether the window ends at "now".
    pub(crate) fn is_live(&self) -> bool {
        self.time_offset.as_secs() == 0
    }

    /// Returns the displayed time window bounds.
    pub(crate) fn time_bounds(&self) -> (f64, f64) {
        let end_ts = self.view_end_ts as f64;
        (end_ts - self.range.as_secs_f64(), end_ts)
    }

    /// Moves the inspection cursor to the center of the displayed window.
    pub(crate) fn center_cursor(&mut self) {
        let (start_ts, end_ts) = self.time_bounds();
        let center = (start_ts + end_ts) / 2.0;
        self.set_cursor(center);
    }

    /// Move the inspection cursor by `direction` query steps, clamped to the
    /// displayed window. When no cursor exists, place it at the window center.
    pub(crate) fn move_cursor(&mut self, direction: i32, step: Duration) {
        let (start_ts, end_ts) = self.time_bounds();
        if let Some(current_x) = self.cursor_x {
            let new_x = current_x + (f64::from(direction) * step.as_secs_f64());
            self.cursor_x = Some(new_x.clamp(start_ts, end_ts));
        } else {
            self.center_cursor();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zoom_pan_and_reset_keep_bounds() {
        let mut time = TimeState::new(Duration::from_secs(100), 1_000);
        time.zoom_in();
        assert_eq!(time.range(), Duration::from_secs(50));
        time.zoom_out();
        assert_eq!(time.range(), Duration::from_secs(100));
        time.pan_left();
        assert_eq!(time.time_offset(), Duration::from_secs(25));
        time.pan_right();
        assert!(time.is_live());
        time.pan_left();
        time.reset_live();
        assert!(time.is_live());
    }

    #[test]
    fn cursor_moves_in_steps_and_stays_inside_window() {
        let mut time = TimeState::new(Duration::from_secs(100), 1_000);
        time.move_cursor(-1, Duration::from_secs(10));
        assert_eq!(time.cursor_x(), Some(950.0));
        time.move_cursor(-100, Duration::from_secs(10));
        assert_eq!(time.cursor_x(), Some(900.0));
        time.move_cursor(100, Duration::from_secs(10));
        assert_eq!(time.cursor_x(), Some(1_000.0));
    }
}
