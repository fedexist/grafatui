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

//! Pure input translation: terminal events become commands and effects using
//! only an immutable [`InputContext`], never `&mut AppState`. Applying those
//! commands is the shared production path used by the event loop and tests.

use super::panel_scroll;
use super::{AnnotationRenderCache, Command, Effects, InputAction, InputContext, InputHit};
use crate::app::panel_scroll::BodyScrollAction;
use crate::app::variables::PickerAction;
use crate::app::{AppCommand, AppMode, AppState, DashboardView, SearchAcceptance};
use anyhow::Result;
use crossterm::event::{
    Event, KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use ratatui::layout::{Rect, Size};

/// Geometry and hit testing happen here, before any state is mutated.
pub(crate) fn context_from_view(
    view: &DashboardView<'_>,
    viewport: Rect,
    mouse: Option<MouseEvent>,
) -> InputContext {
    let selected = crate::app::view_selected_panel_id(view);
    let body_scroll_action = mouse.and_then(|mouse| {
        if view.mode != AppMode::Search
            && mouse.modifiers.is_empty()
            && matches!(
                mouse.kind,
                MouseEventKind::ScrollUp | MouseEventKind::ScrollDown
            )
            && crate::ui::panel_body_viewports(viewport, view)
                .into_iter()
                .any(|body| {
                    selected.as_ref() == Some(&body.id)
                        && body.metrics.capacity > 0
                        && body.metrics.max_local_offset() > 0
                        && body
                            .body_rect
                            .contains(ratatui::layout::Position::new(mouse.column, mouse.row))
                })
        {
            Some(if mouse.kind == MouseEventKind::ScrollUp {
                BodyScrollAction::Up
            } else {
                BodyScrollAction::Down
            })
        } else {
            None
        }
    });
    let hit = mouse.and_then(|mouse| {
        if !matches!(
            mouse.kind,
            MouseEventKind::Down(MouseButton::Left) | MouseEventKind::Drag(MouseButton::Left)
        ) {
            return None;
        }
        let item = crate::ui::hit_test(view, viewport, mouse.column, mouse.row)?;
        let position = ratatui::layout::Position {
            x: mouse.column,
            y: mouse.row,
        };
        let tab_target = if view.mode == AppMode::Normal
            && matches!(mouse.kind, MouseEventKind::Down(MouseButton::Left))
            && let crate::ui::DashboardRectKind::Tabs { group_id, depth } = item.kind
        {
            view.layout.tabs(group_id).and_then(|group| {
                let titles = group
                    .tabs
                    .iter()
                    .map(|tab| tab.title.clone())
                    .collect::<Vec<_>>();
                let geometry = crate::ui::tab_bar_geometry(item.rect, &titles, group.active, depth);
                crate::ui::tab_at(&geometry, position).map(|index| (group_id, index))
            })
        } else {
            None
        };
        let disclosure = matches!(mouse.kind, MouseEventKind::Down(MouseButton::Left))
            && item
                .disclosure_rect
                .is_some_and(|rect| rect.contains(position));
        Some(InputHit {
            id: item.id,
            disclosure,
            tab_target,
            in_fullscreen_chart: matches!(
                view.mode,
                AppMode::Fullscreen | AppMode::FullscreenInspect
            ),
        })
    });
    let cursor_timestamp = hit.as_ref().and_then(|hit| {
        if !hit.in_fullscreen_chart {
            return None;
        }
        let mouse = mouse?;
        let item = crate::ui::hit_test(view, viewport, mouse.column, mouse.row)?;
        let chart_width = item.rect.width.saturating_sub(2) as f64;
        if chart_width <= 0.0 {
            return None;
        }
        let relative_x = (mouse.column.saturating_sub(item.rect.x + 1)) as f64;
        let fraction = (relative_x / chart_width).clamp(0.0, 1.0);
        let (start_ts, _) = crate::app::view_time_bounds(view);
        Some(start_ts + fraction * view.time.range().as_secs_f64())
    });
    InputContext {
        viewport,
        mode: view.mode,
        annotation_modal_open: view.annotation_modal.is_some(),
        has_selected_panel: selected.is_some(),
        selected_tab_group: view.navigation.selected_tab_group_id().is_some(),
        body_scroll_action,
        cursor_timestamp,
        hit,
    }
}

/// Pure translation: every input precedence rule is decided here before any
/// command is applied.
pub(crate) fn translate(event: Event, context: &InputContext) -> (Command, Effects) {
    let mut effects = Effects {
        redraw: true,
        ..Effects::default()
    };
    let command = match event {
        Event::Key(key) => translate_key(key, context, &mut effects),
        Event::Mouse(_) if context.mode == AppMode::Variables => Command::Noop,
        Event::Mouse(mouse) => translate_mouse(mouse, context, &mut effects),
        Event::Resize(width, height) => Command::Resize(Rect::new(0, 0, width, height)),
        _ => Command::Noop,
    };
    (command, effects)
}

fn translate_key(key: KeyEvent, context: &InputContext, effects: &mut Effects) -> Command {
    // Raw mode delivers Ctrl+C as a key rather than SIGINT.
    if key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL) {
        effects.quit = true;
        return Command::Noop;
    }
    if context.mode == AppMode::Variables {
        let action = match key.code {
            KeyCode::Esc => PickerAction::Cancel,
            KeyCode::Enter => PickerAction::Apply,
            KeyCode::Up => PickerAction::Move(-1),
            KeyCode::Down => PickerAction::Move(1),
            KeyCode::Left => PickerAction::Switch(-1),
            KeyCode::Right => PickerAction::Switch(1),
            KeyCode::Char(' ') => PickerAction::Toggle,
            KeyCode::Backspace => PickerAction::Backspace,
            KeyCode::Char(c) if !key.modifiers.contains(KeyModifiers::CONTROL) => {
                PickerAction::Filter(c)
            }
            _ => return Command::Noop,
        };
        return Command::App(AppCommand::Picker(action));
    }
    if key.code == KeyCode::Char('e') && key.modifiers.contains(KeyModifiers::CONTROL) {
        effects.toggle_recording = true;
        return Command::Noop;
    }
    if key.code == KeyCode::Char('e') && key.modifiers.is_empty() && context.mode != AppMode::Search
    {
        effects.export_current = true;
        return Command::Noop;
    }
    if context.annotation_modal_open {
        return Command::AnnotationModalKey(key, context.viewport);
    }
    if key.code == KeyCode::Char('t') && key.modifiers.is_empty() && context.mode != AppMode::Search
    {
        return Command::OpenTagFilterModal;
    }
    if key.code == KeyCode::Char('a') && key.modifiers.is_empty() && context.mode != AppMode::Search
    {
        return Command::App(AppCommand::ToggleAnnotationVisibility);
    }
    if context.mode != AppMode::Search && key.modifiers == KeyModifiers::CONTROL {
        let action = match key.code {
            KeyCode::Up => Some(BodyScrollAction::Up),
            KeyCode::Down => Some(BodyScrollAction::Down),
            KeyCode::PageUp => Some(BodyScrollAction::PageUp),
            KeyCode::PageDown => Some(BodyScrollAction::PageDown),
            KeyCode::Home => Some(BodyScrollAction::Home),
            KeyCode::End => Some(BodyScrollAction::End),
            _ => None,
        };
        if let Some(action) = action {
            return Command::ScrollSelectedBody(context.viewport, action);
        }
    }
    match context.mode {
        AppMode::Variables => Command::Noop,
        AppMode::Search => translate_search_key(key, context.viewport),
        AppMode::Inspect => translate_inspect_key(key, effects),
        AppMode::Fullscreen => translate_fullscreen_key(key, effects),
        AppMode::FullscreenInspect => translate_fullscreen_inspect_key(key, effects),
        AppMode::Normal => translate_normal_key(key, context, effects),
    }
}

fn translate_search_key(key: KeyEvent, viewport: Rect) -> Command {
    match key.code {
        KeyCode::Esc => Command::Sequence(vec![
            Command::App(AppCommand::SetMode(AppMode::Normal)),
            Command::App(AppCommand::SearchCancel),
        ]),
        KeyCode::Enter => Command::AcceptSearch(viewport),
        KeyCode::Backspace => Command::App(AppCommand::SearchBackspace),
        KeyCode::Char(c) => Command::App(AppCommand::SearchEdit(c)),
        _ => Command::Noop,
    }
}

fn translate_inspect_key(key: KeyEvent, effects: &mut Effects) -> Command {
    match key.code {
        KeyCode::Enter => Command::OpenRenderedAnnotationCluster,
        KeyCode::Esc | KeyCode::Char('v') => Command::Sequence(vec![
            Command::App(AppCommand::SetMode(AppMode::Normal)),
            Command::App(AppCommand::ClearCursor),
        ]),
        KeyCode::Left => Command::MoveCursor(-1),
        KeyCode::Right => Command::MoveCursor(1),
        KeyCode::Char('q') => {
            effects.quit = true;
            Command::Noop
        }
        _ => Command::Noop,
    }
}

fn translate_fullscreen_key(key: KeyEvent, effects: &mut Effects) -> Command {
    match key.code {
        KeyCode::Esc | KeyCode::Char('f') | KeyCode::Enter => {
            Command::App(AppCommand::SetMode(AppMode::Normal))
        }
        KeyCode::Char('v') => Command::SetModeAndCenterCursor(AppMode::FullscreenInspect),
        KeyCode::PageUp => Command::SelectPreviousPanel,
        KeyCode::PageDown => Command::SelectNextPanel,
        _ => translate_shared_key(key, effects),
    }
}

fn translate_fullscreen_inspect_key(key: KeyEvent, effects: &mut Effects) -> Command {
    match key.code {
        KeyCode::Enter => Command::OpenRenderedAnnotationCluster,
        KeyCode::Esc | KeyCode::Char('v') => Command::Sequence(vec![
            Command::App(AppCommand::SetMode(AppMode::Fullscreen)),
            Command::App(AppCommand::ClearCursor),
        ]),
        KeyCode::Char('g') => Command::App(AppCommand::ToggleAutogrid),
        KeyCode::Left => Command::MoveCursor(-1),
        KeyCode::Right => Command::MoveCursor(1),
        KeyCode::Char('q') => {
            effects.quit = true;
            Command::Noop
        }
        _ => Command::Noop,
    }
}

fn translate_normal_key(key: KeyEvent, context: &InputContext, effects: &mut Effects) -> Command {
    let command = match key.code {
        KeyCode::Char('f') if context.has_selected_panel => {
            Command::App(AppCommand::SetMode(AppMode::Fullscreen))
        }
        KeyCode::Char('v') if context.has_selected_panel => {
            Command::SetModeAndCenterCursor(AppMode::Inspect)
        }
        KeyCode::Up | KeyCode::Char('k') => Command::SelectPreviousItem(context.viewport),
        KeyCode::Down | KeyCode::Char('j') => Command::SelectNextItem(context.viewport),
        KeyCode::Enter | KeyCode::Char(' ') if key.modifiers.is_empty() => {
            if context.selected_tab_group {
                Command::Sequence(vec![
                    Command::EnterSelectedTab,
                    Command::EnsureSelectedVisible(context.viewport),
                ])
            } else {
                Command::Sequence(vec![
                    Command::ToggleSelectedRow,
                    Command::EnsureSelectedVisible(context.viewport),
                ])
            }
        }
        KeyCode::Left if key.modifiers.is_empty() => {
            if context.selected_tab_group {
                Command::Sequence(vec![
                    Command::MoveSelectedTab(-1),
                    Command::EnsureSelectedVisible(context.viewport),
                ])
            } else {
                Command::Sequence(vec![
                    Command::CollapseSelectedRow(true),
                    Command::EnsureSelectedVisible(context.viewport),
                ])
            }
        }
        KeyCode::Right if key.modifiers.is_empty() => {
            if context.selected_tab_group {
                Command::Sequence(vec![
                    Command::MoveSelectedTab(1),
                    Command::EnsureSelectedVisible(context.viewport),
                ])
            } else {
                Command::Sequence(vec![
                    Command::CollapseSelectedRow(false),
                    Command::EnsureSelectedVisible(context.viewport),
                ])
            }
        }
        KeyCode::PageUp => Command::App(AppCommand::AdjustDocumentScroll(-10)),
        KeyCode::PageDown => Command::App(AppCommand::AdjustDocumentScroll(10)),
        KeyCode::Char(c) if c.is_ascii_digit() => Command::ToggleSeries(c),
        KeyCode::Home => Command::App(AppCommand::SetDocumentScroll(0)),
        KeyCode::End => Command::App(AppCommand::SetDocumentScroll(usize::MAX)),
        KeyCode::Char('?') => Command::App(AppCommand::ToggleDebugBar),
        KeyCode::Char('V') => Command::App(AppCommand::Picker(PickerAction::Open)),
        KeyCode::Char('/') => Command::Sequence(vec![
            Command::App(AppCommand::SetMode(AppMode::Search)),
            Command::App(AppCommand::SearchOpen),
        ]),
        _ => translate_shared_key(key, effects),
    };
    Command::Sequence(vec![
        command,
        Command::ClampDocumentScroll(context.viewport),
    ])
}

fn translate_shared_key(key: KeyEvent, effects: &mut Effects) -> Command {
    match key.code {
        KeyCode::Char('q') => {
            effects.quit = true;
            Command::Noop
        }
        KeyCode::Char('r') | KeyCode::Char('R') => {
            effects.refresh = true;
            Command::Noop
        }
        KeyCode::Char('+') => refresh_command(Command::ZoomOut, effects),
        KeyCode::Char('-') => refresh_command(Command::ZoomIn, effects),
        KeyCode::Char('[') if key.modifiers.contains(KeyModifiers::SHIFT) => {
            refresh_command(Command::PanLeft, effects)
        }
        KeyCode::Left if key.modifiers.contains(KeyModifiers::SHIFT) => {
            refresh_command(Command::PanLeft, effects)
        }
        KeyCode::Char(']') if key.modifiers.contains(KeyModifiers::SHIFT) => {
            refresh_command(Command::PanRight, effects)
        }
        KeyCode::Right if key.modifiers.contains(KeyModifiers::SHIFT) => {
            refresh_command(Command::PanRight, effects)
        }
        KeyCode::Char('0') => refresh_command(Command::ResetToLive, effects),
        KeyCode::Char('y') => Command::ToggleYAxisMode,
        KeyCode::Char('g') => Command::App(AppCommand::ToggleAutogrid),
        _ => Command::Noop,
    }
}

fn refresh_command(command: Command, effects: &mut Effects) -> Command {
    effects.refresh = true;
    command
}

fn translate_mouse(mouse: MouseEvent, context: &InputContext, _effects: &mut Effects) -> Command {
    if context.annotation_modal_open {
        return Command::Noop;
    }
    if let Some(action) = context.body_scroll_action {
        return Command::ScrollSelectedBody(context.viewport, action);
    }
    match mouse.kind {
        MouseEventKind::Down(MouseButton::Left) | MouseEventKind::Drag(MouseButton::Left) => {
            let Some(hit) = &context.hit else {
                return Command::Noop;
            };
            let mut commands = vec![Command::App(AppCommand::SelectItem(Some(hit.id.clone())))];
            if hit.disclosure {
                commands.push(Command::ToggleSelectedRow);
                commands.push(Command::EnsureSelectedVisible(context.viewport));
            }
            if let Some((group_id, index)) = hit.tab_target {
                commands.push(Command::ActivateTab(group_id, index));
                commands.push(Command::EnsureSelectedVisible(context.viewport));
            }
            if hit.in_fullscreen_chart {
                commands.push(Command::App(AppCommand::SetMode(
                    AppMode::FullscreenInspect,
                )));
                if let Some(timestamp) = context.cursor_timestamp {
                    commands.push(Command::SetCursor(timestamp));
                }
            }
            Command::Sequence(commands)
        }
        MouseEventKind::ScrollDown => Command::Sequence(vec![
            Command::App(AppCommand::AdjustDocumentScroll(1)),
            Command::ClampDocumentScroll(context.viewport),
        ]),
        MouseEventKind::ScrollUp => Command::Sequence(vec![
            Command::App(AppCommand::AdjustDocumentScroll(-1)),
            Command::ClampDocumentScroll(context.viewport),
        ]),
        _ => Command::Noop,
    }
}

/// Applies one command to the active dashboard. All writes go through
/// `AppState::dispatch`, its command methods, or the runtime scroll path.
pub(crate) async fn apply_command(
    command: Command,
    app: &mut AppState,
    cache: &AnnotationRenderCache,
) -> Result<Option<Vec<usize>>> {
    match command {
        Command::Noop => Ok(None),
        Command::App(command) => {
            let _ = app.dispatch(command);
            Ok(None)
        }
        Command::Sequence(commands) => {
            let mut activation = None;
            for command in commands {
                if let Some(indices) = Box::pin(apply_command(command, app, cache)).await? {
                    activation = Some(indices);
                }
            }
            Ok(activation)
        }
        Command::AnnotationModalKey(key, viewport) => {
            let size = Size::new(viewport.right(), viewport.bottom());
            app.annotation_modal_key(key, crate::ui::annotation_cluster_page_size(size));
            Ok(None)
        }
        Command::OpenTagFilterModal => {
            app.open_tag_filter_modal();
            Ok(None)
        }
        Command::AcceptSearch(viewport) => {
            if let Some(item) = app.accept_search() {
                let _ = app.dispatch(AppCommand::SelectItem(Some(item.id)));
                let mode = match item.acceptance {
                    SearchAcceptance::Normal => AppMode::Normal,
                    SearchAcceptance::Fullscreen => AppMode::Fullscreen,
                };
                let _ = app.dispatch(AppCommand::SetMode(mode));
                if mode == AppMode::Normal {
                    panel_scroll::scroll_selected_into_view(viewport, app);
                }
            }
            Ok(None)
        }
        Command::ToggleSelectedRow => Ok(app.toggle_selected_row().await?),
        Command::CollapseSelectedRow(collapsed) => {
            Ok(app.set_selected_row_collapsed(collapsed).await?)
        }
        Command::MoveSelectedTab(direction) => Ok(app.move_selected_tab(direction).await?),
        Command::ActivateTab(group_id, index) => Ok(app.activate_tab(group_id, index).await?),
        Command::EnterSelectedTab => {
            app.enter_selected_tab();
            Ok(None)
        }
        Command::SelectNextItem(viewport) => {
            app.select_next_item();
            panel_scroll::scroll_selected_into_view(viewport, app);
            Ok(None)
        }
        Command::SelectPreviousItem(viewport) => {
            app.select_previous_item();
            panel_scroll::scroll_selected_into_view(viewport, app);
            Ok(None)
        }
        Command::SelectNextPanel => {
            app.select_next_panel();
            Ok(None)
        }
        Command::SelectPreviousPanel => {
            app.select_previous_panel();
            Ok(None)
        }
        Command::EnsureSelectedVisible(viewport) => {
            panel_scroll::scroll_selected_into_view(viewport, app);
            Ok(None)
        }
        Command::ClampDocumentScroll(viewport) => {
            panel_scroll::clamp_dashboard_scroll(viewport, app);
            Ok(None)
        }
        Command::ScrollSelectedBody(viewport, action) => {
            panel_scroll::scroll_selected_body(viewport, app, action);
            Ok(None)
        }
        Command::Resize(viewport) => {
            panel_scroll::scroll_selected_into_view(viewport, app);
            Ok(None)
        }
        Command::OpenRenderedAnnotationCluster => {
            if let Some(events) = cache.selected_annotation_cluster.clone() {
                app.open_annotation_cluster(events);
            }
            Ok(None)
        }
        Command::ToggleSeries(character) => {
            toggle_series_visibility(app, character);
            Ok(None)
        }
        Command::ToggleYAxisMode => {
            if let Some(panel) = app
                .selected_panel_id()
                .as_ref()
                .and_then(|id| app.panel_mut(id))
            {
                panel.toggle_y_axis_mode();
            }
            Ok(None)
        }
        Command::ZoomIn => {
            app.zoom_in();
            Ok(None)
        }
        Command::ZoomOut => {
            app.zoom_out();
            Ok(None)
        }
        Command::PanLeft => {
            app.pan_left();
            Ok(None)
        }
        Command::PanRight => {
            app.pan_right();
            Ok(None)
        }
        Command::ResetToLive => {
            app.reset_to_live();
            Ok(None)
        }
        Command::MoveCursor(direction) => {
            app.move_cursor(direction);
            Ok(None)
        }
        Command::SetModeAndCenterCursor(mode) => {
            let _ = app.dispatch(AppCommand::SetMode(mode));
            app.center_cursor();
            Ok(None)
        }
        Command::SetCursor(timestamp) => {
            let _ = app.dispatch(AppCommand::SetCursor(timestamp));
            Ok(None)
        }
    }
}

fn toggle_series_visibility(app: &mut AppState, c: char) {
    let Some(digit) = c.to_digit(10) else {
        return;
    };
    let Some(panel) = app
        .selected_panel_id()
        .as_ref()
        .and_then(|id| app.panel_mut(id))
    else {
        return;
    };
    if digit == 0 {
        panel.view.show_all_series();
    } else {
        let idx = (digit - 1) as usize;
        if let Some(series) = panel.data.series.get(idx) {
            let visible = panel.view.series_visible(series);
            panel
                .view
                .set_series_visible(series.query_index, &series.name, !visible);
        }
    }
}

/// Single-dashboard input path used by the input tests.
#[cfg(test)]
pub(crate) async fn handle_event(
    event: Event,
    viewport: Rect,
    app: &mut AppState,
) -> Result<InputAction> {
    handle_event_with_cache(event, viewport, app, &AnnotationRenderCache::default()).await
}

/// Workspace input path: the runtime render cache supplies the cluster an
/// inspect-mode `Enter` opens, without storing it in the dashboard.
pub(crate) async fn handle_event_with_cache(
    event: Event,
    viewport: Rect,
    app: &mut AppState,
    cache: &AnnotationRenderCache,
) -> Result<InputAction> {
    let viewport = match &event {
        Event::Resize(width, height) => Rect::new(0, 0, *width, *height),
        _ => viewport,
    };
    let mouse = match event {
        Event::Mouse(mouse) => Some(mouse),
        _ => None,
    };
    let context = context_from_view(&app.view(), viewport, mouse);
    let (command, mut effects) = translate(event, &context);
    let applying = matches!(
        command,
        Command::App(AppCommand::Picker(PickerAction::Apply))
    );
    if let Some(indices) = Box::pin(apply_command(command, app, cache)).await? {
        effects.activate = Some(indices);
    }
    // Only a committed selection closes the picker on Enter. An empty
    // filter result or a stale option must not supersede a running refresh.
    if applying && app.view().mode == AppMode::Normal {
        effects.refresh = true;
    }
    Ok(effects.action())
}

#[cfg(test)]
pub(crate) async fn handle_key(
    key: KeyEvent,
    terminal_size: Size,
    app: &mut AppState,
) -> Result<InputAction> {
    handle_event(
        Event::Key(key),
        Rect::new(0, 0, terminal_size.width, terminal_size.height),
        app,
    )
    .await
}

#[cfg(test)]
pub(crate) async fn handle_key_with_cache(
    key: KeyEvent,
    terminal_size: Size,
    app: &mut AppState,
    cache: &AnnotationRenderCache,
) -> Result<InputAction> {
    handle_event_with_cache(
        Event::Key(key),
        Rect::new(0, 0, terminal_size.width, terminal_size.height),
        app,
        cache,
    )
    .await
}

#[cfg(test)]
pub(crate) async fn handle_mouse(
    mouse: MouseEvent,
    terminal_size: Size,
    app: &mut AppState,
) -> Result<InputAction> {
    handle_event(
        Event::Mouse(mouse),
        Rect::new(0, 0, terminal_size.width, terminal_size.height),
        app,
    )
    .await
}

#[cfg(test)]
mod tests {
    mod autogrid;
    use super::*;
    use crate::app::Theme;
    use crate::app::{PanelRuntime, SeriesView, YAxisMode};
    use crate::dashboard::panel::PanelType;
    use crate::dashboard::{
        DashboardItemId, DashboardLayout, DashboardLayoutItem, DashboardRow, DashboardTab,
        DashboardTabs, RowId, TabGroupId,
    };
    use crate::prom;
    use crate::ui;
    use std::time::Duration;

    fn translation_context() -> InputContext {
        InputContext {
            viewport: Rect::new(0, 0, 100, 40),
            mode: AppMode::Normal,
            annotation_modal_open: false,
            has_selected_panel: true,
            selected_tab_group: false,
            body_scroll_action: None,
            cursor_timestamp: None,
            hit: None,
        }
    }

    #[test]
    fn input_returns_commands_without_mutating_app_state() {
        let context = translation_context();
        let (_, effects) = translate(
            Event::Key(KeyEvent::new(KeyCode::Char('q'), KeyModifiers::NONE)),
            &context,
        );
        assert!(effects.quit);

        let (command, effects) = translate(
            Event::Key(KeyEvent::new(KeyCode::Char('e'), KeyModifiers::NONE)),
            &context,
        );
        assert!(effects.export_current);
        assert!(matches!(command, Command::Noop));
    }

    #[test]
    fn input_preserves_search_and_modal_precedence() {
        let mut context = translation_context();
        context.mode = AppMode::Search;
        let (command, effects) = translate(
            Event::Key(KeyEvent::new(KeyCode::Char('e'), KeyModifiers::NONE)),
            &context,
        );
        assert!(!effects.export_current);
        assert!(matches!(command, Command::App(AppCommand::SearchEdit('e'))));

        context.mode = AppMode::Normal;
        context.annotation_modal_open = true;
        let (command, effects) = translate(
            Event::Key(KeyEvent::new(KeyCode::Char('j'), KeyModifiers::NONE)),
            &context,
        );
        assert!(!effects.export_current);
        assert!(matches!(command, Command::AnnotationModalKey(_, _)));
    }

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    fn ctrl_key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::CONTROL)
    }

    fn shift_key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::SHIFT)
    }

    fn size() -> Size {
        Size::new(100, 40)
    }

    fn test_app() -> AppState {
        AppState::new_test(
            prom::PromClient::new("http://localhost:9090".to_string()),
            Duration::from_secs(3600),
            Duration::from_secs(60),
            Duration::from_millis(1000),
            "Test".to_string(),
            vec![test_panel("CPU"), test_panel("Memory")],
            0,
            Theme::default(),
            "dashed".to_string(),
        )
    }

    fn test_panel(title: &str) -> PanelRuntime {
        let mut panel = crate::app::test_runtime(title);
        panel.data.series = vec![
            SeriesView {
                query_index: 0,
                name: "a".to_string(),
                display_name: None,
                value: Some(1.0),
                points: vec![],
            },
            SeriesView {
                query_index: 0,
                name: "b".to_string(),
                display_name: None,
                value: Some(2.0),
                points: vec![],
            },
        ];
        panel
    }

    fn row_selected_app() -> AppState {
        let mut app = test_app();
        app.apply_layout(DashboardLayout::new(vec![DashboardLayoutItem::Row(
            DashboardRow::new(
                RowId(0),
                "Row",
                false,
                false,
                vec![DashboardLayoutItem::panel(0), DashboardLayoutItem::panel(1)],
            ),
        )]));
        assert_eq!(
            app.navigation.selected_item(),
            Some(DashboardItemId::Row(RowId(0)))
        );
        app
    }

    #[tokio::test]
    async fn panel_only_normal_actions_no_op_when_a_row_is_selected() {
        for code in [
            KeyCode::Char('f'),
            KeyCode::Char('v'),
            KeyCode::Char('y'),
            KeyCode::Char('0'),
            KeyCode::Char('1'),
        ] {
            let mut app = row_selected_app();
            let series_visibility = app.panels[0].series_visibility();

            handle_key(key(code), size(), &mut app).await.unwrap();

            assert_eq!(app.mode, AppMode::Normal, "key {code:?} changed mode");
            assert_eq!(app.time.cursor_x(), None, "key {code:?} created a cursor");
            assert_eq!(
                app.panels[0].view.y_axis_mode,
                YAxisMode::Auto,
                "key {code:?} changed y axis"
            );
            assert_eq!(
                app.panels[0].series_visibility(),
                series_visibility,
                "key {code:?} changed series visibility"
            );
        }
    }

    #[tokio::test]
    async fn row_keys_toggle_collapse_and_preserve_shift_time_panning() {
        let mut app = row_selected_app();

        handle_key(key(KeyCode::Enter), size(), &mut app)
            .await
            .unwrap();
        assert!(app.layout.row(RowId(0)).unwrap().collapsed);
        assert_eq!(
            app.navigation.selected_item(),
            Some(DashboardItemId::Row(RowId(0)))
        );

        handle_key(key(KeyCode::Char(' ')), size(), &mut app)
            .await
            .unwrap();
        assert!(!app.layout.row(RowId(0)).unwrap().collapsed);

        handle_key(key(KeyCode::Left), size(), &mut app)
            .await
            .unwrap();
        assert!(app.layout.row(RowId(0)).unwrap().collapsed);

        handle_key(key(KeyCode::Right), size(), &mut app)
            .await
            .unwrap();
        assert!(!app.layout.row(RowId(0)).unwrap().collapsed);

        handle_key(shift_key(KeyCode::Left), size(), &mut app)
            .await
            .unwrap();
        assert_eq!(app.time.time_offset(), app.time.range() / 4);
        assert!(!app.layout.row(RowId(0)).unwrap().collapsed);

        handle_key(shift_key(KeyCode::Right), size(), &mut app)
            .await
            .unwrap();
        assert_eq!(app.time.time_offset(), Duration::ZERO);
        assert!(!app.layout.row(RowId(0)).unwrap().collapsed);
    }

    #[tokio::test]
    async fn tabs_keyboard_switch_keeps_bar_focus_and_enter_opens_content() {
        let mut app = test_app();
        let id = TabGroupId(0);
        app.apply_layout(DashboardLayout::new(vec![DashboardLayoutItem::Tabs(
            DashboardTabs::new(
                id,
                vec![
                    DashboardTab {
                        title: "CPU".into(),
                        children: vec![DashboardLayoutItem::panel(0)],
                    },
                    DashboardTab {
                        title: "Memory".into(),
                        children: vec![DashboardLayoutItem::panel(1)],
                    },
                ],
            ),
        )]));

        handle_key(key(KeyCode::Right), size(), &mut app)
            .await
            .unwrap();
        assert_eq!(app.layout.tabs(id).unwrap().active, Some(1));
        assert_eq!(
            app.navigation.selected_item(),
            Some(DashboardItemId::Tabs(id))
        );
        assert_eq!(app.visible_panel_indices(), vec![1]);

        handle_key(key(KeyCode::Enter), size(), &mut app)
            .await
            .unwrap();
        assert_eq!(
            app.navigation.selected_item(),
            Some(DashboardItemId::panel(1))
        );
    }

    #[tokio::test]
    async fn tab_label_click_activates_but_drag_only_focuses() {
        let mut app = test_app();
        let id = TabGroupId(0);
        app.apply_layout(DashboardLayout::new(vec![DashboardLayoutItem::Tabs(
            DashboardTabs::new(
                id,
                vec![
                    DashboardTab {
                        title: "CPU".into(),
                        children: vec![DashboardLayoutItem::panel(0)],
                    },
                    DashboardTab {
                        title: "Memory".into(),
                        children: vec![DashboardLayoutItem::panel(1)],
                    },
                ],
            ),
        )]));
        let area = Rect::new(0, 0, size().width, size().height);
        let bar = ui::visible_dashboard_rects(area, &app.view())
            .into_iter()
            .find(|item| item.id == DashboardItemId::Tabs(id))
            .unwrap();
        let geometry = ui::tab_bar_geometry(bar.rect, &["CPU".into(), "Memory".into()], Some(0), 0);
        let memory = geometry
            .segments
            .iter()
            .find(|segment| segment.activate == Some(1))
            .unwrap()
            .rect;

        handle_mouse(
            MouseEvent {
                kind: MouseEventKind::Down(MouseButton::Left),
                column: memory.x,
                row: memory.y,
                modifiers: KeyModifiers::NONE,
            },
            size(),
            &mut app,
        )
        .await
        .unwrap();
        assert_eq!(app.layout.tabs(id).unwrap().active, Some(1));

        let cpu_x = bar.rect.x;
        handle_mouse(
            MouseEvent {
                kind: MouseEventKind::Drag(MouseButton::Left),
                column: cpu_x,
                row: bar.rect.y,
                modifiers: KeyModifiers::NONE,
            },
            size(),
            &mut app,
        )
        .await
        .unwrap();
        assert_eq!(app.layout.tabs(id).unwrap().active, Some(1));
        assert_eq!(
            app.navigation.selected_item(),
            Some(DashboardItemId::Tabs(id))
        );
    }

    #[tokio::test]
    async fn navigation_keys_traverse_visible_rows_and_panels() {
        let mut app = row_selected_app();

        for code in [KeyCode::Char('j'), KeyCode::Down] {
            handle_key(key(code), size(), &mut app).await.unwrap();
        }
        assert_eq!(
            app.navigation.selected_item(),
            Some(DashboardItemId::panel(1))
        );
        handle_key(key(KeyCode::Down), size(), &mut app)
            .await
            .unwrap();
        assert_eq!(
            app.navigation.selected_item(),
            Some(DashboardItemId::panel(1))
        );

        for code in [KeyCode::Char('k'), KeyCode::Up] {
            handle_key(key(code), size(), &mut app).await.unwrap();
        }
        assert_eq!(
            app.navigation.selected_item(),
            Some(DashboardItemId::Row(RowId(0)))
        );
        handle_key(key(KeyCode::Up), size(), &mut app)
            .await
            .unwrap();
        assert_eq!(
            app.navigation.selected_item(),
            Some(DashboardItemId::Row(RowId(0)))
        );
    }

    #[tokio::test]
    async fn navigation_scrolls_mixed_items_into_a_short_viewport() {
        let mut app = test_app();
        app.panels.truncate(1);
        app.panels[0].spec_mut().grid = Some(crate::dashboard::panel::GridUnit {
            x: 0,
            y: 0,
            w: 24,
            h: 2,
        });
        app.apply_layout(DashboardLayout::new(vec![
            DashboardLayoutItem::panel(0),
            DashboardLayoutItem::Row(DashboardRow::new(
                RowId(0),
                "Lower row",
                true,
                false,
                vec![],
            )),
        ]));
        let short = Size::new(100, 12);
        let area = Rect::new(0, 0, short.width, short.height);

        handle_key(key(KeyCode::Char('j')), short, &mut app)
            .await
            .unwrap();

        assert_eq!(
            app.navigation.selected_item(),
            Some(DashboardItemId::Row(RowId(0)))
        );
        assert!(
            ui::visible_dashboard_rects(area, &app.view())
                .iter()
                .any(|item| item.id == DashboardItemId::Row(RowId(0)))
        );

        handle_key(key(KeyCode::Char('k')), short, &mut app)
            .await
            .unwrap();
        assert_eq!(
            app.navigation.selected_item(),
            Some(DashboardItemId::panel(0))
        );
        assert!(
            ui::visible_dashboard_rects(area, &app.view())
                .iter()
                .any(|item| item.id == DashboardItemId::panel(0))
        );
    }

    #[tokio::test]
    async fn search_acceptance_scrolls_selected_row_into_a_short_viewport() {
        let mut app = test_app();
        app.panels.truncate(1);
        app.apply_layout(DashboardLayout::new(vec![
            DashboardLayoutItem::Row(DashboardRow::new(
                RowId(0),
                "Top row",
                false,
                false,
                vec![DashboardLayoutItem::panel(0)],
            )),
            DashboardLayoutItem::Row(DashboardRow::new(
                RowId(1),
                "Offscreen row",
                true,
                false,
                vec![],
            )),
        ]));
        let short = Size::new(100, 12);
        let area = Rect::new(0, 0, short.width, short.height);

        handle_key(key(KeyCode::Char('/')), short, &mut app)
            .await
            .unwrap();
        for character in "Offscreen row".chars() {
            handle_key(key(KeyCode::Char(character)), short, &mut app)
                .await
                .unwrap();
        }
        assert_eq!(app.search_results(), vec![DashboardItemId::Row(RowId(1))]);

        handle_key(key(KeyCode::Enter), short, &mut app)
            .await
            .unwrap();

        assert_eq!(app.mode, AppMode::Normal);
        assert_eq!(
            app.navigation.selected_item(),
            Some(DashboardItemId::Row(RowId(1)))
        );
        assert!(app.search.query().is_empty());
        assert!(app.search_results().is_empty());
        assert!(app.document_scroll > 0);
        assert!(
            ui::visible_dashboard_rects(area, &app.view())
                .iter()
                .any(|item| item.id == DashboardItemId::Row(RowId(1)))
        );
    }

    #[tokio::test]
    async fn search_includes_visible_rows_and_panels_with_type_specific_acceptance() {
        let mut app = row_selected_app();

        handle_key(key(KeyCode::Char('/')), size(), &mut app)
            .await
            .unwrap();
        for character in "row".chars() {
            handle_key(key(KeyCode::Char(character)), size(), &mut app)
                .await
                .unwrap();
        }
        assert_eq!(app.search_results(), vec![DashboardItemId::Row(RowId(0))]);
        handle_key(key(KeyCode::Enter), size(), &mut app)
            .await
            .unwrap();
        assert_eq!(app.mode, AppMode::Normal);
        assert_eq!(
            app.navigation.selected_item(),
            Some(DashboardItemId::Row(RowId(0)))
        );

        handle_key(key(KeyCode::Char('/')), size(), &mut app)
            .await
            .unwrap();
        for character in "cpu".chars() {
            handle_key(key(KeyCode::Char(character)), size(), &mut app)
                .await
                .unwrap();
        }
        assert_eq!(app.search_results(), vec![DashboardItemId::panel(0)]);
        handle_key(key(KeyCode::Enter), size(), &mut app)
            .await
            .unwrap();
        assert_eq!(app.mode, AppMode::Fullscreen);
        assert_eq!(
            app.navigation.selected_item(),
            Some(DashboardItemId::panel(0))
        );
    }

    fn tagged_event(text: &str, tag: &str) -> crate::annotations::AnnotationEvent {
        let mut event = crate::annotations::test_event_at(50.0, text);
        event.tags = vec![tag.to_string()];
        event
    }

    #[tokio::test]
    async fn t_opens_tag_filter_except_in_search_or_when_disabled() {
        let mut app = test_app();
        app.annotations =
            crate::annotations::AnnotationState::from_events_for_test(vec![tagged_event(
                "release", "deploy",
            )]);

        handle_key(key(KeyCode::Char('t')), size(), &mut app)
            .await
            .unwrap();
        assert!(matches!(
            app.annotation_modal,
            Some(crate::annotations::AnnotationModal::TagFilter(_))
        ));

        app.annotation_modal = None;
        app.mode = AppMode::Search;
        handle_key(key(KeyCode::Char('t')), size(), &mut app)
            .await
            .unwrap();
        assert_eq!(app.search.query(), "t");

        let mut disabled = test_app();
        handle_key(key(KeyCode::Char('t')), size(), &mut disabled)
            .await
            .unwrap();
        assert!(disabled.annotation_modal.is_none());
    }

    #[tokio::test]
    async fn t_opens_tag_filter_while_annotation_markers_are_hidden() {
        let mut app = test_app();
        app.annotations =
            crate::annotations::AnnotationState::from_events_for_test(vec![tagged_event(
                "release", "deploy",
            )]);
        app.annotations.toggle_visibility();

        handle_key(key(KeyCode::Char('t')), size(), &mut app)
            .await
            .unwrap();

        assert!(matches!(
            app.annotation_modal,
            Some(crate::annotations::AnnotationModal::TagFilter(_))
        ));
    }

    #[tokio::test]
    async fn enter_opens_only_the_rendered_selected_cluster_in_inspect_modes() {
        let mut app = test_app();
        let cache = AnnotationRenderCache {
            selected_annotation_cluster: Some(vec![crate::annotations::test_event_at(
                50.0, "deploy",
            )]),
        };

        handle_key_with_cache(key(KeyCode::Enter), size(), &mut app, &cache)
            .await
            .unwrap();
        assert!(app.annotation_modal.is_none());

        app.mode = AppMode::Inspect;
        handle_key_with_cache(key(KeyCode::Enter), size(), &mut app, &cache)
            .await
            .unwrap();
        assert!(matches!(
            app.annotation_modal,
            Some(crate::annotations::AnnotationModal::Cluster(_))
        ));

        app.annotation_modal = None;
        app.mode = AppMode::FullscreenInspect;
        handle_key_with_cache(key(KeyCode::Enter), size(), &mut app, &cache)
            .await
            .unwrap();
        assert!(matches!(
            app.annotation_modal,
            Some(crate::annotations::AnnotationModal::Cluster(_))
        ));
    }

    #[tokio::test]
    async fn modal_navigation_consumes_dashboard_navigation_and_zoom_keys() {
        let mut app = test_app();
        app.mode = AppMode::Inspect;
        app.time.set_cursor(50.0);
        let cache = AnnotationRenderCache {
            selected_annotation_cluster: Some(vec![
                crate::annotations::test_event_at(50.0, "one"),
                crate::annotations::test_event_at(50.0, "two"),
                crate::annotations::test_event_at(50.0, "three"),
            ]),
        };
        let original_range = app.time.range();
        let original_cursor = app.time.cursor_x();

        handle_key_with_cache(key(KeyCode::Enter), size(), &mut app, &cache)
            .await
            .unwrap();
        handle_key(key(KeyCode::Char('j')), size(), &mut app)
            .await
            .unwrap();
        handle_key(key(KeyCode::PageDown), size(), &mut app)
            .await
            .unwrap();
        handle_key(key(KeyCode::Left), size(), &mut app)
            .await
            .unwrap();
        handle_key(key(KeyCode::Char('+')), size(), &mut app)
            .await
            .unwrap();

        let Some(crate::annotations::AnnotationModal::Cluster(modal)) =
            app.annotation_modal.as_ref()
        else {
            panic!("cluster modal should remain open");
        };
        assert_eq!(modal.selected_event().unwrap().text, "three");
        assert_eq!(app.time.range(), original_range);
        assert_eq!(app.time.cursor_x(), original_cursor);

        app.annotation_modal = None;
        app.mode = AppMode::Normal;
        app.annotations = crate::annotations::AnnotationState::from_events_for_test(vec![
            tagged_event("release", "deploy"),
            tagged_event("alert", "incident"),
        ]);
        handle_key(key(KeyCode::Char('t')), size(), &mut app)
            .await
            .unwrap();
        handle_key(key(KeyCode::Char('j')), size(), &mut app)
            .await
            .unwrap();
        handle_key(key(KeyCode::PageDown), size(), &mut app)
            .await
            .unwrap();
        handle_key(key(KeyCode::Char('+')), size(), &mut app)
            .await
            .unwrap();

        let Some(crate::annotations::AnnotationModal::TagFilter(modal)) =
            app.annotation_modal.as_ref()
        else {
            panic!("tag modal should remain open");
        };
        assert_eq!(modal.selected(), 1);
        assert_eq!(app.selected_panel_index(), Some(0));
        assert_eq!(app.time.range(), original_range);
    }

    #[tokio::test]
    async fn tag_filter_apply_cancel_and_clear_are_draft_isolated() {
        let mut app = test_app();
        app.annotations = crate::annotations::AnnotationState::from_events_for_test(vec![
            tagged_event("release", "deploy"),
            tagged_event("alert", "incident"),
        ]);

        handle_key(key(KeyCode::Char('t')), size(), &mut app)
            .await
            .unwrap();
        handle_key(key(KeyCode::Char(' ')), size(), &mut app)
            .await
            .unwrap();
        assert!(app.annotations.applied_filter().unwrap().is_empty());
        handle_key(key(KeyCode::Enter), size(), &mut app)
            .await
            .unwrap();
        assert!(app.annotation_modal.is_none());
        assert_eq!(
            app.annotations.applied_filter().unwrap().summary(),
            "deploy"
        );

        handle_key(key(KeyCode::Char('t')), size(), &mut app)
            .await
            .unwrap();
        handle_key(key(KeyCode::Char('j')), size(), &mut app)
            .await
            .unwrap();
        handle_key(key(KeyCode::Char(' ')), size(), &mut app)
            .await
            .unwrap();
        handle_key(key(KeyCode::Esc), size(), &mut app)
            .await
            .unwrap();
        assert_eq!(
            app.annotations.applied_filter().unwrap().summary(),
            "deploy"
        );

        handle_key(key(KeyCode::Char('t')), size(), &mut app)
            .await
            .unwrap();
        handle_key(key(KeyCode::Char('c')), size(), &mut app)
            .await
            .unwrap();
        let Some(crate::annotations::AnnotationModal::TagFilter(modal)) =
            app.annotation_modal.as_ref()
        else {
            panic!("tag modal should remain open");
        };
        assert!(modal.draft().is_empty());
        assert_eq!(
            app.annotations.applied_filter().unwrap().summary(),
            "deploy"
        );
    }

    #[tokio::test]
    async fn enter_and_escape_close_cluster_without_changing_cursor_or_mode() {
        let mut app = test_app();
        app.mode = AppMode::Inspect;
        app.time.set_cursor(50.0);
        let cache = AnnotationRenderCache {
            selected_annotation_cluster: Some(vec![crate::annotations::test_event_at(
                50.0, "deploy",
            )]),
        };

        handle_key_with_cache(key(KeyCode::Enter), size(), &mut app, &cache)
            .await
            .unwrap();
        handle_key_with_cache(key(KeyCode::Enter), size(), &mut app, &cache)
            .await
            .unwrap();
        assert!(app.annotation_modal.is_none());
        assert_eq!(app.mode, AppMode::Inspect);
        assert_eq!(app.time.cursor_x(), Some(50.0));

        app.open_annotation_cluster(vec![crate::annotations::test_event_at(50.0, "deploy")]);
        handle_key(key(KeyCode::Esc), size(), &mut app)
            .await
            .unwrap();
        assert!(app.annotation_modal.is_none());
        assert_eq!(app.mode, AppMode::Inspect);
        assert_eq!(app.time.cursor_x(), Some(50.0));
    }

    #[tokio::test]
    async fn export_shortcuts_take_precedence_while_modal_is_open() {
        let mut app = test_app();
        app.annotations =
            crate::annotations::AnnotationState::from_events_for_test(vec![tagged_event(
                "release", "deploy",
            )]);
        app.open_tag_filter_modal();

        let action = handle_key(key(KeyCode::Char('e')), size(), &mut app)
            .await
            .unwrap();
        assert_eq!(action, InputAction::ExportCurrent);
        assert!(app.annotation_modal.is_some());

        let action = handle_key(ctrl_key(KeyCode::Char('e')), size(), &mut app)
            .await
            .unwrap();
        assert_eq!(action, InputAction::ToggleRecording);
        assert!(app.annotation_modal.is_some());
    }

    #[tokio::test]
    async fn ctrl_c_quits_from_every_mode() {
        for mode in [
            AppMode::Normal,
            AppMode::Search,
            AppMode::Inspect,
            AppMode::Fullscreen,
            AppMode::FullscreenInspect,
        ] {
            let mut app = test_app();
            app.mode = mode;

            let action = handle_key(ctrl_key(KeyCode::Char('c')), size(), &mut app)
                .await
                .unwrap();

            assert_eq!(action, InputAction::Quit, "{mode:?}");
        }
    }

    #[tokio::test]
    async fn mouse_events_do_not_mutate_dashboard_state_while_modal_is_open() {
        let mut app = test_app();
        app.annotations =
            crate::annotations::AnnotationState::from_events_for_test(vec![tagged_event(
                "release", "deploy",
            )]);
        app.open_tag_filter_modal();
        app.mode = AppMode::FullscreenInspect;
        app.navigation
            .set_selected_item(Some(DashboardItemId::panel(1)));
        app.time.set_cursor(50.0);
        app.document_scroll = 3;

        for kind in [
            MouseEventKind::ScrollDown,
            MouseEventKind::Down(MouseButton::Left),
            MouseEventKind::Drag(MouseButton::Left),
        ] {
            let action = handle_mouse(
                MouseEvent {
                    kind,
                    column: 10,
                    row: 10,
                    modifiers: KeyModifiers::NONE,
                },
                size(),
                &mut app,
            )
            .await
            .unwrap();
            assert_eq!(action, InputAction::Redraw);
            assert_eq!(app.selected_panel_index(), Some(1));
            assert_eq!(app.time.cursor_x(), Some(50.0));
            assert_eq!(app.document_scroll, 3);
        }
    }

    #[tokio::test]
    async fn header_click_selects_row_and_disclosure_click_toggles_it() {
        let mut app = row_selected_app();
        app.navigation
            .set_selected_item(Some(DashboardItemId::panel(0)));
        let area = Rect::new(0, 0, size().width, size().height);
        let row_hit = (0..area.height)
            .flat_map(|y| (0..area.width).map(move |x| (x, y)))
            .find_map(|(x, y)| {
                let item = ui::hit_test(&app.view(), area, x, y)?;
                (item.id == DashboardItemId::Row(RowId(0))).then_some(item)
            })
            .unwrap();
        let disclosure = row_hit.disclosure_rect.unwrap();

        handle_mouse(
            MouseEvent {
                kind: MouseEventKind::Down(MouseButton::Left),
                column: row_hit.rect.right() - 1,
                row: row_hit.rect.y,
                modifiers: KeyModifiers::NONE,
            },
            size(),
            &mut app,
        )
        .await
        .unwrap();
        assert_eq!(
            app.navigation.selected_item(),
            Some(DashboardItemId::Row(RowId(0)))
        );
        assert!(!app.layout.row(RowId(0)).unwrap().collapsed);

        handle_mouse(
            MouseEvent {
                kind: MouseEventKind::Down(MouseButton::Left),
                column: disclosure.x,
                row: disclosure.y,
                modifiers: KeyModifiers::NONE,
            },
            size(),
            &mut app,
        )
        .await
        .unwrap();
        assert_eq!(
            app.navigation.selected_item(),
            Some(DashboardItemId::Row(RowId(0)))
        );
        assert!(app.layout.row(RowId(0)).unwrap().collapsed);
    }

    #[tokio::test]
    async fn normal_navigation_updates_selected_panel() {
        let mut app = test_app();

        handle_key(key(KeyCode::Char('j')), size(), &mut app)
            .await
            .unwrap();
        assert_eq!(app.selected_panel_index(), Some(1));

        handle_key(key(KeyCode::Char('k')), size(), &mut app)
            .await
            .unwrap();
        assert_eq!(app.selected_panel_index(), Some(0));
    }

    #[tokio::test]
    async fn refresh_shortcut_returns_an_intent_without_running_a_refresh() {
        let mut app = test_app();
        let last_refresh = app.last_refresh;

        let action = handle_key(key(KeyCode::Char('r')), size(), &mut app)
            .await
            .unwrap();

        assert_eq!(action, InputAction::Refresh);
        assert_eq!(app.last_refresh, last_refresh);
    }

    #[tokio::test]
    async fn export_shortcuts_return_export_actions() {
        let mut app = test_app();

        let action = handle_key(key(KeyCode::Char('e')), size(), &mut app)
            .await
            .unwrap();
        assert_eq!(action, InputAction::ExportCurrent);

        let action = handle_key(ctrl_key(KeyCode::Char('e')), size(), &mut app)
            .await
            .unwrap();
        assert_eq!(action, InputAction::ToggleRecording);
    }

    #[tokio::test]
    async fn search_mode_e_keeps_typing_but_ctrl_e_toggles_recording() {
        let mut app = test_app();
        app.mode = AppMode::Search;

        let action = handle_key(key(KeyCode::Char('e')), size(), &mut app)
            .await
            .unwrap();
        assert_eq!(action, InputAction::Redraw);
        assert_eq!(app.search.query(), "e");

        let action = handle_key(ctrl_key(KeyCode::Char('e')), size(), &mut app)
            .await
            .unwrap();
        assert_eq!(action, InputAction::ToggleRecording);
        assert_eq!(app.search.query(), "e");
    }

    #[tokio::test]
    async fn annotations_toggle_in_normal_and_inspect_modes_but_types_in_search() {
        let mut app = test_app();
        app.annotations = crate::annotations::AnnotationState::from_events_for_test(vec![]);

        handle_key(key(KeyCode::Char('a')), size(), &mut app)
            .await
            .unwrap();
        assert!(!app.annotations.is_visible());

        app.mode = AppMode::Inspect;
        handle_key(key(KeyCode::Char('a')), size(), &mut app)
            .await
            .unwrap();
        assert!(app.annotations.is_visible());

        app.mode = AppMode::Search;
        handle_key(key(KeyCode::Char('a')), size(), &mut app)
            .await
            .unwrap();
        assert_eq!(app.search.query(), "a");
    }

    #[tokio::test]
    async fn normal_digit_keys_toggle_series_and_zero_shows_all() {
        let mut app = test_app();

        handle_key(key(KeyCode::Char('1')), size(), &mut app)
            .await
            .unwrap();
        assert!(!app.panels[0].series_visible_at(0));

        handle_key(key(KeyCode::Char('0')), size(), &mut app)
            .await
            .unwrap();
        assert!(
            app.panels[0]
                .series_visibility()
                .iter()
                .all(|visible| *visible)
        );
    }

    #[tokio::test]
    async fn search_keys_update_query_results_and_selection() {
        let mut app = test_app();

        handle_key(key(KeyCode::Char('/')), size(), &mut app)
            .await
            .unwrap();
        assert_eq!(app.mode, AppMode::Search);

        handle_key(key(KeyCode::Char('m')), size(), &mut app)
            .await
            .unwrap();
        assert_eq!(app.search.query(), "m");
        assert_eq!(app.search_results(), vec![DashboardItemId::panel(1)]);

        handle_key(key(KeyCode::Backspace), size(), &mut app)
            .await
            .unwrap();
        assert!(app.search.query().is_empty());
        assert!(app.search_results().is_empty());

        handle_key(key(KeyCode::Char('c')), size(), &mut app)
            .await
            .unwrap();
        handle_key(key(KeyCode::Enter), size(), &mut app)
            .await
            .unwrap();
        assert_eq!(app.selected_panel_index(), Some(0));
        assert_eq!(app.mode, AppMode::Fullscreen);

        handle_key(key(KeyCode::Esc), size(), &mut app)
            .await
            .unwrap();
        assert_eq!(app.mode, AppMode::Normal);
    }

    #[tokio::test]
    async fn fullscreen_keys_update_mode_and_selection() {
        let mut app = test_app();
        app.mode = AppMode::Fullscreen;

        handle_key(key(KeyCode::PageDown), size(), &mut app)
            .await
            .unwrap();
        assert_eq!(app.selected_panel_index(), Some(1));

        handle_key(key(KeyCode::PageUp), size(), &mut app)
            .await
            .unwrap();
        assert_eq!(app.selected_panel_index(), Some(0));

        handle_key(key(KeyCode::Char('v')), size(), &mut app)
            .await
            .unwrap();
        assert_eq!(app.mode, AppMode::FullscreenInspect);
        assert!(app.time.cursor_x().is_some());

        handle_key(key(KeyCode::Esc), size(), &mut app)
            .await
            .unwrap();
        assert_eq!(app.mode, AppMode::Fullscreen);
        assert!(app.time.cursor_x().is_none());
    }

    #[tokio::test]
    async fn shared_keys_toggle_autogrid_and_y_axis_mode() {
        let mut app = test_app();

        handle_key(key(KeyCode::Char('g')), size(), &mut app)
            .await
            .unwrap();
        assert!(!app.view_options.autogrid_enabled());

        handle_key(key(KeyCode::Char('y')), size(), &mut app)
            .await
            .unwrap();
        assert_eq!(app.panels[0].view.y_axis_mode, YAxisMode::ZeroBased);
    }
}
