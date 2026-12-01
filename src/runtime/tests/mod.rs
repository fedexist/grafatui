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

//! Cross-layer regression coverage. Runtime owns the tests that exercise more
//! than one layer: it may consume app state, UI rendering, export output and
//! Grafana fixtures without creating an upward edge in those layers.

mod cross_layer;
mod dynamic_cross_layer;
mod geometry_parity;
mod scroll_geometry;
mod state_workspace;
mod ui_view_contract;
