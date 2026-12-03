//! View-model for the History window: row projection, search/action filtering,
//! entry identity, and copied-badge expiry.
use crate::result_popup::COPIED_FEEDBACK;
use crate::settings_form::action_key_caps;
use chrono::{DateTime, Local};
use std::time::{Duration, Instant};
use voice_core::{Action, History, HistoryEntry};

pub const EMPTY_TEXT: &str = "No dictations yet.";
/// Longest stretch of the original text an Edit entry shows.
pub const ORIGINAL_PREVIEW_CHARS: usize = 120;

/// Stable identity for one history entry so UI feedback stays attached when new
/// entries arrive at the top of the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntryKey {
    at: DateTime<Local>,
    action: Action,
    result: String,
}

impl EntryKey {
    pub fn from_entry(entry: &HistoryEntry) -> Self {
        Self {
            at: entry.at,
            action: entry.action,
            result: entry.polished.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryRow {
    pub key: EntryKey,
    pub time: String,
    pub action: Action,
    /// Text of the action chip.
    pub chip: &'static str,
    /// What the action wrote; Copy copies this.
    pub result: String,
    /// Ask AI: the spoken instruction.
    pub instruction: Option<String>,
    /// Ask AI: the selected text before the change, shortened for display.
    pub original: Option<String>,
    /// Dictate and English: the heard words, when they say something the result
    /// does not (otherwise the window shows the text only once).
    pub heard: Option<String>,
}

impl HistoryRow {
    fn matches(&self, filter: Option<Action>, normalized_query: &str) -> bool {
        if let Some(action) = filter {
            if self.action != action {
                return false;
            }
        }
        if normalized_query.is_empty() {
            return true;
        }
        self.result.to_lowercase().contains(normalized_query)
            || self
                .instruction
                .as_ref()
                .is_some_and(|s| s.to_lowercase().contains(normalized_query))
            || self
                .original
                .as_ref()
                .is_some_and(|s| s.to_lowercase().contains(normalized_query))
            || self
                .heard
                .as_ref()
                .is_some_and(|s| s.to_lowercase().contains(normalized_query))
    }
}

/// Interactive state of the History window: search query, action filter, and copied badge.
#[derive(Debug, Clone, Default)]
pub struct HistoryViewModel {
    pub query: String,
    pub filter: Option<Action>,
    copied: Option<(EntryKey, Instant)>,
}

impl HistoryViewModel {
    /// Clears an expired copied badge and returns how soon the active badge expires, if any.
    pub fn poll_copied(&mut self, now: Instant) -> Option<Duration> {
        let (_, at) = self.copied.as_ref()?;
        let elapsed = now.saturating_duration_since(*at);
        if elapsed >= COPIED_FEEDBACK {
            self.copied = None;
            None
        } else {
            Some(COPIED_FEEDBACK.saturating_sub(elapsed))
        }
    }

    /// Rows matching the current search query and action filter, newest first.
    pub fn filtered_rows(&self, history: &History) -> Vec<HistoryRow> {
        let normalized_query = self.query.trim().to_lowercase();
        rows(history)
            .into_iter()
            .filter(|row| row.matches(self.filter, &normalized_query))
            .collect()
    }

    /// Toggles `action` as the active filter (clicking the selected chip clears it).
    pub fn toggle_filter(&mut self, action: Action) {
        self.filter = if self.filter == Some(action) {
            None
        } else {
            Some(action)
        };
    }

    pub fn clear_filters(&mut self) {
        self.query.clear();
        self.filter = None;
    }

    /// Marks `key` as copied at `now` and returns how long the confirmation badge stays shown.
    pub fn mark_copied(&mut self, key: EntryKey, now: Instant) -> Duration {
        self.copied = Some((key, now));
        COPIED_FEEDBACK
    }

    pub fn is_copied(&self, key: &EntryKey) -> bool {
        self.copied.as_ref().is_some_and(|(k, _)| k == key)
    }

    /// Hint shown under the empty-history message, derived from the Dictate shortcut.
    pub fn empty_hint() -> String {
        format!(
            "Tap {} anywhere to start dictating.",
            action_key_caps(Action::Dictate).join(" + ")
        )
    }

    pub fn count_label(count: usize) -> String {
        match count {
            1 => "1 entry".to_string(),
            n => format!("{n} entries"),
        }
    }
}

pub fn format_time(at: &DateTime<Local>) -> String {
    at.format("%Y-%m-%d %H:%M").to_string()
}

/// `text` cut to `max_chars` characters with an ellipsis when it is longer.
pub fn truncate(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_string();
    }
    let mut short: String = text.chars().take(max_chars).collect();
    short.push('…');
    short
}

/// Newest first, as stored.
pub fn rows(history: &History) -> Vec<HistoryRow> {
    history
        .entries()
        .iter()
        .map(|e| {
            let ask_ai = e.action == Action::AskAi;
            HistoryRow {
                key: EntryKey::from_entry(e),
                time: format_time(&e.at),
                action: e.action,
                chip: e.action.label(),
                result: e.polished.clone(),
                instruction: ask_ai.then(|| e.raw.clone()),
                original: e
                    .original
                    .as_ref()
                    .filter(|_| ask_ai)
                    .map(|o| truncate(o, ORIGINAL_PREVIEW_CHARS)),
                heard: (!ask_ai && e.raw.trim() != e.polished.trim()).then(|| e.raw.clone()),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    use voice_core::HistoryEntry;

    fn entry(hour: u32, raw: &str, polished: &str) -> HistoryEntry {
        HistoryEntry {
            at: Local.with_ymd_and_hms(2026, 11, 22, hour, 5, 0).unwrap(),
            action: Action::Dictate,
            raw: raw.into(),
            original: None,
            polished: polished.into(),
        }
    }

    fn ask_ai(instruction: &str, original: Option<&str>, result: &str) -> HistoryEntry {
        HistoryEntry {
            action: Action::AskAi,
            original: original.map(str::to_string),
            ..entry(9, instruction, result)
        }
    }

    #[test]
    fn empty_history_has_no_rows() {
        assert!(rows(&History::default()).is_empty());
        assert_eq!(EMPTY_TEXT, "No dictations yet.");
        assert_eq!(
            HistoryViewModel::empty_hint(),
            "Tap Right ⌘ anywhere to start dictating."
        );
    }

    #[test]
    fn rows_keep_the_stored_newest_first_order() {
        let history = History::from(vec![entry(10, "r2", "p2"), entry(9, "r1", "p1")]);
        let rows = rows(&history);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].result, "p2");
        assert_eq!(rows[1].result, "p1");
    }

    #[test]
    fn dictate_row_shows_time_result_and_heard_words() {
        let history = History::from(vec![entry(9, "um hello", "Hello.")]);
        let row = &rows(&history)[0];
        assert_eq!(row.time, "2026-11-22 09:05");
        assert_eq!(row.chip, "Dictate");
        assert_eq!(row.result, "Hello.");
        assert_eq!(row.heard.as_deref(), Some("um hello"));
        assert_eq!(row.instruction, None);
        assert_eq!(row.original, None);
    }

    #[test]
    fn identical_heard_words_are_not_repeated() {
        let history = History::from(vec![entry(9, " Hello. ", "Hello.")]);
        assert_eq!(rows(&history)[0].heard, None);
    }

    #[test]
    fn an_english_entry_is_marked_english_and_shows_the_heard_words() {
        let mut e = entry(9, "我們開會", "We have a meeting.");
        e.action = Action::DictateInEnglish;
        let row = &rows(&History::from(vec![e]))[0];
        assert_eq!(row.chip, "English");
        assert_eq!(row.action, Action::DictateInEnglish);
        assert_eq!(row.heard.as_deref(), Some("我們開會"));
        assert_eq!(row.result, "We have a meeting.");
    }

    #[test]
    fn an_ask_ai_entry_with_selection_shows_instruction_original_and_result() {
        let history = History::from(vec![ask_ai(
            "translate to English",
            Some("我們明天開會"),
            "We have a meeting tomorrow.",
        )]);
        let row = &rows(&history)[0];
        assert_eq!(row.chip, "Ask AI");
        assert_eq!(row.instruction.as_deref(), Some("translate to English"));
        assert_eq!(row.original.as_deref(), Some("我們明天開會"));
        assert_eq!(row.result, "We have a meeting tomorrow.");
        assert_eq!(row.heard, None);
    }

    #[test]
    fn an_ask_ai_entry_without_selection_shows_instruction_and_result_only() {
        let history = History::from(vec![ask_ai(
            "幫我寫一段請假訊息",
            None,
            "今日因身體不適請假一天。",
        )]);
        let row = &rows(&history)[0];
        assert_eq!(row.chip, "Ask AI");
        assert_eq!(row.instruction.as_deref(), Some("幫我寫一段請假訊息"));
        assert_eq!(row.original, None);
        assert_eq!(row.result, "今日因身體不適請假一天。");
        assert_eq!(row.heard, None);
    }

    #[test]
    fn a_long_original_is_shortened_but_the_result_is_not() {
        let original = "字".repeat(300);
        let result = "x".repeat(300);
        let history = History::from(vec![ask_ai("shorten", Some(&original), &result)]);
        let row = &rows(&history)[0];
        let shown = row.original.as_deref().unwrap();
        assert_eq!(shown.chars().count(), ORIGINAL_PREVIEW_CHARS + 1);
        assert!(shown.ends_with('…'));
        assert_eq!(row.result, result);
    }

    #[test]
    fn an_original_of_exactly_the_limit_is_kept_whole() {
        let original = "a".repeat(ORIGINAL_PREVIEW_CHARS);
        assert_eq!(truncate(&original, ORIGINAL_PREVIEW_CHARS), original);
    }

    #[test]
    fn view_model_filters_by_action_and_case_insensitive_query() {
        let history = History::from(vec![
            entry(10, "um hello world", "Hello World"),
            ask_ai("summarize", Some("notes"), "Short summary."),
        ]);
        let mut vm = HistoryViewModel::default();
        assert_eq!(vm.filtered_rows(&history).len(), 2);

        vm.query = "  UM HELLO ".into();
        let matched = vm.filtered_rows(&history);
        assert_eq!(matched.len(), 1);
        assert_eq!(matched[0].result, "Hello World");

        vm.toggle_filter(Action::AskAi);
        assert!(vm.filtered_rows(&history).is_empty());

        vm.clear_filters();
        assert_eq!(vm.filtered_rows(&history).len(), 2);
        assert_eq!(HistoryViewModel::count_label(1), "1 entry");
        assert_eq!(HistoryViewModel::count_label(2), "2 entries");
    }

    #[test]
    fn view_model_tracks_copied_entry_identity_and_expiry() {
        let now = Instant::now();
        let older = entry(9, "first", "First.");
        let newer = entry(10, "second", "Second.");
        let older_key = EntryKey::from_entry(&older);
        let newer_key = EntryKey::from_entry(&newer);
        let mut vm = HistoryViewModel::default();

        assert_eq!(vm.poll_copied(now), None);
        assert_eq!(vm.mark_copied(older_key.clone(), now), COPIED_FEEDBACK);
        assert!(vm.is_copied(&older_key));
        assert!(!vm.is_copied(&newer_key));

        let remaining = vm.poll_copied(now + Duration::from_millis(200)).unwrap();
        assert_eq!(remaining, COPIED_FEEDBACK - Duration::from_millis(200));
        assert!(vm.is_copied(&older_key));

        assert_eq!(vm.poll_copied(now + COPIED_FEEDBACK), None);
        assert!(!vm.is_copied(&older_key));
    }
}
