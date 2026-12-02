//! Disk adapter: settings and history as JSON files.
mod file;

use file::JsonFile;
use serde::{de::DeserializeOwned, Serialize};
use std::ffi::OsString;
use std::path::PathBuf;
use voice_core::{History, HistoryStore, Settings, SettingsStore};

const SETTINGS_FILE: &str = "settings.json";
const HISTORY_FILE: &str = "history.json";

/// `<home>/Library/Application Support/VoiceAssistant/`; a relative folder without a home.
fn dir_under(home: Option<OsString>) -> PathBuf {
    match home.filter(|h| !h.is_empty()) {
        Some(home) => PathBuf::from(home)
            .join("Library")
            .join("Application Support")
            .join("VoiceAssistant"),
        None => PathBuf::from("VoiceAssistant"),
    }
}

fn in_default_dir() -> PathBuf {
    dir_under(std::env::var_os("HOME"))
}

fn load_or_default<T: DeserializeOwned + Default>(file: &JsonFile) -> T {
    file.load().unwrap_or_default()
}

fn save<T: Serialize>(file: &JsonFile, value: &T) -> Result<(), String> {
    file.save(value)
}

/// Settings kept in `settings.json`.
#[derive(Debug, Clone)]
pub struct JsonSettingsStore {
    file: JsonFile,
}

impl JsonSettingsStore {
    pub fn new(dir: PathBuf) -> Self {
        Self {
            file: JsonFile::new(dir.join(SETTINGS_FILE)),
        }
    }

    pub fn in_default_location() -> Self {
        Self::new(in_default_dir())
    }
}

impl SettingsStore for JsonSettingsStore {
    fn load(&self) -> Settings {
        load_or_default(&self.file)
    }

    fn save(&self, settings: &Settings) -> Result<(), String> {
        save(&self.file, settings)
    }
}

/// History kept in `history.json`.
#[derive(Debug, Clone)]
pub struct JsonHistoryStore {
    file: JsonFile,
}

impl JsonHistoryStore {
    pub fn new(dir: PathBuf) -> Self {
        Self {
            file: JsonFile::new(dir.join(HISTORY_FILE)),
        }
    }

    pub fn in_default_location() -> Self {
        Self::new(in_default_dir())
    }
}

impl HistoryStore for JsonHistoryStore {
    fn load(&self) -> History {
        load_or_default(&self.file)
    }

    fn save(&self, history: &History) -> Result<(), String> {
        save(&self.file, history)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{Local, TimeZone};
    use voice_core::{Action, HistoryEntry, PersonalDictionary, SpeechSettings};

    fn entry(n: u32) -> HistoryEntry {
        HistoryEntry {
            at: Local.with_ymd_and_hms(2026, 11, 22, 9, 0, n).unwrap(),
            action: Action::Dictate,
            original: None,
            raw: format!("um raw {n}"),
            polished: format!("Polished {n}."),
        }
    }

    #[test]
    fn first_launch_has_default_settings() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(
            JsonSettingsStore::new(dir.path().into()).load(),
            Settings::default()
        );
    }

    #[test]
    fn settings_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let store = JsonSettingsStore::new(dir.path().into());
        let s = Settings {
            assistant_model: "qwen2.5-7b-instruct".into(),
            speech: SpeechSettings {
                model: "gpt-4o-mini-transcribe".into(),
                ..SpeechSettings::default()
            },
            microphone: Some("USB Mic".into()),
            cleanup_enabled: false,
            dictionary: PersonalDictionary::from_words(["Cafler"]),
            ..Settings::default()
        };
        store.save(&s).unwrap();
        assert_eq!(store.load(), s);
    }

    #[test]
    fn settings_are_remembered_across_instances() {
        let dir = tempfile::tempdir().unwrap();
        let s = Settings {
            assistant_model: "qwen2.5-7b-instruct".into(),
            ..Settings::default()
        };
        JsonSettingsStore::new(dir.path().into()).save(&s).unwrap();
        let restarted = JsonSettingsStore::new(dir.path().into());
        assert_eq!(restarted.load().assistant_model, "qwen2.5-7b-instruct");
    }

    #[test]
    fn save_creates_missing_directories_and_leaves_no_temp_file() {
        let dir = tempfile::tempdir().unwrap();
        let nested = dir.path().join("a").join("b");
        JsonSettingsStore::new(nested.clone())
            .save(&Settings::default())
            .unwrap();
        let names: Vec<_> = std::fs::read_dir(&nested)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        assert_eq!(names, ["settings.json"]);
    }

    #[test]
    fn saved_json_is_pretty() {
        let dir = tempfile::tempdir().unwrap();
        JsonSettingsStore::new(dir.path().into())
            .save(&Settings::default())
            .unwrap();
        let text = std::fs::read_to_string(dir.path().join("settings.json")).unwrap();
        assert!(text.contains("\n  \"assistant_url\""));
    }

    #[test]
    fn save_overwrites_previous_content() {
        let dir = tempfile::tempdir().unwrap();
        let store = JsonSettingsStore::new(dir.path().into());
        let with_model = |m: &str| Settings {
            assistant_model: m.into(),
            ..Settings::default()
        };
        store.save(&with_model("a")).unwrap();
        store.save(&with_model("b")).unwrap();
        assert_eq!(store.load().assistant_model, "b");
    }

    #[test]
    fn corrupt_settings_give_defaults_and_keep_a_backup() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("settings.json"), "{ not json").unwrap();
        let store = JsonSettingsStore::new(dir.path().into());
        assert_eq!(store.load(), Settings::default());
        let bak = std::fs::read_to_string(dir.path().join("settings.json.bak")).unwrap();
        assert_eq!(bak, "{ not json");
    }

    #[test]
    fn corrupt_history_gives_empty_and_keeps_a_backup() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("history.json"), "[1,2").unwrap();
        let store = JsonHistoryStore::new(dir.path().into());
        assert_eq!(store.load(), History::default());
        assert!(dir.path().join("history.json.bak").exists());
    }

    #[test]
    fn missing_history_is_empty() {
        let dir = tempfile::tempdir().unwrap();
        assert!(JsonHistoryStore::new(dir.path().into())
            .load()
            .entries()
            .is_empty());
    }

    #[test]
    fn history_keeps_newest_first_across_instances() {
        let dir = tempfile::tempdir().unwrap();
        let mut h = History::default();
        for n in 1..=3 {
            h.record(entry(n));
        }
        JsonHistoryStore::new(dir.path().into()).save(&h).unwrap();
        let loaded = JsonHistoryStore::new(dir.path().into()).load();
        assert_eq!(loaded, h);
        let polished: Vec<_> = loaded
            .entries()
            .iter()
            .map(|e| e.polished.as_str())
            .collect();
        assert_eq!(polished, ["Polished 3.", "Polished 2.", "Polished 1."]);
    }

    #[test]
    fn save_fails_with_a_message_when_the_directory_is_a_file() {
        let dir = tempfile::tempdir().unwrap();
        let blocker = dir.path().join("blocker");
        std::fs::write(&blocker, "x").unwrap();
        let err = JsonSettingsStore::new(blocker)
            .save(&Settings::default())
            .unwrap_err();
        assert!(!err.is_empty());
    }

    #[test]
    fn default_location_is_under_application_support() {
        assert_eq!(
            dir_under(Some("/Users/me".into())),
            PathBuf::from("/Users/me/Library/Application Support/VoiceAssistant")
        );
        // Constructors resolve without touching the disk.
        let _ = JsonSettingsStore::in_default_location();
        let _ = JsonHistoryStore::in_default_location();
    }

    #[test]
    fn without_a_home_directory_a_relative_folder_is_used() {
        assert_eq!(dir_under(None), PathBuf::from("VoiceAssistant"));
        assert_eq!(dir_under(Some("".into())), PathBuf::from("VoiceAssistant"));
    }

    #[test]
    fn unreadable_settings_give_defaults() {
        let dir = tempfile::tempdir().unwrap();
        // A directory where the file should be cannot be read as text.
        std::fs::create_dir(dir.path().join("settings.json")).unwrap();
        assert_eq!(
            JsonSettingsStore::new(dir.path().into()).load(),
            Settings::default()
        );
    }

    #[test]
    fn corrupt_file_is_still_ignored_when_the_backup_cannot_be_written() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("settings.json"), "oops").unwrap();
        std::fs::create_dir(dir.path().join("settings.json.bak")).unwrap();
        assert_eq!(
            JsonSettingsStore::new(dir.path().into()).load(),
            Settings::default()
        );
    }

    #[test]
    fn save_fails_when_the_target_cannot_be_replaced() {
        let dir = tempfile::tempdir().unwrap();
        // A non-empty directory at the target path blocks the final rename.
        let target = dir.path().join("settings.json");
        std::fs::create_dir(&target).unwrap();
        std::fs::write(target.join("keep"), "x").unwrap();
        let err = JsonSettingsStore::new(dir.path().into())
            .save(&Settings::default())
            .unwrap_err();
        assert!(err.contains("cannot replace"), "{err}");
    }

    #[test]
    fn save_fails_when_the_temp_file_cannot_be_written() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("settings.json.tmp")).unwrap();
        let err = JsonSettingsStore::new(dir.path().into())
            .save(&Settings::default())
            .unwrap_err();
        assert!(err.contains("cannot write"), "{err}");
    }

    const OLD_SETTINGS: &str = r#"{
  "push_to_talk": "RightOption",
  "hands_free": "ControlOptionSpace",
  "microphone": "USB Mic",
  "assistant_url": "http://localhost:1234/v1",
  "assistant_model": "qwen2.5-7b-instruct",
  "cleanup_enabled": false,
  "dictionary": ["Cafler"],
  "speech_model_path": null
}"#;

    #[test]
    fn settings_from_the_press_and_hold_version_keep_the_rest() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("settings.json"), OLD_SETTINGS).unwrap();
        let loaded = JsonSettingsStore::new(dir.path().into()).load();
        assert_eq!(loaded.dictionary.words(), ["Cafler".to_string()]);
        assert_eq!(loaded.microphone.as_deref(), Some("USB Mic"));
        assert_eq!(loaded.assistant_model, "qwen2.5-7b-instruct");
        assert!(!loaded.cleanup_enabled);
        assert_eq!(loaded.speech, SpeechSettings::default());
    }

    #[test]
    fn settings_with_chosen_shortcuts_load_and_drop_the_choice_when_saved() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        std::fs::write(
            &path,
            r#"{
  "shortcuts": { "dictate": "TapFn", "english": "TapCommandShift", "edit_selection": "OptionSpace" },
  "microphone": "USB Mic",
  "assistant_model": "twil-8b"
}"#,
        )
        .unwrap();
        let store = JsonSettingsStore::new(dir.path().into());

        let loaded = store.load();
        assert_eq!(loaded.microphone.as_deref(), Some("USB Mic"));
        assert_eq!(loaded.assistant_model, "twil-8b");

        store.save(&loaded).unwrap();
        let saved = std::fs::read_to_string(&path).unwrap();
        assert!(!saved.contains("shortcuts"), "{saved}");
        assert_eq!(store.load(), loaded);
    }

    #[test]
    fn a_saved_local_speech_choice_moves_to_openai_and_is_dropped_on_save() {
        let dir = tempfile::tempdir().unwrap();
        let old = r#"{
  "assistant_model": "twil-8b",
  "speech_model_path": "/models/ggml-small.bin",
  "speech_source": { "LocalAiApp": { "model": "breeze-asr-25" } }
}"#;
        std::fs::write(dir.path().join("settings.json"), old).unwrap();
        let store = JsonSettingsStore::new(dir.path().into());

        let loaded = store.load();
        store.save(&loaded).unwrap();

        assert_eq!(loaded.speech, SpeechSettings::default());
        assert_eq!(loaded.assistant_model, "twil-8b");
        let text = std::fs::read_to_string(dir.path().join("settings.json")).unwrap();
        assert!(!text.contains("speech_model_path"), "{text}");
        assert!(!text.contains("speech_source"), "{text}");
        assert!(text.contains("gpt-4o-transcribe"), "{text}");
    }

    #[test]
    fn old_settings_are_saved_in_the_new_format_on_the_next_save() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("settings.json"), OLD_SETTINGS).unwrap();
        let store = JsonSettingsStore::new(dir.path().into());
        store.save(&store.load()).unwrap();
        let text = std::fs::read_to_string(dir.path().join("settings.json")).unwrap();
        assert!(!text.contains("push_to_talk"));
        assert!(!text.contains("hands_free"));
        assert_eq!(store.load().dictionary.words(), ["Cafler".to_string()]);
    }

    #[test]
    fn history_from_the_earlier_version_loads_as_dictate() {
        let dir = tempfile::tempdir().unwrap();
        let old = r#"[
  {"at": "2026-11-22T09:00:01+08:00", "raw": "um hello", "polished": "Hello."},
  {"at": "2026-11-21T18:30:00+08:00", "raw": "bye", "polished": "Bye."}
]"#;
        std::fs::write(dir.path().join("history.json"), old).unwrap();
        let loaded = JsonHistoryStore::new(dir.path().into()).load();
        assert_eq!(loaded.entries().len(), 2);
        for entry in loaded.entries() {
            assert_eq!(entry.action, Action::Dictate);
            assert_eq!(entry.original, None);
        }
        assert_eq!(loaded.entries()[0].polished, "Hello.");
        assert_eq!(loaded.entries()[1].raw, "bye");
    }

    #[test]
    fn ask_ai_entries_keep_their_optional_original_across_a_restart() {
        let dir = tempfile::tempdir().unwrap();
        let mut history = History::default();
        history.record(HistoryEntry {
            action: Action::AskAi,
            raw: "translate to English".into(),
            original: Some("我們明天開會".into()),
            polished: "We have a meeting tomorrow.".into(),
            ..entry(1)
        });
        history.record(HistoryEntry {
            action: Action::AskAi,
            raw: "幫我寫一段請假訊息".into(),
            original: None,
            polished: "今日請假一天。".into(),
            ..entry(2)
        });
        history.record(HistoryEntry {
            action: Action::DictateInEnglish,
            ..entry(3)
        });
        JsonHistoryStore::new(dir.path().into())
            .save(&history)
            .unwrap();
        let loaded = JsonHistoryStore::new(dir.path().into()).load();
        assert_eq!(loaded, history);
        assert_eq!(loaded.entries()[0].action, Action::DictateInEnglish);
        assert_eq!(loaded.entries()[1].action, Action::AskAi);
        assert_eq!(loaded.entries()[1].original, None);
        assert_eq!(
            loaded.entries()[2].original.as_deref(),
            Some("我們明天開會")
        );
    }

    #[test]
    fn legacy_edit_selection_history_file_loads_as_ask_ai() {
        let dir = tempfile::tempdir().unwrap();
        let legacy = r#"[{
            "at": "2026-11-22T09:05:00+08:00",
            "action": "EditSelection",
            "raw": "翻成英文",
            "original": "我們明天開會",
            "polished": "We have a meeting tomorrow."
        }]"#;
        std::fs::write(dir.path().join("history.json"), legacy).unwrap();

        let loaded = JsonHistoryStore::new(dir.path().into()).load();

        assert_eq!(loaded.entries().len(), 1);
        assert_eq!(loaded.entries()[0].action, Action::AskAi);
        assert_eq!(loaded.entries()[0].action.label(), "Ask AI");
        assert_eq!(
            loaded.entries()[0].original.as_deref(),
            Some("我們明天開會")
        );
    }
}
