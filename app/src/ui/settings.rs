//! The Settings window.
use crate::focus::FocusRequest;
use crate::model::{Notice, SettingsSession};
use crate::permissions_view::{self, Access};
use crate::settings_form::{
    assistant_choices, assistant_label, key_status_text, speech_model_choices, writing_use,
    CLEANUP_LABEL, SPEECH_GROUP, SPEECH_PRIVACY_NOTE, SPEECH_PURPOSE, WRITING_GROUP,
    WRITING_PURPOSE,
};
use crate::shortcut_names::key_caps;
use crate::tasks::ModelsState;
use crate::ui::theme::{
    card_frame, inset_frame, primary_button, row_divider, status_pill, subtle_button,
    toggle_switch, Palette,
};
use crate::ui::{action_colour, follow_focus, OK_COLOUR, PROBLEM_COLOUR};
use crate::wiring::Services;
use eframe::egui::{
    self, ComboBox, CornerRadius, Frame, Margin, RichText, ScrollArea, Stroke, TextEdit,
    ViewportBuilder, ViewportId,
};
use std::time::{Duration, Instant};
use voice_core::{Action, Shortcut, SpeechProvider};
use voice_stt::KeyStatus;

pub fn id() -> ViewportId {
    ViewportId::from_hash_of("settings")
}

/// Draws the window; returns `true` when the user closed it.
pub fn show(
    ctx: &egui::Context,
    session: &mut SettingsSession,
    services: &Services,
    focus: &mut FocusRequest,
    now: Instant,
) -> bool {
    let builder = ViewportBuilder::default()
        .with_title("Voice Assistant Settings")
        .with_inner_size([600.0, 760.0])
        .with_min_inner_size([480.0, 440.0]);
    let mut closed = false;
    ctx.show_viewport_immediate(id(), builder, |ui, _| {
        if ui.ctx().input(|i| i.viewport().close_requested()) {
            closed = true;
        }
        follow_focus(ui.ctx(), closed, focus, now);
        session.drain_tasks();
        let palette = Palette::from_ui(ui);
        egui::CentralPanel::default()
            .frame(Frame::NONE.fill(palette.canvas))
            .show(ui, |ui| draw(ui, session, services));
        // Permission status changes outside the app; look again now and then.
        ui.ctx().request_repaint_after(Duration::from_secs(1));
    });
    closed
}

fn draw(ui: &mut egui::Ui, session: &mut SettingsSession, services: &Services) {
    let palette = Palette::from_ui(ui);
    egui::Panel::bottom("settings_footer")
        .frame(
            Frame::NONE
                .fill(palette.card)
                .stroke(Stroke::new(1.0, palette.card_border))
                .inner_margin(Margin::symmetric(20, 12)),
        )
        .show(ui, |ui| footer(ui, &palette, session, services));

    ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            Frame::NONE
                .inner_margin(Margin::symmetric(20, 16))
                .show(ui, |ui| {
                    section(ui, &palette, "Shortcuts", None, |ui| {
                        shortcuts(ui, &palette)
                    });
                    section(ui, &palette, SPEECH_GROUP, Some(SPEECH_PURPOSE), |ui| {
                        speech_to_text(ui, &palette, session, services)
                    });
                    section(ui, &palette, WRITING_GROUP, Some(WRITING_PURPOSE), |ui| {
                        writing_assistant(ui, &palette, session, services)
                    });
                    section(ui, &palette, "Microphone", None, |ui| {
                        microphone(ui, &palette, session)
                    });
                    section(ui, &palette, "Dictionary", None, |ui| {
                        dictionary(ui, &palette, session)
                    });
                    section(ui, &palette, "Permissions", None, |ui| {
                        permissions(ui, &palette, session, services)
                    });
                });
        });
}

fn section(
    ui: &mut egui::Ui,
    palette: &Palette,
    title: &str,
    subtitle: Option<&str>,
    body: impl FnOnce(&mut egui::Ui),
) {
    ui.label(
        RichText::new(title)
            .size(14.5)
            .strong()
            .color(palette.text_primary),
    );
    if let Some(text) = subtitle {
        ui.add_space(2.0);
        ui.label(RichText::new(text).small().color(palette.text_secondary));
    }
    ui.add_space(8.0);
    card_frame(palette).show(ui, |ui| {
        ui.set_width(ui.available_width());
        body(ui);
    });
    ui.add_space(18.0);
}

/// Each action with its fixed shortcut. Only the right-hand modifier keys count.
fn shortcuts(ui: &mut egui::Ui, palette: &Palette) {
    for (idx, action) in Action::ALL.iter().enumerate() {
        if idx > 0 {
            row_divider(ui, palette);
        }
        let left_width = (ui.available_width() - 206.0).max(140.0);
        ui.horizontal(|ui| {
            let dot_colour = action_colour(*action);
            let (dot_rect, _) =
                ui.allocate_exact_size(egui::Vec2::new(8.0, 28.0), egui::Sense::hover());
            ui.painter().circle_filled(
                egui::pos2(dot_rect.center().x, dot_rect.top() + 9.0),
                3.5,
                dot_colour,
            );
            ui.add_space(2.0);
            ui.allocate_ui_with_layout(
                egui::Vec2::new(left_width, 0.0),
                egui::Layout::top_down(egui::Align::LEFT),
                |ui| {
                    ui.set_max_width(left_width);
                    ui.label(
                        RichText::new(action.label())
                            .strong()
                            .color(palette.text_primary),
                    );
                    ui.add(
                        egui::Label::new(
                            RichText::new(action.description())
                                .small()
                                .color(palette.text_secondary),
                        )
                        .wrap(),
                    );
                },
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                // Right to left: the last key first.
                for (i, key) in shortcut_keys(*action).iter().rev().enumerate() {
                    if i > 0 {
                        ui.label(RichText::new("+").small().color(palette.text_secondary));
                    }
                    key_cap(ui, palette, key);
                }
            });
        });
    }
    row_divider(ui, palette);
    ui.add(
        egui::Label::new(
            RichText::new(SHORTCUTS_NOTE)
                .small()
                .color(palette.text_secondary),
        )
        .wrap(),
    );
}

/// Under the shortcuts: why the left-hand keys do nothing.
pub const SHORTCUTS_NOTE: &str =
    "Only the right-hand ⌘, ⇧ and ⌥ keys count, so the left ones keep working as usual.";

/// The key caps of the shortcut of `action`.
fn shortcut_keys(action: Action) -> &'static [&'static str] {
    key_caps(Shortcut::for_action(action))
}

/// A key cap: one key of a shortcut drawn as a small rounded box.
fn key_cap(ui: &mut egui::Ui, palette: &Palette, key: &str) {
    Frame::NONE
        .fill(palette.control_bg)
        .stroke(Stroke::new(1.0, palette.control_border))
        .corner_radius(CornerRadius::same(5))
        .inner_margin(Margin::symmetric(7, 2))
        .show(ui, |ui| {
            ui.spacing_mut().interact_size.y = 0.0;
            ui.label(
                RichText::new(key)
                    .monospace()
                    .small()
                    .color(palette.text_primary),
            );
        });
}

fn microphone(ui: &mut egui::Ui, palette: &Palette, session: &mut SettingsSession) {
    let options = session.microphone_options();
    let selected = session
        .form
        .microphone
        .clone()
        .unwrap_or_else(|| "System default".to_string());
    choice_row(
        ui,
        palette,
        "Input device",
        "Microphone used while listening",
        |ui| {
            ComboBox::from_id_salt("microphone")
                .width(230.0)
                .selected_text(selected)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut session.form.microphone, None, "System default");
                    for name in options {
                        ui.selectable_value(&mut session.form.microphone, Some(name.clone()), name);
                    }
                });
        },
    );
}

/// The OpenAI model that turns the recording into words.
fn speech_to_text(
    ui: &mut egui::Ui,
    palette: &Palette,
    session: &mut SettingsSession,
    services: &Services,
) {
    speech_rows(ui, palette, session, services);
}

/// The model in the local AI app that works on the words, and what each action uses it for.
fn writing_assistant(
    ui: &mut egui::Ui,
    palette: &Palette,
    session: &mut SettingsSession,
    services: &Services,
) {
    inset_frame(palette).show(ui, |ui| {
        ui.set_width(ui.available_width());
        writing_uses(ui, palette, session);
    });
    ui.add_space(12.0);
    writing_rows(ui, palette, session, services);
}

/// One line per action: its name, its shortcut and what the writing model does for it.
fn writing_uses(ui: &mut egui::Ui, palette: &Palette, session: &SettingsSession) {
    for (idx, action) in Action::ALL.iter().enumerate() {
        if idx > 0 {
            ui.add_space(4.0);
        }
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(action.label())
                    .strong()
                    .color(palette.text_primary),
            );
            for key in shortcut_keys(*action) {
                key_cap(ui, palette, key);
            }
            ui.label(
                RichText::new(writing_use(*action, session.form.cleanup_enabled))
                    .small()
                    .color(palette.text_secondary),
            );
        });
    }
}

/// Local AI app address, writing model and the AI cleanup switch.
fn writing_rows(
    ui: &mut egui::Ui,
    palette: &Palette,
    session: &mut SettingsSession,
    services: &Services,
) {
    ui.label(
        RichText::new("Local AI app address")
            .strong()
            .color(palette.text_primary),
    );
    ui.label(
        RichText::new("OpenAI-compatible endpoint (e.g. LM Studio)")
            .small()
            .color(palette.text_secondary),
    );
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        let input_width = (ui.available_width() - 140.0).max(180.0);
        ui.add(
            TextEdit::singleline(&mut session.form.assistant_url)
                .hint_text("http://localhost:1234/v1")
                .desired_width(input_width),
        );
        let checking = session.tasks.models == ModelsState::Loading;
        if ui
            .add_enabled(!checking, egui::Button::new("Check connection"))
            .clicked()
        {
            session.refresh_models(services);
        }
    });

    let address = session.form.assistant_url.trim().to_string();
    if let Some(line) = session.tasks.models.connection_line(&address) {
        ui.add_space(4.0);
        let colour = match session.tasks.models {
            ModelsState::Failed(_) => PROBLEM_COLOUR,
            ModelsState::Loaded(_) => OK_COLOUR,
            _ => palette.text_secondary,
        };
        ui.add(egui::Label::new(RichText::new(line).small().color(colour)).wrap());
    }
    if let Some(warning) = session.form.address_warning() {
        ui.add_space(4.0);
        ui.add(egui::Label::new(RichText::new(warning).small().color(PROBLEM_COLOUR)).wrap());
    }

    row_divider(ui, palette);
    assistant_row(ui, palette, session, services);

    row_divider(ui, palette);
    let toggle_label_width = (ui.available_width() - 56.0).max(160.0);
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(
            egui::Vec2::new(toggle_label_width, 0.0),
            egui::Layout::top_down(egui::Align::LEFT),
            |ui| {
                ui.set_max_width(toggle_label_width);
                ui.add(
                    egui::Label::new(
                        RichText::new(CLEANUP_LABEL)
                            .strong()
                            .color(palette.text_primary),
                    )
                    .wrap(),
                );
            },
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            toggle_switch(ui, palette, &mut session.form.cleanup_enabled);
        });
    });
}

/// Label, description and a right-aligned choice with a refresh button.
fn model_row(
    ui: &mut egui::Ui,
    palette: &Palette,
    title: &str,
    description: &str,
    add_choice: impl FnOnce(&mut egui::Ui),
) -> bool {
    let mut refresh = false;
    let left_width = (ui.available_width() - 258.0).max(120.0);
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(
            egui::Vec2::new(left_width, 0.0),
            egui::Layout::top_down(egui::Align::LEFT),
            |ui| {
                ui.set_max_width(left_width);
                ui.label(RichText::new(title).strong().color(palette.text_primary));
                ui.add(
                    egui::Label::new(
                        RichText::new(description)
                            .small()
                            .color(palette.text_secondary),
                    )
                    .wrap(),
                );
            },
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            refresh = ui
                .add(egui::Button::new("⟳").min_size(egui::Vec2::new(28.0, 26.0)))
                .on_hover_text("Refresh")
                .clicked();
            add_choice(ui);
        });
    });
    refresh
}

/// Label and description on the left, `add_choice` right-aligned.
fn choice_row(
    ui: &mut egui::Ui,
    palette: &Palette,
    title: &str,
    description: &str,
    add_choice: impl FnOnce(&mut egui::Ui),
) {
    let left_width = (ui.available_width() - 240.0).max(120.0);
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(
            egui::Vec2::new(left_width, 0.0),
            egui::Layout::top_down(egui::Align::LEFT),
            |ui| {
                ui.set_max_width(left_width);
                ui.label(RichText::new(title).strong().color(palette.text_primary));
                ui.add(
                    egui::Label::new(
                        RichText::new(description)
                            .small()
                            .color(palette.text_secondary),
                    )
                    .wrap(),
                );
            },
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), add_choice);
    });
}

/// Speech provider, its speech model and key, and where recordings go.
fn speech_rows(
    ui: &mut egui::Ui,
    palette: &Palette,
    session: &mut SettingsSession,
    services: &Services,
) {
    let speech = &mut session.form.speech;
    choice_row(ui, palette, "Provider", "the service that listens", |ui| {
        ComboBox::from_id_salt("speech_provider")
            .width(220.0)
            .selected_text(speech.provider.label())
            .show_ui(ui, |ui| {
                for provider in SpeechProvider::ALL {
                    ui.selectable_value(&mut speech.provider, provider, provider.label());
                }
            });
    });
    row_divider(ui, palette);

    let choices = speech_model_choices(speech.provider, &speech.model);
    choice_row(
        ui,
        palette,
        "Speech model",
        "the provider's speech-to-text model",
        |ui| {
            ComboBox::from_id_salt("speech_model")
                .width(220.0)
                .selected_text(speech.model.clone())
                .show_ui(ui, |ui| {
                    for choice in choices {
                        let label = choice.clone();
                        ui.selectable_value(&mut speech.model, choice, label);
                    }
                });
        },
    );
    row_divider(ui, palette);

    let status = session.key_status;
    let can_remove = matches!(status, KeyStatus::Saved | KeyStatus::Unreadable);
    ui.label(
        RichText::new("OpenAI key")
            .strong()
            .color(palette.text_primary),
    );
    ui.add(
        egui::Label::new(
            RichText::new(key_status_text(status))
                .small()
                .color(palette.text_secondary),
        )
        .wrap(),
    );
    ui.add_space(6.0);
    let mut remove = false;
    ui.horizontal(|ui| {
        let remove_space = if can_remove { 104.0 } else { 0.0 };
        let input_width = (ui.available_width() - remove_space).max(160.0);
        ui.add(
            TextEdit::singleline(&mut session.form.new_key)
                .password(true)
                .hint_text(if can_remove {
                    "Type to replace"
                } else {
                    "sk-…"
                })
                .desired_width(input_width),
        );
        // A key that cannot be read can still be removed, so the user is never stuck.
        if can_remove {
            remove = subtle_button(ui, palette, "Remove key").clicked();
        }
    });
    if remove {
        session.remove_key(services);
    }
    row_divider(ui, palette);
    ui.label(
        RichText::new(SPEECH_PRIVACY_NOTE)
            .small()
            .color(palette.text_secondary),
    );
}

fn assistant_row(
    ui: &mut egui::Ui,
    palette: &Palette,
    session: &mut SettingsSession,
    services: &Services,
) {
    let listed = session.tasks.models.models().to_vec();
    let choices = assistant_choices(&listed, &session.form.assistant_model);
    let refresh = model_row(
        ui,
        palette,
        "Writing model",
        "the model loaded in the local AI app",
        |ui| {
            ComboBox::from_id_salt("assistant_model")
                .width(210.0)
                .selected_text(assistant_label(&session.form.assistant_model))
                .show_ui(ui, |ui| {
                    for choice in choices {
                        let label = assistant_label(&choice);
                        ui.selectable_value(&mut session.form.assistant_model, choice, label);
                    }
                });
        },
    );
    if refresh {
        session.refresh_models(services);
    }
    if let Some(note) = session.tasks.models.list_note() {
        ui.add_space(4.0);
        ui.label(RichText::new(note).small().color(palette.text_secondary));
    }
}

fn dictionary(ui: &mut egui::Ui, palette: &Palette, session: &mut SettingsSession) {
    ui.label(
        RichText::new("Words that must always be spelled exactly.")
            .small()
            .color(palette.text_secondary),
    );
    ui.add_space(6.0);
    let mut add = false;
    ui.horizontal(|ui| {
        let field = ui.add(
            TextEdit::singleline(&mut session.form.new_word)
                .hint_text("Add a word")
                .desired_width((ui.available_width() - 64.0).max(120.0)),
        );
        let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        add = ui.button("Add").clicked() || enter;
        if enter {
            field.request_focus();
        }
    });
    if add {
        session.form.add_word();
    }
    let mut remove = None;
    if !session.form.words().is_empty() {
        ui.add_space(6.0);
        for (idx, word) in session.form.words().iter().enumerate() {
            if idx > 0 {
                row_divider(ui, palette);
            }
            let word_width = (ui.available_width() - 88.0).max(120.0);
            ui.horizontal(|ui| {
                ui.allocate_ui_with_layout(
                    egui::Vec2::new(word_width, 0.0),
                    egui::Layout::top_down(egui::Align::LEFT),
                    |ui| {
                        ui.set_max_width(word_width);
                        ui.add(
                            egui::Label::new(RichText::new(word).color(palette.text_primary))
                                .wrap(),
                        );
                    },
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if subtle_button(ui, palette, "Remove").clicked() {
                        remove = Some(word.clone());
                    }
                });
            });
        }
    }
    if let Some(word) = remove {
        session.form.remove_word(&word);
    }
}

fn permissions(
    ui: &mut egui::Ui,
    palette: &Palette,
    session: &mut SettingsSession,
    services: &Services,
) {
    let rows = session
        .permissions
        .current(&services.permissions, Instant::now())
        .to_vec();
    for (idx, row) in rows.iter().enumerate() {
        if idx > 0 {
            row_divider(ui, palette);
        }
        let left_width = (ui.available_width() - 170.0).max(160.0);
        ui.horizontal(|ui| {
            ui.allocate_ui_with_layout(
                egui::Vec2::new(left_width, 0.0),
                egui::Layout::top_down(egui::Align::LEFT),
                |ui| {
                    ui.set_max_width(left_width);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(row.name).strong().color(palette.text_primary));
                        let colour = match row.access {
                            Access::Granted => OK_COLOUR,
                            Access::Denied => PROBLEM_COLOUR,
                            Access::NotAsked | Access::Unknown => palette.text_secondary,
                        };
                        status_pill(ui, palette, colour, row.status_text());
                    });
                    ui.add(
                        egui::Label::new(
                            RichText::new(row.why).small().color(palette.text_secondary),
                        )
                        .wrap(),
                    );
                },
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if subtle_button(ui, palette, row.button_text()).clicked() {
                    permissions_view::open_settings(&services.permissions, row);
                }
            });
        });
    }
}

fn footer(
    ui: &mut egui::Ui,
    palette: &Palette,
    session: &mut SettingsSession,
    services: &Services,
) {
    let notice_width = (ui.available_width() - 92.0).max(120.0);
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(
            egui::Vec2::new(notice_width, 0.0),
            egui::Layout::top_down(egui::Align::LEFT),
            |ui| {
                ui.set_max_width(notice_width);
                match &session.notice {
                    Some(Notice::Saved) if !session.is_dirty() => {
                        status_pill(ui, palette, OK_COLOUR, "Saved");
                    }
                    Some(Notice::Problem(message)) => {
                        ui.add(
                            egui::Label::new(RichText::new(message).color(PROBLEM_COLOUR)).wrap(),
                        );
                    }
                    _ => {
                        if let Some(problem) = session.form.address_problem() {
                            ui.add(
                                egui::Label::new(RichText::new(problem).color(PROBLEM_COLOUR))
                                    .wrap(),
                            );
                        }
                    }
                }
            },
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let enabled = session.can_save() && session.is_dirty();
            let button = if enabled {
                primary_button(palette, "Save")
            } else {
                egui::Button::new(RichText::new("Save").color(palette.text_secondary))
                    .fill(palette.control_bg)
                    .stroke(Stroke::new(1.0, palette.control_border))
                    .corner_radius(CornerRadius::same(7))
            };
            if ui.add_enabled(enabled, button).clicked() {
                session.save(services);
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wiring::testing::test_services;
    use eframe::egui::epaint::Shape;

    fn texts(shape: &Shape, out: &mut Vec<String>) {
        match shape {
            Shape::Text(text) => out.push(text.galley.text().to_string()),
            Shape::Vec(shapes) => shapes.iter().for_each(|s| texts(s, out)),
            _ => {}
        }
    }

    /// Everything the speech rows draw as text in one frame.
    fn drawn_speech_rows(session: &mut SettingsSession, services: &Services) -> Vec<String> {
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            let palette = Palette::from_ui(ui);
            speech_rows(ui, &palette, session, services);
        });
        // No renderer takes the font textures in a test.
        output.textures_delta.clear();
        let mut out = Vec::new();
        for clipped in &output.shapes {
            texts(&clipped.shape, &mut out);
        }
        out
    }

    #[test]
    fn speech_rows_show_openai_its_model_and_where_recordings_go() {
        let (services, _probe) = test_services();
        let mut session = SettingsSession::open(&services);

        let drawn = drawn_speech_rows(&mut session, &services);

        for expected in [
            "Provider",
            "OpenAI",
            "Speech model",
            "gpt-4o-transcribe",
            "OpenAI key",
            "No OpenAI key saved",
            "Recordings are sent to OpenAI to be turned into words.",
        ] {
            assert!(drawn.iter().any(|t| t == expected), "{expected}: {drawn:?}");
        }
        assert!(!drawn.iter().any(|t| t == "Remove key"), "{drawn:?}");
    }

    #[test]
    fn a_saved_key_can_be_removed_and_is_never_drawn() {
        let (services, _probe) = test_services();
        services.speech_key.save("sk-secret").unwrap();
        let mut session = SettingsSession::open(&services);

        let drawn = drawn_speech_rows(&mut session, &services);

        assert!(drawn.iter().any(|t| t == "OpenAI key saved"), "{drawn:?}");
        assert!(drawn.iter().any(|t| t == "Remove key"), "{drawn:?}");
        assert!(!drawn.iter().any(|t| t.contains("sk-secret")), "{drawn:?}");
    }

    /// Everything the whole window draws as text in one frame, top to bottom.
    fn drawn_window(session: &mut SettingsSession, services: &Services) -> Vec<String> {
        let ctx = egui::Context::default();
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(600.0, 4_000.0),
            )),
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| draw(ui, session, services));
        output.textures_delta.clear();
        let mut drawn = Vec::new();
        for clipped in &output.shapes {
            texts(&clipped.shape, &mut drawn);
        }
        drawn
    }

    fn position(drawn: &[String], text: &str) -> usize {
        drawn
            .iter()
            .position(|t| t == text)
            .unwrap_or_else(|| panic!("{text} not drawn: {drawn:?}"))
    }

    #[test]
    fn the_shortcuts_group_shows_the_three_fixed_right_hand_shortcuts() {
        let (services, _probe) = test_services();
        let mut session = SettingsSession::open(&services);

        let drawn = drawn_window(&mut session, &services);

        let start = position(&drawn, "Shortcuts") + 1;
        let end = position(&drawn, SPEECH_GROUP);
        let d = |a: Action| a.description().to_string();
        let expected: Vec<String> = [
            "Dictate".to_string(),
            d(Action::Dictate),
            "Right ⌘".into(),
            "English".into(),
            d(Action::DictateInEnglish),
            // Drawn right to left: the last key first.
            "Right ⇧".into(),
            "+".into(),
            "Right ⌘".into(),
            "Edit".into(),
            d(Action::EditSelection),
            "Space".into(),
            "+".into(),
            "Right ⌥".into(),
            SHORTCUTS_NOTE.into(),
        ]
        .into();
        assert_eq!(
            drawn[start..end],
            expected,
            "nothing to pick, just the keys"
        );
    }

    #[test]
    fn speech_and_writing_models_are_in_separate_groups() {
        let (services, _probe) = test_services();
        let mut session = SettingsSession::open(&services);

        let drawn = drawn_window(&mut session, &services);

        let speech = position(&drawn, SPEECH_GROUP);
        let writing = position(&drawn, WRITING_GROUP);
        let next = position(&drawn, "Microphone");
        assert!(speech < writing && writing < next, "{drawn:?}");
        for row in [
            SPEECH_PURPOSE,
            "Provider",
            "Speech model",
            "OpenAI key",
            SPEECH_PRIVACY_NOTE,
        ] {
            let at = position(&drawn, row);
            assert!(speech < at && at < writing, "{row} is not under speech");
        }
        for row in [
            WRITING_PURPOSE,
            "Local AI app address",
            "Check connection",
            "Writing model",
            CLEANUP_LABEL,
        ] {
            let at = position(&drawn, row);
            assert!(writing < at && at < next, "{row} is not under writing");
        }
        assert!(!drawn.iter().any(|t| t.contains("AI models")), "{drawn:?}");
    }

    #[test]
    fn the_writing_group_lists_what_each_action_uses_it_for() {
        let (services, _probe) = test_services();
        let mut session = SettingsSession::open(&services);
        session.form.cleanup_enabled = true;

        let drawn = drawn_window(&mut session, &services);

        let writing = position(&drawn, WRITING_GROUP);
        let under_writing = &drawn[writing..];
        for action in Action::ALL {
            let name = position(under_writing, action.label());
            let caps = shortcut_keys(action);
            let used_for = position(under_writing, writing_use(action, true));
            assert!(name < used_for, "{action:?}: {under_writing:?}");
            for (offset, key) in caps.iter().enumerate() {
                assert_eq!(&under_writing[name + 1 + offset], key, "{action:?}");
            }
        }
    }

    #[test]
    fn turning_ai_cleanup_off_shows_dictate_does_not_use_the_writing_model() {
        let (services, _probe) = test_services();
        let mut session = SettingsSession::open(&services);
        session.form.cleanup_enabled = false;

        let drawn = drawn_window(&mut session, &services);

        position(&drawn, writing_use(Action::Dictate, false));
        assert!(!drawn
            .iter()
            .any(|t| t == writing_use(Action::Dictate, true)));
    }

    #[test]
    fn the_settings_window_no_longer_offers_a_built_in_speech_model() {
        let (services, _probe) = test_services();
        let mut session = SettingsSession::open(&services);

        let drawn = drawn_window(&mut session, &services);

        // The whole window was drawn, from the speech rows down to the permissions.
        for expected in ["OpenAI", "Writing model", "Permissions", "Save"] {
            assert!(drawn.iter().any(|t| t == expected), "{expected}: {drawn:?}");
        }
        for gone in ["Built-in", "Download", "model file", "default location"] {
            assert!(!drawn.iter().any(|t| t.contains(gone)), "{gone}: {drawn:?}");
        }
    }

    #[test]
    fn drawing_frames_does_not_read_the_key_store_again() {
        let (services, probe) = test_services();
        let mut session = SettingsSession::open(&services);
        let reads_on_open = probe.key_reads();

        for _ in 0..5 {
            drawn_speech_rows(&mut session, &services);
        }

        assert_eq!(reads_on_open, 1);
        assert_eq!(probe.key_reads(), 1);
    }

    #[test]
    fn a_key_that_cannot_be_read_is_reported_and_can_be_removed() {
        let (services, probe) = test_services();
        services.speech_key.save("sk-secret").unwrap();
        probe.fail_key_reading("access denied");
        let mut session = SettingsSession::open(&services);

        let drawn = drawn_speech_rows(&mut session, &services);

        assert!(
            drawn
                .iter()
                .any(|t| t == "Couldn't read the OpenAI key from the Keychain"),
            "{drawn:?}"
        );
        assert!(drawn.iter().any(|t| t == "Remove key"), "{drawn:?}");
    }

    #[test]
    fn a_typed_key_is_drawn_hidden() {
        let (services, _probe) = test_services();
        let mut session = SettingsSession::open(&services);
        session.form.new_key = "sk-typed".into();

        let drawn = drawn_speech_rows(&mut session, &services);

        assert!(!drawn.iter().any(|t| t.contains("sk-typed")), "{drawn:?}");
    }

    fn text_rects(shape: &Shape, out: &mut Vec<(String, egui::Rect)>) {
        match shape {
            Shape::Text(text) => out.push((
                text.galley.text().to_string(),
                text.galley.rect.translate(text.pos.to_vec2()),
            )),
            Shape::Vec(shapes) => shapes.iter().for_each(|s| text_rects(s, out)),
            _ => {}
        }
    }

    fn drawn_rects_at_width(
        width: f32,
        session: &mut SettingsSession,
        services: &Services,
    ) -> Vec<(String, egui::Rect)> {
        let ctx = egui::Context::default();
        crate::ui::theme::apply(&ctx);
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(width, 4_000.0),
            )),
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| draw(ui, session, services));
        output.textures_delta.clear();
        let mut out = Vec::new();
        for clipped in &output.shapes {
            text_rects(&clipped.shape, &mut out);
        }
        out
    }

    #[test]
    fn footer_keeps_save_button_inside_min_width_with_long_error() {
        let (services, _probe) = test_services();
        let mut session = SettingsSession::open(&services);
        session.notice = Some(Notice::Problem(
            "Couldn't save the OpenAI key to the macOS Keychain because access was denied by the user."
                .into(),
        ));

        let rects = drawn_rects_at_width(480.0, &mut session, &services);
        let (_, save_rect) = rects
            .iter()
            .find(|(t, _)| t == "Save")
            .expect("Save button drawn");
        assert!(
            save_rect.right() <= 480.0,
            "Save button pushed outside 480px viewport: {save_rect:?}"
        );
    }

    #[test]
    fn saved_key_and_permissions_fit_within_min_width_without_overlap() {
        let (services, _probe) = test_services();
        services.speech_key.save("sk-secret").unwrap();
        let mut session = SettingsSession::open(&services);

        let rects = drawn_rects_at_width(480.0, &mut session, &services);
        for (text, rect) in &rects {
            assert!(
                rect.right() <= 480.0,
                "text {text:?} overflowed 480px viewport: {rect:?}"
            );
        }
        if let (Some((_, status_rect)), Some((_, button_rect))) = (
            rects.iter().find(|(t, _)| t == "Check in System Settings"),
            rects.iter().rfind(|(t, _)| t == "Open System Settings"),
        ) {
            assert!(
                !status_rect.intersects(*button_rect),
                "permission status pill overlapped action button: status={status_rect:?}, button={button_rect:?}"
            );
        }
    }
}
