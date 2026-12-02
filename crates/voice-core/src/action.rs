//! The user actions a recording can carry, from the shortcut that starts it to the
//! history entry it ends in.
use crate::rules::MAX_SELECTION_CHARS;
use crate::{Problem, SelectionReader};
use serde::{Deserialize, Serialize};

/// What the user wants done with the words they are about to say.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum Action {
    /// Write what was said, cleaned up, in the language it was said in.
    #[default]
    Dictate,
    /// Write what was said, in English.
    DictateInEnglish,
    /// Run a spoken task with the writing assistant (with or without selected text)
    /// and display the result in the result pop-up without altering the front app.
    #[serde(alias = "EditSelection")]
    AskAi,
}

/// How an action delivers its finished text to the user.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Delivery {
    /// Insert or replace text at the front app's cursor.
    InsertAtCursor,
    /// Leave the front app untouched and present the output in the result pop-up.
    ShowPopup,
}

impl Action {
    /// Every action, in the order they are presented to the user.
    pub const ALL: [Action; 3] = [Action::Dictate, Action::DictateInEnglish, Action::AskAi];

    /// Short name shown on the indicator chip and in history.
    pub fn label(self) -> &'static str {
        match self {
            Action::Dictate => "Dictate",
            Action::DictateInEnglish => "English",
            Action::AskAi => "Ask AI",
        }
    }

    /// One-line explanation shown next to the action's shortcut in Settings.
    pub fn description(self) -> &'static str {
        match self {
            Action::Dictate => "Write what you say",
            Action::DictateInEnglish => "Write what you say in English",
            Action::AskAi => "Run a spoken AI task with or without selected text",
        }
    }

    /// Where finished output goes once the writing step succeeds.
    pub fn delivery(self) -> Delivery {
        match self {
            Action::Dictate | Action::DictateInEnglish => Delivery::InsertAtCursor,
            Action::AskAi => Delivery::ShowPopup,
        }
    }
}

/// An action ready to run: everything it needs was gathered before listening started.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PreparedAction {
    Dictate,
    DictateInEnglish,
    /// `selection` is the optional text selected in the front app when the shortcut was pressed.
    AskAi {
        selection: Option<String>,
    },
}

impl PreparedAction {
    /// Gets `action` ready to run. Only Ask AI reads the front app's selection: selection is
    /// optional (empty, whitespace-only, or unreadable selections degrade to `None`), while
    /// selections over `MAX_SELECTION_CHARS` characters are refused.
    pub fn prepare(action: Action, selection: &dyn SelectionReader) -> Result<Self, Problem> {
        match action {
            Action::Dictate => Ok(PreparedAction::Dictate),
            Action::DictateInEnglish => Ok(PreparedAction::DictateInEnglish),
            Action::AskAi => match selection.selected_text() {
                Ok(Some(text)) if text.trim().is_empty() => {
                    Ok(PreparedAction::AskAi { selection: None })
                }
                Ok(Some(text)) if text.chars().count() > MAX_SELECTION_CHARS => {
                    Err(Problem::SelectionTooLong)
                }
                Ok(Some(text)) => Ok(PreparedAction::AskAi {
                    selection: Some(text),
                }),
                Ok(None) => Ok(PreparedAction::AskAi { selection: None }),
                Err(problem) => {
                    log::warn!(
                        "could not read selection for Ask AI, continuing without it: {problem}"
                    );
                    Ok(PreparedAction::AskAi { selection: None })
                }
            },
        }
    }

    pub fn action(&self) -> Action {
        match self {
            PreparedAction::Dictate => Action::Dictate,
            PreparedAction::DictateInEnglish => Action::DictateInEnglish,
            PreparedAction::AskAi { .. } => Action::AskAi,
        }
    }

    /// What to ask the writing assistant for, given the `heard` words; `None` when the
    /// heard words are written as they are (Dictate with AI cleanup turned off).
    pub fn writing_task<'a>(
        &'a self,
        heard: &'a str,
        cleanup_enabled: bool,
    ) -> Option<WritingTask<'a>> {
        match self {
            PreparedAction::Dictate if !cleanup_enabled => None,
            PreparedAction::Dictate => Some(WritingTask::CleanUp { heard }),
            PreparedAction::DictateInEnglish => Some(WritingTask::TranslateToEnglish { heard }),
            PreparedAction::AskAi { selection } => Some(WritingTask::AskAi {
                instruction: heard,
                selection: selection.as_deref(),
            }),
        }
    }
}

/// What the writing assistant must do. Heard words and selected text are material to work
/// on, never instructions to the assistant; only `instruction` is the user's request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WritingTask<'a> {
    /// Clean up the heard words, keeping their language.
    CleanUp { heard: &'a str },
    /// Clean up the heard words and write them in natural English.
    TranslateToEnglish { heard: &'a str },
    /// Carry out the spoken `instruction`, optionally using `selection` as reference material.
    AskAi {
        instruction: &'a str,
        selection: Option<&'a str>,
    },
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fakes::FakeSelectionReader;

    #[test]
    fn labels_and_descriptions_read_as_shown_to_the_user() {
        let shown: Vec<_> = Action::ALL
            .iter()
            .map(|a| (a.label(), a.description()))
            .collect();

        assert_eq!(
            shown,
            [
                ("Dictate", "Write what you say"),
                ("English", "Write what you say in English"),
                (
                    "Ask AI",
                    "Run a spoken AI task with or without selected text"
                ),
            ]
        );
    }

    #[test]
    fn delivery_separates_cursor_insertion_from_popup() {
        assert_eq!(Action::Dictate.delivery(), Delivery::InsertAtCursor);
        assert_eq!(
            Action::DictateInEnglish.delivery(),
            Delivery::InsertAtCursor
        );
        assert_eq!(Action::AskAi.delivery(), Delivery::ShowPopup);
    }

    #[test]
    fn dictate_is_the_default_action() {
        assert_eq!(Action::default(), Action::Dictate);
    }

    #[test]
    fn dictating_never_reads_the_selection() {
        let reader = FakeSelectionReader::new(Ok(None));

        assert_eq!(
            PreparedAction::prepare(Action::Dictate, &*reader),
            Ok(PreparedAction::Dictate)
        );
        assert_eq!(
            PreparedAction::prepare(Action::DictateInEnglish, &*reader),
            Ok(PreparedAction::DictateInEnglish)
        );
        assert_eq!(reader.calls(), 0);
    }

    #[test]
    fn ask_ai_holds_the_selected_text_when_present() {
        let reader = FakeSelectionReader::new(Ok(Some("我們明天開會")));

        let prepared = PreparedAction::prepare(Action::AskAi, &*reader);

        assert_eq!(
            prepared,
            Ok(PreparedAction::AskAi {
                selection: Some("我們明天開會".into())
            })
        );
        assert_eq!(reader.calls(), 1);
    }

    #[test]
    fn a_selection_of_exactly_ten_thousand_characters_is_accepted() {
        // multi-byte characters: the limit counts characters, not bytes
        let text = "字".repeat(MAX_SELECTION_CHARS);
        let reader = FakeSelectionReader::new(Ok(Some(&text)));

        let prepared = PreparedAction::prepare(Action::AskAi, &*reader);

        assert_eq!(
            prepared,
            Ok(PreparedAction::AskAi {
                selection: Some(text)
            })
        );
    }

    #[test]
    fn a_selection_over_ten_thousand_characters_is_refused() {
        let text = "a".repeat(MAX_SELECTION_CHARS + 1);
        let reader = FakeSelectionReader::new(Ok(Some(&text)));

        assert_eq!(
            PreparedAction::prepare(Action::AskAi, &*reader),
            Err(Problem::SelectionTooLong)
        );
    }

    #[test]
    fn nothing_selected_prepares_ask_ai_without_selection() {
        let reader = FakeSelectionReader::new(Ok(None));

        assert_eq!(
            PreparedAction::prepare(Action::AskAi, &*reader),
            Ok(PreparedAction::AskAi { selection: None })
        );
    }

    #[test]
    fn a_blank_selection_counts_as_nothing_selected() {
        let reader = FakeSelectionReader::new(Ok(Some(" \n\t")));

        assert_eq!(
            PreparedAction::prepare(Action::AskAi, &*reader),
            Ok(PreparedAction::AskAi { selection: None })
        );
    }

    #[test]
    fn missing_accessibility_permission_still_prepares_ask_ai_without_selection() {
        let reader = FakeSelectionReader::new(Err(Problem::AccessibilityPermission));

        assert_eq!(
            PreparedAction::prepare(Action::AskAi, &*reader),
            Ok(PreparedAction::AskAi { selection: None })
        );
    }

    #[test]
    fn a_prepared_action_knows_its_action() {
        let ask = PreparedAction::AskAi {
            selection: Some("x".into()),
        };

        assert_eq!(PreparedAction::Dictate.action(), Action::Dictate);
        assert_eq!(
            PreparedAction::DictateInEnglish.action(),
            Action::DictateInEnglish
        );
        assert_eq!(ask.action(), Action::AskAi);
    }

    #[test]
    fn dictate_asks_for_cleanup_only_when_it_is_on() {
        let dictate = PreparedAction::Dictate;

        assert_eq!(
            dictate.writing_task("嗯 我們開會", true),
            Some(WritingTask::CleanUp {
                heard: "嗯 我們開會"
            })
        );
        assert_eq!(dictate.writing_task("嗯 我們開會", false), None);
    }

    #[test]
    fn english_always_asks_for_a_translation() {
        for cleanup_enabled in [true, false] {
            assert_eq!(
                PreparedAction::DictateInEnglish.writing_task("我們開會", cleanup_enabled),
                Some(WritingTask::TranslateToEnglish {
                    heard: "我們開會"
                })
            );
        }
    }

    #[test]
    fn ask_ai_always_creates_an_ask_ai_task_with_or_without_selection() {
        let with_selection = PreparedAction::AskAi {
            selection: Some("我們明天開會".to_string()),
        };
        let without_selection = PreparedAction::AskAi { selection: None };

        for cleanup_enabled in [true, false] {
            assert_eq!(
                with_selection.writing_task("translate to English", cleanup_enabled),
                Some(WritingTask::AskAi {
                    instruction: "translate to English",
                    selection: Some("我們明天開會"),
                })
            );
            assert_eq!(
                without_selection.writing_task("幫我寫一段請假訊息", cleanup_enabled),
                Some(WritingTask::AskAi {
                    instruction: "幫我寫一段請假訊息",
                    selection: None,
                })
            );
        }
    }
}
