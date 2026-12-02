//! The Ask AI result pop-up: a borderless, rounded, always-on-top card that slides up
//! from the bottom of the screen to display the spoken instruction, optional reference
//! selection, and scrollable selectable result.
use crate::result_popup::{popup_position, PopupAction, ResultPopupView};
use crate::ui::theme::{inset_frame, left_accent_bar, status_pill, subtle_button, Palette};
use crate::ui::{action_colour, OK_COLOUR};
use eframe::egui::{
    self, Color32, CornerRadius, Frame, Key, Margin, RichText, ScrollArea, Stroke, TextEdit, Vec2,
    ViewportBuilder, ViewportCommand, ViewportId,
};

const FALLBACK_MONITOR: Vec2 = Vec2::new(1440.0, 900.0);

pub fn id() -> ViewportId {
    ViewportId::from_hash_of("result_popup")
}

/// Draws the result pop-up viewport and returns any user interaction from this frame.
pub fn show(ctx: &egui::Context, view: &ResultPopupView<'_>) -> Option<PopupAction> {
    let monitor = ctx
        .input(|i| i.viewport().monitor_size)
        .unwrap_or(FALLBACK_MONITOR);
    let pos = popup_position(monitor, view.size, view.slide_progress);
    let builder = ViewportBuilder::default()
        .with_title("Ask AI Result")
        .with_inner_size(view.size)
        .with_position(pos)
        .with_decorations(false)
        .with_transparent(true)
        .with_always_on_top()
        .with_active(false)
        .with_taskbar(false)
        .with_resizable(false)
        .with_has_shadow(true);
    let mut action = None;
    ctx.show_viewport_immediate(id(), builder, |ui, _| {
        ui.ctx()
            .send_viewport_cmd(ViewportCommand::OuterPosition(pos));
        ui.ctx()
            .send_viewport_cmd(ViewportCommand::InnerSize(view.size));
        if close_triggered(ui.ctx()) {
            ui.ctx().send_viewport_cmd(ViewportCommand::Close);
            action = Some(PopupAction::Close);
            return;
        }
        let palette = Palette::from_ui(ui);
        egui::CentralPanel::default()
            .frame(Frame::NONE)
            .show(ui, |ui| {
                action = draw(ui, &palette, view);
            });
    });
    action
}

/// Returns `true` when the OS asked to close the viewport or the user pressed Escape
/// while this viewport has keyboard focus.
fn close_triggered(ctx: &egui::Context) -> bool {
    ctx.input(|i| {
        i.viewport().close_requested()
            || (i.viewport().focused == Some(true) && i.key_pressed(Key::Escape))
    })
}

/// Renders the card body inside `ui`; testable headlessly without an OS viewport.
pub(crate) fn draw(
    ui: &mut egui::Ui,
    palette: &Palette,
    view: &ResultPopupView<'_>,
) -> Option<PopupAction> {
    let mut action = None;
    let accent = action_colour(view.action);
    let alpha = (0.25 + 0.75 * view.slide_progress.clamp(0.0, 1.0)).clamp(0.0, 1.0);
    let card_fill = with_alpha(palette.card, alpha);
    let border_colour = with_alpha(palette.card_border, alpha);

    Frame::NONE
        .fill(card_fill)
        .stroke(Stroke::new(1.0, border_colour))
        .corner_radius(CornerRadius::same(14))
        .inner_margin(Margin::symmetric(16, 14))
        .outer_margin(Margin::same(2))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.set_min_height(ui.available_height());

            // Top header: Ask AI badge on the left; Close (×) and Copy/Copied on the right.
            ui.horizontal(|ui| {
                status_pill(ui, palette, accent, view.chip);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let close_btn = egui::Button::new(
                        RichText::new("×").size(15.0).color(palette.text_secondary),
                    )
                    .fill(palette.control_bg)
                    .stroke(Stroke::new(1.0, palette.control_border))
                    .corner_radius(CornerRadius::same(6))
                    .min_size(Vec2::new(26.0, 24.0));
                    if ui.add(close_btn).on_hover_text("Close").clicked() {
                        action = Some(PopupAction::Close);
                    }
                    ui.add_space(4.0);
                    if view.copied {
                        status_pill(ui, palette, OK_COLOUR, "Copied");
                    } else if subtle_button(ui, palette, "Copy").clicked() {
                        action = Some(PopupAction::Copy);
                    }
                });
            });

            ui.add_space(10.0);

            // Instruction section (what the user asked), height-bounded so long
            // spoken instructions can never crowd out the AI result body.
            let inset_resp = inset_frame(palette).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.add_space(6.0);
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new("Instruction")
                                .small()
                                .color(palette.text_secondary),
                        );
                        ScrollArea::vertical()
                            .id_salt(("result_popup_instruction", view.generation))
                            .max_height(56.0)
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new(view.instruction)
                                        .size(13.0)
                                        .color(palette.text_primary),
                                );
                            });
                    });
                });
            });
            let inner_rect = inset_resp.response.rect.shrink2(Vec2::new(6.0, 6.0));
            left_accent_bar(ui.painter(), inner_rect, accent);

            // Optional collapsible reference selection.
            if let Some(selection) = &view.selection {
                ui.add_space(8.0);
                let arrow = if selection.expanded { "▾" } else { "▸" };
                let toggle_label =
                    format!("{arrow} Selected text ({} chars)", selection.char_count);
                let toggle_btn = egui::Button::new(
                    RichText::new(toggle_label)
                        .small()
                        .color(palette.text_secondary),
                )
                .frame(false);
                if ui.add(toggle_btn).clicked() {
                    action = Some(PopupAction::ToggleSelection);
                }
                if selection.expanded {
                    ui.add_space(4.0);
                    inset_frame(palette).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ScrollArea::vertical()
                            .id_salt(("result_popup_selection", view.generation))
                            .max_height(84.0)
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
                                let mut read_only = selection.text;
                                ui.add(
                                    TextEdit::multiline(&mut read_only)
                                        .id_salt(("result_popup_selection_text", view.generation))
                                        .frame(Frame::NONE)
                                        .desired_width(f32::INFINITY)
                                        .font(egui::FontId::proportional(12.5))
                                        .text_color(palette.text_secondary),
                                );
                            });
                    });
                }
            }

            ui.add_space(10.0);

            // Primary scrollable and selectable AI result.
            ScrollArea::vertical()
                .id_salt(("result_popup_body", view.generation))
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let mut read_only = view.result;
                    ui.add(
                        TextEdit::multiline(&mut read_only)
                            .id_salt(("result_popup_body_text", view.generation))
                            .frame(Frame::NONE)
                            .desired_width(f32::INFINITY)
                            .font(egui::FontId::proportional(14.5))
                            .text_color(palette.text_primary),
                    );
                });
        });

    action
}

fn with_alpha(colour: Color32, factor: f32) -> Color32 {
    let a = (colour.a() as f32 * factor).round().clamp(0.0, 255.0) as u8;
    Color32::from_rgba_unmultiplied(colour.r(), colour.g(), colour.b(), a)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::result_popup::{ResultPopupState, SLIDE_DURATION};
    use eframe::egui::{Event, Modifiers, PointerButton, Pos2, RawInput, Rect, ViewportInfo};
    use std::time::{Duration, Instant};
    use voice_core::{Action, TaskResult};

    fn text_rects(shape: &egui::epaint::Shape, out: &mut Vec<(String, Rect)>) {
        match shape {
            egui::epaint::Shape::Text(t) => {
                out.push((
                    t.galley.text().to_string(),
                    t.galley.rect.translate(t.pos.to_vec2()),
                ));
            }
            egui::epaint::Shape::Vec(shapes) => shapes.iter().for_each(|s| text_rects(s, out)),
            _ => {}
        }
    }

    fn render(
        ctx: &egui::Context,
        view: &ResultPopupView<'_>,
        events: Vec<Event>,
    ) -> (Option<PopupAction>, Vec<(String, Rect)>) {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, view.size)),
            events,
            ..Default::default()
        };
        let mut emitted = None;
        let mut output = ctx.run_ui(input, |ui| {
            let palette = Palette::from_ui(ui);
            egui::CentralPanel::default()
                .frame(Frame::NONE)
                .show(ui, |ui| {
                    emitted = draw(ui, &palette, view);
                });
        });
        output.textures_delta.clear();
        let mut texts = Vec::new();
        for clipped in &output.shapes {
            text_rects(&clipped.shape, &mut texts);
        }
        (emitted, texts)
    }

    fn click(pos: Pos2) -> Vec<Event> {
        vec![
            Event::PointerMoved(pos),
            Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed: true,
                modifiers: Modifiers::NONE,
            },
            Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed: false,
                modifiers: Modifiers::NONE,
            },
        ]
    }

    fn task(selection: Option<&str>, result: &str) -> TaskResult {
        TaskResult {
            action: Action::AskAi,
            instruction: "翻成英文".into(),
            selection: selection.map(str::to_string),
            result: result.into(),
        }
    }

    #[test]
    fn draws_without_selection_hiding_reference_section() {
        let ctx = egui::Context::default();
        crate::ui::theme::apply(&ctx);
        let t0 = Instant::now();
        let mut state = ResultPopupState::default();
        state.open(task(None, "Good morning."), t0);
        let view = state.view(t0 + SLIDE_DURATION).unwrap();

        let (action, texts) = render(&ctx, &view, Vec::new());

        assert_eq!(action, None);
        let all: Vec<&str> = texts.iter().map(|(t, _)| t.as_str()).collect();
        assert!(all.contains(&"Ask AI"), "{all:?}");
        assert!(all.contains(&"Instruction"), "{all:?}");
        assert!(all.contains(&"翻成英文"), "{all:?}");
        assert!(all.contains(&"Good morning."), "{all:?}");
        assert!(all.contains(&"Copy"), "{all:?}");
        assert!(all.contains(&"×"), "{all:?}");
        assert!(!all.iter().any(|t| t.contains("Selected text")), "{all:?}");
    }

    #[test]
    fn selection_preview_is_collapsed_initially_and_shows_text_when_expanded() {
        let ctx = egui::Context::default();
        crate::ui::theme::apply(&ctx);
        let t0 = Instant::now();
        let mut state = ResultPopupState::default();
        state.open(
            task(Some("我們明天開會"), "We have a meeting tomorrow."),
            t0,
        );

        let collapsed_view = state.view(t0 + SLIDE_DURATION).unwrap();
        let (_, collapsed_texts) = render(&ctx, &collapsed_view, Vec::new());
        let toggle_rect = collapsed_texts
            .iter()
            .find(|(t, _)| t.contains("▸ Selected text (6 chars)"))
            .map(|(_, r)| *r)
            .expect("collapsed toggle drawn");
        assert!(
            !collapsed_texts.iter().any(|(t, _)| t == "我們明天開會"),
            "selection body stays hidden while collapsed"
        );

        let (emitted, _) = render(&ctx, &collapsed_view, click(toggle_rect.center()));
        assert_eq!(emitted, Some(PopupAction::ToggleSelection));

        state.toggle_selection();
        let expanded_view = state.view(t0 + SLIDE_DURATION).unwrap();
        let (_, expanded_texts) = render(&ctx, &expanded_view, Vec::new());
        assert!(expanded_texts
            .iter()
            .any(|(t, _)| t.contains("▾ Selected text (6 chars)")));
        assert!(expanded_texts.iter().any(|(t, _)| t == "我們明天開會"));
    }

    #[test]
    fn clicking_copy_and_close_emit_their_actions_and_copied_replaces_copy() {
        let ctx = egui::Context::default();
        crate::ui::theme::apply(&ctx);
        let t0 = Instant::now();
        let mut state = ResultPopupState::default();
        state.open(task(None, "We have a meeting tomorrow."), t0);
        let view = state.view(t0 + SLIDE_DURATION).unwrap();

        let (_, texts) = render(&ctx, &view, Vec::new());
        let copy_rect = texts
            .iter()
            .find(|(t, _)| t == "Copy")
            .map(|(_, r)| *r)
            .expect("Copy button drawn");
        let close_rect = texts
            .iter()
            .find(|(t, _)| t == "×")
            .map(|(_, r)| *r)
            .expect("Close button drawn");

        let (copy_action, _) = render(&ctx, &view, click(copy_rect.center()));
        assert_eq!(copy_action, Some(PopupAction::Copy));

        let (close_action, _) = render(&ctx, &view, click(close_rect.center()));
        assert_eq!(close_action, Some(PopupAction::Close));

        state.mark_copied(t0 + SLIDE_DURATION);
        let copied_view = state.view(t0 + SLIDE_DURATION).unwrap();
        let (_, copied_texts) = render(&ctx, &copied_view, Vec::new());
        assert!(copied_texts.iter().any(|(t, _)| t == "Copied"));
        assert!(!copied_texts.iter().any(|(t, _)| t == "Copy"));
    }

    #[test]
    fn escape_closes_only_when_viewport_is_focused() {
        let escape_event = || Event::Key {
            key: Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        let check = |focused: bool, close_requested: bool, with_escape: bool| -> bool {
            let ctx = egui::Context::default();
            let mut input = RawInput::default();
            input.viewports.insert(
                ViewportId::ROOT,
                ViewportInfo {
                    focused: Some(focused),
                    events: if close_requested {
                        vec![egui::ViewportEvent::Close]
                    } else {
                        vec![]
                    },
                    ..Default::default()
                },
            );
            if with_escape {
                input.events.push(escape_event());
            }
            let mut result = false;
            let mut output = ctx.run_ui(input, |ui| {
                result = close_triggered(ui.ctx());
            });
            output.textures_delta.clear();
            result
        };

        assert!(check(true, false, true));
        assert!(!check(false, false, true));
        assert!(check(false, true, false));
        assert!(!check(true, false, false));
    }

    #[test]
    fn long_result_renders_within_clamped_height_and_scrolls_without_allowing_edits() {
        let ctx = egui::Context::default();
        crate::ui::theme::apply(&ctx);
        let t0 = Instant::now();
        let long_result = (0..40)
            .map(|i| format!("Line {i:02}: detailed answer content"))
            .collect::<Vec<_>>()
            .join("\n");
        let mut state = ResultPopupState::default();
        state.open(task(None, &long_result), t0);
        let view = state.view(t0 + SLIDE_DURATION).unwrap();
        assert_eq!(view.size.y, crate::result_popup::POPUP_MAX_HEIGHT);

        let (_, initial_texts) = render(&ctx, &view, Vec::new());
        let (_, body_rect) = initial_texts
            .iter()
            .find(|(t, _)| t.contains("Line 00:"))
            .expect("long result body drawn");
        let initial_top = body_rect.top();

        // Scroll downward over the result area; the scrolled content moves upward.
        let scroll_pos = Pos2::new(view.size.x / 2.0, view.size.y - 40.0);
        let scroll_events = vec![
            Event::PointerMoved(scroll_pos),
            Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: Vec2::new(0.0, -240.0),
                modifiers: Modifiers::NONE,
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Trackpad,
            },
        ];
        let _ = render(&ctx, &view, scroll_events);
        let (_, after_scroll) = render(&ctx, &view, Vec::new());
        let (_, scrolled_rect) = after_scroll
            .iter()
            .find(|(t, _)| t.contains("Line 00:"))
            .expect("long result body still drawn after scrolling");
        assert!(
            scrolled_rect.top() < initial_top,
            "expected scroll offset to move content upward: before={initial_top}, after={}",
            scrolled_rect.top()
        );
    }

    #[test]
    fn draws_cleanly_in_both_dark_and_light_modes() {
        let t0 = Instant::now();
        let mut state = ResultPopupState::default();
        state.open(
            task(Some("我們明天開會"), "We have a meeting tomorrow."),
            t0,
        );
        let view = state.view(t0 + SLIDE_DURATION).unwrap();

        for (dark, visuals) in [
            (true, egui::Visuals::dark()),
            (false, egui::Visuals::light()),
        ] {
            let ctx = egui::Context::default();
            crate::ui::theme::apply(&ctx);
            ctx.set_visuals(visuals);
            let (_, texts) = render(&ctx, &view, Vec::new());
            let all: Vec<&str> = texts.iter().map(|(t, _)| t.as_str()).collect();
            assert!(all.contains(&"Ask AI"), "dark={dark}: {all:?}");
            assert!(all.contains(&"翻成英文"), "dark={dark}: {all:?}");
            assert!(
                all.contains(&"We have a meeting tomorrow."),
                "dark={dark}: {all:?}"
            );
            assert!(all.contains(&"Copy"), "dark={dark}: {all:?}");
            assert!(all.contains(&"×"), "dark={dark}: {all:?}");
        }
    }

    #[test]
    fn long_instruction_is_bounded_so_result_body_remains_visible() {
        let ctx = egui::Context::default();
        crate::ui::theme::apply(&ctx);
        let t0 = Instant::now();
        let long_instruction = (0..30)
            .map(|i| format!("Instruction step {i:02}: please consider this detail carefully"))
            .collect::<Vec<_>>()
            .join("\n");
        let mut state = ResultPopupState::default();
        state.open(
            TaskResult {
                action: Action::AskAi,
                instruction: long_instruction,
                selection: Some("Line A\nLine B\nLine C\nLine D\nLine E".into()),
                result: "Final AI answer.".into(),
            },
            t0,
        );
        state.toggle_selection();
        let view = state.view(t0 + SLIDE_DURATION).unwrap();

        let (_, texts) = render(&ctx, &view, Vec::new());
        let (_, result_rect) = texts
            .iter()
            .find(|(t, _)| t == "Final AI answer.")
            .expect("AI result body must remain visible despite long instruction");
        assert!(
            result_rect.top() >= 0.0 && result_rect.bottom() <= view.size.y,
            "result pushed outside card bounds: rect={result_rect:?}, size={:?}",
            view.size
        );
    }

    #[test]
    fn reopening_popup_resets_scroll_offset_to_top() {
        let ctx = egui::Context::default();
        crate::ui::theme::apply(&ctx);
        let t0 = Instant::now();
        let make_long = |tag: &str| {
            (0..40)
                .map(|i| format!("{tag} line {i:02}: detailed answer content"))
                .collect::<Vec<_>>()
                .join("\n")
        };
        let mut state = ResultPopupState::default();
        state.open(task(None, &make_long("First")), t0);
        let first_view = state.view(t0 + SLIDE_DURATION).unwrap();

        let (_, first_initial) = render(&ctx, &first_view, Vec::new());
        let initial_top = first_initial
            .iter()
            .find(|(t, _)| t.contains("First line 00:"))
            .expect("first result top line")
            .1
            .top();

        let scroll_pos = Pos2::new(first_view.size.x / 2.0, first_view.size.y - 40.0);
        let _ = render(
            &ctx,
            &first_view,
            vec![
                Event::PointerMoved(scroll_pos),
                Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: Vec2::new(0.0, -240.0),
                    modifiers: Modifiers::NONE,
                    phase: egui::TouchPhase::Move,
                    source: egui::MouseWheelSource::Trackpad,
                },
            ],
        );
        let (_, first_scrolled) = render(&ctx, &first_view, Vec::new());
        let scrolled_top = first_scrolled
            .iter()
            .find(|(t, _)| t.contains("First line 00:"))
            .expect("first result after scroll")
            .1
            .top();
        assert!(scrolled_top < initial_top);

        // Open a brand new result in the same egui context: scroll must reset to top.
        state.open(
            task(None, &make_long("Second")),
            t0 + Duration::from_secs(1),
        );
        let second_view = state
            .view(t0 + Duration::from_secs(1) + SLIDE_DURATION)
            .unwrap();
        let (_, second_initial) = render(&ctx, &second_view, Vec::new());
        let second_top = second_initial
            .iter()
            .find(|(t, _)| t.contains("Second line 00:"))
            .expect("second result top line")
            .1
            .top();
        assert!(
            (second_top - initial_top).abs() < 1.0,
            "expected fresh scroll top ({initial_top}), got {second_top} (previous scrolled={scrolled_top})"
        );
    }
}
