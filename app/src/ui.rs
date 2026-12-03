//! Drawing. Thin by design: everything that can be decided without a window lives
//! in the view-model modules; this layer only turns it into egui calls.
pub mod history;
pub mod indicator;
pub mod result_popup;
pub mod settings;
pub mod theme;

use crate::focus::FocusRequest;
use eframe::egui::{self, Color32, Frame, ViewportBuilder, ViewportCommand, ViewportId};
use std::time::Instant;
use voice_core::Action;

/// Shows a standard secondary window viewport with close detection, focus handling,
/// and the themed canvas panel; returns `true` when the user requested closing it.
pub fn show_window(
    ctx: &egui::Context,
    id: ViewportId,
    builder: ViewportBuilder,
    focus: &mut FocusRequest,
    now: Instant,
    mut body: impl FnMut(&mut egui::Ui, &theme::Palette),
) -> bool {
    let mut closed = false;
    ctx.show_viewport_immediate(id, builder, |ui, _| {
        if ui.ctx().input(|i| i.viewport().close_requested()) {
            closed = true;
        }
        follow_focus(ui.ctx(), closed, focus, now);
        let palette = theme::Palette::from_ui(ui);
        egui::CentralPanel::default()
            .frame(Frame::NONE.fill(palette.canvas))
            .show(ui, |ui| body(ui, &palette));
    });
    closed
}

/// Inside a window's viewport, once per frame: keeps asking for focus, unless the
/// window is closing (asking then would bring it forward once more).
pub fn follow_focus(ctx: &egui::Context, closing: bool, focus: &mut FocusRequest, now: Instant) {
    if closing {
        focus.cancel();
    } else {
        keep_focusing(ctx, focus, now);
    }
}

/// Inside a window's viewport: asks for keyboard focus while `focus` is pending.
/// A window minimized to the Dock is restored first; macOS cannot focus it otherwise.
pub fn keep_focusing(ctx: &egui::Context, focus: &mut FocusRequest, now: Instant) {
    let (focused, minimized) = ctx.input(|i| {
        let viewport = i.viewport();
        (
            viewport.focused == Some(true),
            viewport.minimized == Some(true),
        )
    });
    if focus.poll(focused, now) {
        if minimized {
            ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
        }
        ctx.send_viewport_cmd(ViewportCommand::Focus);
        // Look again next frame: a new window is only shown after its first frame.
        ctx.request_repaint();
    }
}

/// Chip colour per action: Dictate blue, English purple, Ask AI amber.
pub fn action_colour(action: Action) -> Color32 {
    match action {
        Action::Dictate => Color32::from_rgb(10, 132, 255),
        Action::DictateInEnglish => Color32::from_rgb(175, 82, 222),
        Action::AskAi => Color32::from_rgb(255, 159, 10),
    }
}

/// Colour for problems and conflicts.
pub const PROBLEM_COLOUR: Color32 = Color32::from_rgb(255, 99, 88);
/// Colour for saved / granted.
pub const OK_COLOUR: Color32 = Color32::from_rgb(52, 199, 89);

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{RawInput, ViewportId, ViewportInfo};

    /// Runs one frame of a window that has (or lacks) keyboard focus and returns the
    /// commands it sent to its own viewport.
    fn frame(focused: bool, focus: &mut FocusRequest, now: Instant) -> Vec<ViewportCommand> {
        frame_of(
            ViewportInfo {
                focused: Some(focused),
                ..Default::default()
            },
            focus,
            now,
        )
    }

    fn frame_of(
        info: ViewportInfo,
        focus: &mut FocusRequest,
        now: Instant,
    ) -> Vec<ViewportCommand> {
        let ctx = egui::Context::default();
        let mut input = RawInput::default();
        input.viewports.insert(ViewportId::ROOT, info);
        let mut output = ctx.run_ui(input, |ui| keep_focusing(ui.ctx(), focus, now));
        output.textures_delta.clear();
        output
            .viewport_output
            .remove(&ViewportId::ROOT)
            .map(|v| v.commands)
            .unwrap_or_default()
            .into_iter()
            // egui adds its own theme command; only window commands matter here.
            .filter(|c| matches!(c, ViewportCommand::Focus | ViewportCommand::Minimized(_)))
            .collect()
    }

    #[test]
    fn a_pending_request_asks_an_unfocused_window_for_focus() {
        let now = Instant::now();
        let mut focus = FocusRequest::default();
        focus.request(now);
        assert!(frame(false, &mut focus, now).contains(&ViewportCommand::Focus));
    }

    #[test]
    fn a_minimized_window_is_restored_before_it_is_focused() {
        let now = Instant::now();
        let mut focus = FocusRequest::default();
        focus.request(now);
        let info = ViewportInfo {
            focused: Some(false),
            minimized: Some(true),
            ..Default::default()
        };

        let commands = frame_of(info, &mut focus, now);

        assert_eq!(
            commands,
            [ViewportCommand::Minimized(false), ViewportCommand::Focus]
        );
    }

    #[test]
    fn a_window_that_is_not_minimized_is_only_focused() {
        let now = Instant::now();
        let mut focus = FocusRequest::default();
        focus.request(now);
        assert_eq!(frame(false, &mut focus, now), [ViewportCommand::Focus]);
    }

    #[test]
    fn a_focused_window_is_left_alone() {
        let now = Instant::now();
        let mut focus = FocusRequest::default();
        focus.request(now);
        assert!(!frame(true, &mut focus, now).contains(&ViewportCommand::Focus));
        assert!(!frame(false, &mut focus, now).contains(&ViewportCommand::Focus));
    }

    #[test]
    fn a_closing_window_is_not_focused_and_stops_asking() {
        let now = Instant::now();
        let mut focus = FocusRequest::default();
        focus.request(now);
        let ctx = egui::Context::default();

        let mut output = ctx.run_ui(RawInput::default(), |ui| {
            follow_focus(ui.ctx(), true, &mut focus, now)
        });
        output.textures_delta.clear();

        let commands = output
            .viewport_output
            .remove(&ViewportId::ROOT)
            .map(|v| v.commands)
            .unwrap_or_default();
        assert!(!commands.contains(&ViewportCommand::Focus));
        assert!(!focus.poll(false, now), "the request was cancelled");
    }

    #[test]
    fn an_open_window_keeps_asking_for_focus() {
        let now = Instant::now();
        let mut focus = FocusRequest::default();
        focus.request(now);
        let ctx = egui::Context::default();

        let mut output = ctx.run_ui(RawInput::default(), |ui| {
            follow_focus(ui.ctx(), false, &mut focus, now)
        });
        output.textures_delta.clear();

        let commands = output
            .viewport_output
            .remove(&ViewportId::ROOT)
            .map(|v| v.commands)
            .unwrap_or_default();
        assert!(commands.contains(&ViewportCommand::Focus));
    }

    #[test]
    fn without_a_request_focus_is_never_taken() {
        let mut focus = FocusRequest::default();
        assert!(!frame(false, &mut focus, Instant::now()).contains(&ViewportCommand::Focus));
    }
}
