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

//! The controller and renderer each keep a private copy of the content-viewport
//! geometry so neither layer has to import the other for a pure calculation.
//! This parity test pins the two copies together from the layer that may see
//! both.

use ratatui::layout::Rect;

#[test]
fn runtime_and_ui_content_viewports_stay_in_parity() {
    for viewport in [
        Rect::new(0, 0, 100, 30),
        Rect::new(3, 7, 80, 24),
        Rect::new(0, 0, 40, 1),
        Rect::new(5, 5, 0, 0),
    ] {
        for has_tabs in [false, true] {
            assert_eq!(
                super::super::dashboard_viewport(viewport, has_tabs),
                crate::ui::dashboard_viewport(viewport, has_tabs),
                "viewport {viewport:?}, tabs {has_tabs}"
            );
        }
    }
}
