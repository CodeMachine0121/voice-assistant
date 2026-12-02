//! The History window.
use crate::focus::FocusRequest;
use crate::history_view::{rows, HistoryRow, EMPTY_TEXT};
use crate::ui::theme::{
    card_frame, filter_chip, inset_frame, left_accent_bar, status_pill, subtle_button, Palette,
};
use crate::ui::{action_colour, follow_focus, OK_COLOUR};
use eframe::egui::{
    self, CornerRadius, Frame, Margin, RichText, ScrollArea, Sense, Stroke, TextEdit, Vec2,
    ViewportBuilder, ViewportId,
};
use std::time::{Duration, Instant};
use voice_core::{Action, History};

const COPIED_FEEDBACK: Duration = Duration::from_millis(1500);

#[derive(Clone, Default)]
struct HistoryUiState {
    query: String,
    filter: Option<Action>,
    copied: Option<(usize, Instant)>,
}

pub fn id() -> ViewportId {
    ViewportId::from_hash_of("history")
}

/// Draws the window; returns `true` when the user closed it.
pub fn show(
    ctx: &egui::Context,
    history: &History,
    focus: &mut FocusRequest,
    now: Instant,
) -> bool {
    let builder = ViewportBuilder::default()
        .with_title("Dictation History")
        .with_inner_size([560.0, 620.0])
        .with_min_inner_size([400.0, 300.0]);
    let mut closed = false;
    ctx.show_viewport_immediate(id(), builder, |ui, _| {
        if ui.ctx().input(|i| i.viewport().close_requested()) {
            closed = true;
        }
        follow_focus(ui.ctx(), closed, focus, now);
        let palette = Palette::from_ui(ui);
        egui::CentralPanel::default()
            .frame(Frame::NONE.fill(palette.canvas))
            .show(ui, |ui| draw(ui, &palette, history, now));
    });
    closed
}

fn draw(ui: &mut egui::Ui, palette: &Palette, history: &History, now: Instant) {
    let all_rows = rows(history);
    if all_rows.is_empty() {
        empty_state(ui, palette);
        return;
    }

    let state_id = ui.scope_id().with("history_ui_state");
    let mut state = ui
        .ctx()
        .data_mut(|d| d.get_temp::<HistoryUiState>(state_id))
        .unwrap_or_default();

    // Expire copied badge after feedback duration.
    if let Some((_, at)) = state.copied {
        let elapsed = now.saturating_duration_since(at);
        if elapsed >= COPIED_FEEDBACK {
            state.copied = None;
        } else {
            ui.ctx()
                .request_repaint_after(COPIED_FEEDBACK.saturating_sub(elapsed));
        }
    }

    let filtered: Vec<(usize, &HistoryRow)> = all_rows
        .iter()
        .enumerate()
        .filter(|(_, row)| matches_filter(row, state.filter, &state.query))
        .collect();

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
                let clear_width = if state.query.is_empty() { 0.0 } else { 28.0 };
                ui.add(
                    TextEdit::singleline(&mut state.query)
                        .hint_text("Search dictations…")
                        .desired_width((ui.available_width() - clear_width).max(120.0)),
                );
                if !state.query.is_empty() && subtle_button(ui, palette, "×").clicked() {
                    state.query.clear();
                }
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if filter_chip(ui, palette, "All", state.filter.is_none()).clicked() {
                    state.filter = None;
                }
                for action in Action::ALL {
                    let selected = state.filter == Some(action);
                    if filter_chip(ui, palette, action.label(), selected).clicked() {
                        state.filter = if selected { None } else { Some(action) };
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let count_text = match filtered.len() {
                        1 => "1 entry".to_string(),
                        n => format!("{n} entries"),
                    };
                    ui.label(
                        RichText::new(count_text)
                            .small()
                            .color(palette.text_secondary),
                    );
                });
            });
        });

    if filtered.is_empty() {
        no_matches_state(ui, palette, &mut state);
    } else {
        ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                Frame::NONE
                    .inner_margin(Margin::symmetric(18, 14))
                    .show(ui, |ui| {
                        for (pos, (original_idx, row)) in filtered.iter().enumerate() {
                            let is_copied =
                                state.copied.is_some_and(|(idx, _)| idx == *original_idx);
                            if entry_card(ui, palette, row, is_copied) {
                                ui.ctx().copy_text(row.result.clone());
                                state.copied = Some((*original_idx, now));
                                ui.ctx().request_repaint_after(COPIED_FEEDBACK);
                            }
                            if pos + 1 < filtered.len() {
                                ui.add_space(10.0);
                            }
                        }
                    });
            });
    }

    ui.ctx().data_mut(|d| d.insert_temp(state_id, state));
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
    ui.centered_and_justified(|ui| {
        ui.vertical_centered(|ui| {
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
                RichText::new("Hold Right ⌘ anywhere to start dictating.")
                    .small()
                    .color(palette.text_secondary),
            );
        });
    });
}

fn no_matches_state(ui: &mut egui::Ui, palette: &Palette, state: &mut HistoryUiState) {
    ui.centered_and_justified(|ui| {
        ui.vertical_centered(|ui| {
            ui.label(
                RichText::new("No matching dictations.")
                    .size(14.5)
                    .strong()
                    .color(palette.text_primary),
            );
            ui.add_space(8.0);
            if subtle_button(ui, palette, "Clear filters").clicked() {
                state.query.clear();
                state.filter = None;
            }
        });
    });
}

fn matches_filter(row: &HistoryRow, filter: Option<Action>, query: &str) -> bool {
    if let Some(action) = filter {
        if row.action != action {
            return false;
        }
    }
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return true;
    }
    row.result.to_lowercase().contains(&q)
        || row
            .instruction
            .as_ref()
            .is_some_and(|s| s.to_lowercase().contains(&q))
        || row
            .original
            .as_ref()
            .is_some_and(|s| s.to_lowercase().contains(&q))
        || row
            .heard
            .as_ref()
            .is_some_and(|s| s.to_lowercase().contains(&q))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_row(action: Action, result: &str, heard: Option<&str>) -> HistoryRow {
        HistoryRow {
            time: "2026-12-02 00:10".into(),
            action,
            chip: action.label(),
            result: result.into(),
            instruction: None,
            original: None,
            heard: heard.map(str::to_string),
        }
    }

    #[test]
    fn filter_matches_by_action_and_case_insensitive_query() {
        let row = sample_row(Action::Dictate, "Hello World", Some("um hello world"));
        assert!(matches_filter(&row, None, ""));
        assert!(matches_filter(&row, Some(Action::Dictate), "world"));
        assert!(!matches_filter(&row, Some(Action::EditSelection), "world"));
        assert!(matches_filter(&row, None, "UM HELLO"));
        assert!(!matches_filter(&row, None, "unrelated"));
    }
}
