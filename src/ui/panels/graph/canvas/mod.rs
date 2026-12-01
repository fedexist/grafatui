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

//! Plot geometry and non-destructive composition facade for graph panels.

mod composite;
mod geometry;

pub(super) use composite::{
    is_blank_cell, merge_overlay_buffer, merge_overlay_buffer_preserving_data,
    overlay_cell_if_blank_or_weak_area_fill, text_range_is_blank,
};
pub(super) use geometry::{PlotBounds, point_to_braille_cell, value_to_plot_x, value_to_plot_y};
