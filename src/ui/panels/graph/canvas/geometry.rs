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

//! Coordinate conversion between data values, plot cells, and braille cells.

#[derive(Debug, Clone, Copy)]
pub(crate) struct PlotBounds {
    pub(crate) left: u16,
    pub(crate) right: u16,
    pub(crate) top: u16,
    pub(crate) bottom: u16,
}

pub(crate) fn value_to_plot_x(value: f64, x_bounds: [f64; 2], plot: PlotBounds) -> Option<u16> {
    if value < x_bounds[0] || value > x_bounds[1] || x_bounds[1] <= x_bounds[0] {
        return None;
    }

    let width = plot.right.saturating_sub(plot.left).saturating_sub(1) as f64;
    let ratio = (value - x_bounds[0]) / (x_bounds[1] - x_bounds[0]);
    Some(plot.left.saturating_add((ratio * width).round() as u16))
}

pub(crate) fn value_to_plot_y(value: f64, y_bounds: [f64; 2], plot: PlotBounds) -> Option<u16> {
    if value <= y_bounds[0] || value >= y_bounds[1] || y_bounds[1] <= y_bounds[0] {
        return None;
    }

    let height = plot.bottom.saturating_sub(plot.top) as f64;
    let ratio = (value - y_bounds[0]) / (y_bounds[1] - y_bounds[0]);
    let y_offset = (ratio * height).round() as u16;
    Some(plot.bottom.saturating_sub(y_offset))
}

pub(crate) fn point_to_braille_cell(
    x: f64,
    y: f64,
    x_bounds: [f64; 2],
    y_bounds: [f64; 2],
    plot: PlotBounds,
) -> Option<(u16, u16)> {
    if !x.is_finite()
        || !y.is_finite()
        || !x_bounds[0].is_finite()
        || !x_bounds[1].is_finite()
        || !y_bounds[0].is_finite()
        || !y_bounds[1].is_finite()
        || x < x_bounds[0]
        || x > x_bounds[1]
        || y < y_bounds[0]
        || y > y_bounds[1]
        || x_bounds[1] <= x_bounds[0]
        || y_bounds[1] <= y_bounds[0]
        || plot.right <= plot.left
        || plot.bottom < plot.top
    {
        return None;
    }

    let plot_width = plot.right.saturating_sub(plot.left);
    let plot_height = plot.bottom.saturating_sub(plot.top).saturating_add(1);
    let x_resolution = f64::from(plot_width) * 2.0;
    let y_resolution = f64::from(plot_height) * 4.0;

    let braille_x =
        ((x - x_bounds[0]) * (x_resolution - 1.0) / (x_bounds[1] - x_bounds[0])).round() as u16;
    let braille_y =
        ((y_bounds[1] - y) * (y_resolution - 1.0) / (y_bounds[1] - y_bounds[0])).round() as u16;

    let cell_x = plot.left.saturating_add(braille_x / 2);
    let cell_y = plot.top.saturating_add(braille_y / 4);
    (cell_x < plot.right && cell_y <= plot.bottom).then_some((cell_x, cell_y))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_value_to_plot_y_matches_grid_row() {
        let plot = PlotBounds {
            left: 0,
            right: 20,
            top: 10,
            bottom: 20,
        };

        assert_eq!(value_to_plot_y(10.0, [0.0, 20.0], plot), Some(15));
        assert_eq!(value_to_plot_y(5.0, [0.0, 20.0], plot), Some(17));
        assert_eq!(value_to_plot_y(15.0, [0.0, 20.0], plot), Some(12));
        assert_eq!(value_to_plot_y(0.0, [0.0, 20.0], plot), None);
        assert_eq!(value_to_plot_y(20.0, [0.0, 20.0], plot), None);
    }

    #[test]
    fn test_value_to_plot_x_matches_grid_column() {
        let plot = PlotBounds {
            left: 10,
            right: 21,
            top: 0,
            bottom: 10,
        };

        assert_eq!(value_to_plot_x(5.0, [0.0, 10.0], plot), Some(15));
        assert_eq!(value_to_plot_x(0.0, [0.0, 10.0], plot), Some(10));
        assert_eq!(value_to_plot_x(10.0, [0.0, 10.0], plot), Some(20));
    }

    #[test]
    fn test_value_to_plot_x_includes_window_boundaries() {
        let plot = PlotBounds {
            left: 10,
            right: 21,
            top: 0,
            bottom: 5,
        };

        assert_eq!(value_to_plot_x(0.0, [0.0, 100.0], plot), Some(10));
        assert_eq!(value_to_plot_x(100.0, [0.0, 100.0], plot), Some(20));
        assert_eq!(value_to_plot_x(-1.0, [0.0, 100.0], plot), None);
        assert_eq!(value_to_plot_x(101.0, [0.0, 100.0], plot), None);
    }
}
