//! The History window.
use crate::focus::FocusRequest;
use crate::history_view::{HistoryRow, HistoryViewModel, EMPTY_TEXT};
use crate::ui::theme::{
    card_frame, filter_chip, inset_frame, left_accent_bar, status_pill, subtle_button, Palette,
};
use crate::ui::{action_colour, show_window, OK_COLOUR};
use eframe::egui::{
    self, CornerRadius, Frame, Margin, RichText, ScrollArea, Sense, Stroke, TextEdit, Vec2,
    ViewportBuilder, ViewportId,
};
use std::time::Instant;
use voice_core::{Action, History};

pub fn id() -> ViewportId {
    ViewportId::from_hash_of("history")
}

/// Draws the window; returns `true` when the user closed it.
pub fn show(
    ctx: &egui::Context,
    history: &History,
    view_model: &mut HistoryViewModel,
    focus: &mut FocusRequest,
    now: Instant,
) -> bool {
    let builder = ViewportBuilder::default()
        .with_title("Dictation History")
        .with_inner_size([560.0, 620.0])
        .with_min_inner_size([400.0, 300.0]);
    show_window(ctx, id(), builder, focus, now, |ui, palette| {
        draw(ui, palette, history, view_model, now);
    })
}

fn draw(
    ui: &mut egui::Ui,
    palette: &Palette,
    history: &History,
    view_model: &mut HistoryViewModel,
    now: Instant,
) {
    if history.entries().is_empty() {
        empty_state(ui, palette);
        return;
    }

    if let Some(remaining) = view_model.poll_copied(now) {
        ui.ctx().request_repaint_after(remaining);
    }

    let filtered = view_model.filtered_rows(history);

    // Top header with search bar and action filter chips.
    egui::Panel::top("history_header")
        .frame(
            Frame::NONE
                .fill(palette.card)
                .stroke(Stroke::new(1.0, palette.card_border))
                .inner_margin(Margin::symmetric(18, 12)),
        )
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let clear_width = if view_model.query.is_empty() {
                    0.0
                } else {
                    36.0
                };
                ui.add(
                    TextEdit::singleline(&mut view_model.query)
                        .hint_text("Search dictations…")
                        .desired_width((ui.available_width() - clear_width).max(120.0)),
                );
                if !view_model.query.is_empty() {
                    let clear_btn =
                        egui::Button::new(RichText::new("×").small().color(palette.text_primary))
                            .fill(palette.control_bg)
                            .stroke(Stroke::new(1.0, palette.control_border))
                            .corner_radius(CornerRadius::same(6))
                            .min_size(Vec2::new(26.0, 26.0));
                    if ui.add(clear_btn).on_hover_text("Clear search").clicked() {
                        view_model.query.clear();
                    }
                }
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if filter_chip(ui, palette, "All", view_model.filter.is_none()).clicked() {
                    view_model.filter = None;
                }
                for action in Action::ALL {
                    let selected = view_model.filter == Some(action);
                    if filter_chip(ui, palette, action.label(), selected).clicked() {
                        view_model.toggle_filter(action);
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new(HistoryViewModel::count_label(filtered.len()))
                            .small()
                            .color(palette.text_secondary),
                    );
                });
            });
        });

    if filtered.is_empty() {
        no_matches_state(ui, palette, view_model);
    } else {
        ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                Frame::NONE
                    .inner_margin(Margin::symmetric(18, 14))
                    .show(ui, |ui| {
                        for (pos, row) in filtered.iter().enumerate() {
                            let is_copied = view_model.is_copied(&row.key);
                            if entry_card(ui, palette, row, is_copied) {
                                ui.ctx().copy_text(row.result.clone());
                                let feedback = view_model.mark_copied(row.key.clone(), now);
                                ui.ctx().request_repaint_after(feedback);
                            }
                            if pos + 1 < filtered.len() {
                                ui.add_space(10.0);
                            }
                        }
                    });
            });
    }
}

fn entry_card(ui: &mut egui::Ui, palette: &Palette, row: &HistoryRow, copied: bool) -> bool {
    let mut copy_clicked = false;
    let accent = action_colour(row.action);

    card_frame(palette).show(ui, |ui| {
        ui.set_width(ui.available_width());

        // Top metadata row: action badge, timestamp, copy action.
        ui.horizontal(|ui| {
            status_pill(ui, palette, accent, row.chip);
            ui.add_space(2.0);
            ui.label(
                RichText::new(&row.time)
                    .small()
                    .color(palette.text_secondary),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if copied {
                    status_pill(ui, palette, OK_COLOUR, "Copied");
                } else if subtle_button(ui, palette, "Copy").clicked() {
                    copy_clicked = true;
                }
            });
        });

        ui.add_space(10.0);

        // Primary transcribed / polished result.
        ui.label(
            RichText::new(&row.result)
                .size(14.5)
                .color(palette.text_primary),
        );

        // Secondary details (instruction, original selection, or raw heard words).
        let has_details =
            row.instruction.is_some() || row.original.is_some() || row.heard.is_some();
        if has_details {
            ui.add_space(10.0);
            let inset_resp = inset_frame(palette).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.add_space(6.0);
                    ui.vertical(|ui| {
                        if let Some(instruction) = &row.instruction {
                            ui.label(
                                RichText::new(format!("Instruction: {instruction}"))
                                    .small()
                                    .color(palette.text_primary),
                            );
                        }
                        if let Some(original) = &row.original {
                            if row.instruction.is_some() {
                                ui.add_space(3.0);
                            }
                            ui.label(
                                RichText::new(format!("Original: {original}"))
                                    .small()
                                    .color(palette.text_secondary),
                            );
                        }
                        if let Some(heard) = &row.heard {
                            ui.label(
                                RichText::new(format!("Heard: {heard}"))
                                    .small()
                                    .color(palette.text_secondary),
                            );
                        }
                    });
                });
            });
            let inner_rect = inset_resp.response.rect.shrink2(Vec2::new(6.0, 6.0));
            left_accent_bar(ui.painter(), inner_rect, accent);
        }
    });

    copy_clicked
}

fn empty_state(ui: &mut egui::Ui, palette: &Palette) {
    let top_pad = ((ui.available_height() - 110.0) * 0.44).max(24.0);
    ui.vertical_centered(|ui| {
        ui.add_space(top_pad);
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(48.0), Sense::hover());
        let painter = ui.painter();
        painter.circle_filled(rect.center(), 24.0, palette.card);
        painter.circle_stroke(rect.center(), 24.0, Stroke::new(1.0, palette.card_border));
        // Simple vector microphone capsule.
        let c = rect.center();
        let capsule =
            egui::Rect::from_center_size(egui::pos2(c.x, c.y - 3.0), Vec2::new(8.0, 14.0));
        painter.rect_filled(capsule, CornerRadius::same(4), palette.text_secondary);
        painter.line_segment(
            [egui::pos2(c.x, c.y + 7.0), egui::pos2(c.x, c.y + 11.0)],
            Stroke::new(1.5, palette.text_secondary),
        );
        painter.line_segment(
            [
                egui::pos2(c.x - 5.0, c.y + 11.0),
                egui::pos2(c.x + 5.0, c.y + 11.0),
            ],
            Stroke::new(1.5, palette.text_secondary),
        );

        ui.add_space(12.0);
        ui.label(
            RichText::new(EMPTY_TEXT)
                .size(15.0)
                .strong()
                .color(palette.text_primary),
        );
        ui.add_space(4.0);
        ui.label(
            RichText::new(HistoryViewModel::empty_hint())
                .small()
                .color(palette.text_secondary),
        );
    });
}

fn no_matches_state(ui: &mut egui::Ui, palette: &Palette, view_model: &mut HistoryViewModel) {
    let top_pad = ((ui.available_height() - 64.0) * 0.44).max(24.0);
    ui.vertical_centered(|ui| {
        ui.add_space(top_pad);
        ui.label(
            RichText::new("No matching dictations.")
                .size(14.5)
                .strong()
                .color(palette.text_primary),
        );
        ui.add_space(8.0);
        if subtle_button(ui, palette, "Clear filters").clicked() {
            view_model.clear_filters();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history_view::EntryKey;
    use std::time::Duration;

    fn text_rects(shape: &egui::epaint::Shape, out: &mut Vec<(String, egui::Rect)>) {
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

    fn run_history_frame(
        ctx: &egui::Context,
        size: Vec2,
        history: &History,
        view_model: &mut HistoryViewModel,
        now: Instant,
    ) -> Vec<(String, egui::Rect)> {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| {
            let palette = Palette::from_ui(ui);
            egui::CentralPanel::default()
                .frame(Frame::NONE.fill(palette.canvas))
                .show(ui, |ui| draw(ui, &palette, history, view_model, now));
        });
        output.textures_delta.clear();
        let mut out = Vec::new();
        for clipped in &output.shapes {
            text_rects(&clipped.shape, &mut out);
        }
        out
    }

    #[test]
    fn empty_state_is_vertically_centered() {
        let ctx = egui::Context::default();
        crate::ui::theme::apply(&ctx);
        let mut vm = HistoryViewModel::default();
        let rects = run_history_frame(
            &ctx,
            Vec2::new(560.0, 620.0),
            &History::default(),
            &mut vm,
            Instant::now(),
        );
        let (_, rect) = rects
            .iter()
            .find(|(t, _)| t == EMPTY_TEXT)
            .expect("empty text drawn");
        assert!(
            rect.top() > 150.0 && rect.bottom() < 470.0,
            "expected vertically centered empty state, got {rect:?}"
        );
    }

    #[test]
    fn search_clear_button_stays_within_min_window_width() {
        use chrono::TimeZone;
        use voice_core::HistoryEntry;

        let ctx = egui::Context::default();
        crate::ui::theme::apply(&ctx);
        let mut vm = HistoryViewModel::default();
        vm.query = "hello".into();
        let history = History::from(vec![HistoryEntry {
            at: chrono::Local
                .with_ymd_and_hms(2026, 12, 2, 9, 0, 0)
                .unwrap(),
            action: Action::Dictate,
            raw: "hello".into(),
            original: None,
            polished: "Hello.".into(),
        }]);
        let rects = run_history_frame(
            &ctx,
            Vec2::new(400.0, 400.0),
            &history,
            &mut vm,
            Instant::now(),
        );
        let (_, clear_rect) = rects
            .iter()
            .find(|(t, _)| t == "×")
            .expect("clear button drawn");
        assert!(
            clear_rect.right() <= 400.0,
            "clear button overflowed min viewport width: {clear_rect:?}"
        );
    }

    #[test]
    fn copied_badge_follows_entry_identity_when_new_entry_arrives() {
        use chrono::TimeZone;
        use voice_core::HistoryEntry;

        let ctx = egui::Context::default();
        crate::ui::theme::apply(&ctx);
        let now = Instant::now();
        let older = HistoryEntry {
            at: chrono::Local
                .with_ymd_and_hms(2026, 12, 2, 9, 0, 0)
                .unwrap(),
            action: Action::Dictate,
            raw: "first".into(),
            original: None,
            polished: "First entry.".into(),
        };
        let newer = HistoryEntry {
            at: chrono::Local
                .with_ymd_and_hms(2026, 12, 2, 9, 1, 0)
                .unwrap(),
            action: Action::Dictate,
            raw: "second".into(),
            original: None,
            polished: "Second entry.".into(),
        };
        let mut vm = HistoryViewModel::default();
        vm.mark_copied(EntryKey::from_entry(&older), now);
        // Newest-first: `newer` is at index 0, `older` shifted to index 1.
        let history = History::from(vec![newer, older]);
        let rects = run_history_frame(
            &ctx,
            Vec2::new(560.0, 620.0),
            &history,
            &mut vm,
            now + Duration::from_millis(200),
        );
        let (_, copied_rect) = rects
            .iter()
            .find(|(t, _)| t == "Copied")
            .expect("Copied badge drawn");
        let (_, newer_rect) = rects
            .iter()
            .find(|(t, _)| t == "Second entry.")
            .expect("newer entry drawn");
        let (_, older_rect) = rects
            .iter()
            .find(|(t, _)| t == "First entry.")
            .expect("older entry drawn");
        // The "Copied" badge belongs to `older`, so it appears below `newer`'s body
        // and above `older`'s body.
        assert!(
            copied_rect.top() > newer_rect.bottom() && copied_rect.bottom() < older_rect.top(),
            "Copied badge shifted to wrong entry: copied={copied_rect:?}, newer={newer_rect:?}, older={older_rect:?}"
        );
    }
}
