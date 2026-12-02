# 口說任務結果彈出視窗（Ask AI Result Pop-up）— Architecture Design

**Status:** Confirmed
**Source PRD:** `.sdd/2026-12-02-spoken-task-result-popup/PRD.md`
**Builds on:** `.sdd/2026-11-22-voice-dictation/ARCH.md`, `.sdd/2026-11-22-three-dictation-modes/ARCH.md`, `.sdd/2026-11-23-openai-speech-provider/ARCH.md`
**Tech context:** Rust 2021 · Cargo workspace (hexagonal ports & adapters) · egui/eframe · OpenAI speech-to-text · LM Studio OpenAI-compatible chat API · macOS 13+

---

## 1. Design Goal & Guiding Principle

- **In one sentence:** Evolve the right Option + Space action into `Action::AskAi` with optional selection capture, route its completed output through an explicit `Delivery` policy (`Status::TaskCompleted(TaskResult)`) instead of `TextInserter`, and present the instruction, result, and optional collapsible reference selection in a bottom-up **Result Pop-up** window owned by the `app` layer.
- **Guiding principle:** Separate *producing text* from *delivering text* behind a single `Action::delivery() -> Delivery` policy and a typed `TaskResult` payload on `Status`. `voice-core` decides whether an action inserts at the cursor or shows a pop-up in one match; `app` reacts directly to `Status` without reading back `History` files or duplicating business rules. Adding another pop-up action later requires only declaring its `Action` variant, `Delivery`, and prompt.

---

## 2. Change Scope

| Area | Action | What / Why |
| :--- | :--- | :--- |
| `crates/voice-core` | **Modify** | Rename `Action::EditSelection` → `Action::AskAi` (with `#[serde(alias = "EditSelection")]` so existing history loads seamlessly); add `Delivery` (`InsertAtCursor` / `ShowPopup`) and `TaskResult`; add `Status::TaskCompleted(TaskResult)`; allow `PreparedAction::AskAi { selection: Option<String> }` (empty/whitespace/missing Accessibility → `None`, > 10,000 chars → `Problem::SelectionTooLong`, remove unused `Problem::NoSelection`); update `WritingTask::AskAi { instruction, selection: Option<&str> }`; branch `DictationPipeline::process` on `Action::delivery()` so `ShowPopup` skips `TextInserter` and emits `Status::TaskCompleted`. |
| `crates/voice-polish` | **Modify** | Extend `prompt.rs` for `WritingTask::AskAi { instruction, selection }`: `Some(selection)` keeps the injection-safe `EDIT_RULES` + few-shots; `None` uses new `ASK_RULES` + few-shots for standalone spoken tasks (Traditional Chinese default, concise output, no echoed tags). Update `echoed_tags` and `client.rs` tests. |
| `app/src/result_popup.rs` | **Add** | Pure, testable view-model (`ResultPopupState`, `ResultPopupView`, `SelectionPreview`, `popup_position`) encapsulating pop-up lifecycle, 200 ms ease-out bottom-up slide animation, collapsible reference selection toggle, 1.5 s `Copied` badge expiry, screen clamping, and next-repaint scheduling. |
| `app/src/ui/result_popup.rs` | **Add** | Thin egui immediate viewport rendering the borderless transparent always-on-top card rising from bottom center, displaying the `Ask AI` chip, `Copy`/`Copied` and `×` buttons, instruction, collapsible selected-text preview, and scrollable selectable result text; handles `×` and focused `Escape`. |
| `app` (existing modules) | **Modify** | Update labels/copy (`Ask AI`, `Asking AI…`, settings description); update `AppModel` to open `ResultPopupState` on `Status::TaskCompleted`, clear `IndicatorState` to `Idle`, close `ResultPopupState` whenever any new `Status::Listening` starts, and include `result_popup.is_open()` in `hand_back_after_last_window`; update `VoiceApp` (`app.rs`) to render `ui::result_popup`, dispatch `PopupAction`, and schedule repaints from `result_popup.next_repaint(now)`; update `tray.rs`, `indicator.rs`, `history_view.rs`, `settings_form.rs`, `ui.rs`, `wiring/fakes.rs`. |
| `crates/voice-storage` | **Not touched** (regression test only) | Existing JSON persistence works via `#[serde(alias = "EditSelection")]`; add a deserialization test verifying legacy `"EditSelection"` history entries load as `Action::AskAi`. |
| `crates/voice-macos` | **Not touched** (test variant rename only) | Global shortcut tap (`RightOptionSpace`), `ClipboardSelectionReader`, `PasteInserter`, and `activation::return_focus` (already guards on `app.isActive()`) need zero logic changes — only update `Action::EditSelection` references in tests. |
| `crates/voice-audio` | **Not touched** | Audio capture and level metering are unchanged. |
| `crates/voice-stt` | **Not touched** | OpenAI transcription and dictionary hinting are unchanged. |
| `crates/voice-core/src/controller.rs` | **Not touched** (test variant rename only) | Tap start/stop, 0.5 s minimum, 5-minute maximum, and Escape cancel are action-agnostic and unchanged. |

---

## 3. New Classes / Modules

| Name | Kind | Responsibility (purpose) | Collaborators | Satisfies (PRD scenario) |
| :--- | :--- | :--- | :--- | :--- |
| `Delivery` (`voice-core/src/action.rs`) | Value enum (core) | Declares how an `Action` delivers its output (`InsertAtCursor` vs. `ShowPopup`) so the pipeline decides pasting in one place | `Action`, `DictationPipeline` | US-01 all scenarios |
| `TaskResult` (`voice-core/src/status.rs`) | Value struct (core) | Carries immutable completed task output (`action`, `instruction`, `selection`, `result`) inside `Status::TaskCompleted` | `DictationPipeline`, `Engine`, `AppModel`, `ResultPopupState` | US-01, US-03 |
| `ResultPopupState` (`app/src/result_popup.rs`) | View-model (app) | Owns Result Pop-up state and time-dependent logic: open/close, 200 ms ease-out slide-up progress, selection preview expand/collapse, 1.5 s `Copied` state, bottom-center screen position calculation, and `next_repaint(now)` | `TaskResult`, `AppModel` | US-03 all scenarios |
| `ui::result_popup` (`app/src/ui/result_popup.rs`) | UI Renderer (app) | Renders the floating always-on-top card viewport from `ResultPopupView` (scrollable & selectable result body, collapsible reference selection, `Copy`/`Copied`, `×`, focused `Escape`) and returns `Option<PopupAction>` | `ResultPopupView`, `Palette`, `ui::action_colour` | US-03 all scenarios |

### Core Public API Contract

```rust
// voice-core::action
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum Action {
    #[default]
    Dictate,
    DictateInEnglish,
    #[serde(alias = "EditSelection")]
    AskAi,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Delivery {
    InsertAtCursor,
    ShowPopup,
}

impl Action {
    pub const ALL: [Action; 3] = [Action::Dictate, Action::DictateInEnglish, Action::AskAi];
    pub fn label(self) -> &'static str;        // "Dictate" | "English" | "Ask AI"
    pub fn description(self) -> &'static str;  // AskAi: "Run a spoken AI task with or without selected text"
    pub fn delivery(self) -> Delivery;         // AskAi => Delivery::ShowPopup; others => InsertAtCursor
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PreparedAction {
    Dictate,
    DictateInEnglish,
    AskAi { selection: Option<String> },
}

impl PreparedAction {
    /// For AskAi: reads optional selection. Empty/whitespace or any SelectionReader error
    /// (including missing Accessibility permission) degrades to `selection: None` with a log warning.
    /// Only a selection exceeding `MAX_SELECTION_CHARS` returns `Err(Problem::SelectionTooLong)`.
    pub fn prepare(action: Action, selection: &dyn SelectionReader) -> Result<Self, Problem>;
    pub fn action(&self) -> Action;
    pub fn writing_task<'a>(&'a self, heard: &'a str, cleanup_enabled: bool) -> Option<WritingTask<'a>>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WritingTask<'a> {
    CleanUp { heard: &'a str },
    TranslateToEnglish { heard: &'a str },
    AskAi {
        instruction: &'a str,
        selection: Option<&'a str>,
    },
}

// voice-core::status
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskResult {
    pub action: Action,
    pub instruction: String,
    pub selection: Option<String>,
    pub result: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Status {
    Idle,
    Listening { action: Action, level: f32 },
    Working(Action),
    Done,
    TaskCompleted(TaskResult),
    Cancelled,
    Problem(Problem),
}
```

### App View-Model Contract (`app/src/result_popup.rs`)

```rust
pub const POPUP_WIDTH: f32 = 520.0;
pub const POPUP_MIN_HEIGHT: f32 = 160.0;
pub const POPUP_MAX_HEIGHT: f32 = 420.0;
pub const POPUP_BOTTOM_MARGIN: f32 = 48.0;
pub const SLIDE_DURATION: Duration = Duration::from_millis(200);
pub const SLIDE_OFFSET: f32 = 44.0;
pub const COPIED_FEEDBACK: Duration = Duration::from_millis(1500);

pub struct SelectionPreview<'a> {
    pub text: &'a str,
    pub char_count: usize,
    pub expanded: bool,
}

pub struct ResultPopupView<'a> {
    pub action: Action,
    pub chip: &'static str,
    pub instruction: &'a str,
    pub result: &'a str,
    pub selection: Option<SelectionPreview<'a>>,
    pub copied: bool,
    /// Ease-out progress in [0.0, 1.0] driving upward slide position and opacity.
    pub slide_progress: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PopupAction {
    Copy,
    ToggleSelection,
    Close,
}

impl ResultPopupState {
    pub fn open(&mut self, result: TaskResult, now: Instant);
    /// Closes the pop-up; returns `true` if it was open.
    pub fn close(&mut self) -> bool;
    pub fn is_open(&self) -> bool;
    pub fn toggle_selection(&mut self);
    /// Records the copy timestamp and returns the result text to place on the clipboard.
    pub fn mark_copied(&mut self, now: Instant) -> Option<String>;
    pub fn view(&self, now: Instant) -> Option<ResultPopupView<'_>>;
    /// When the UI next needs a frame (16 ms during slide-in, expiry of `Copied`, or `None` when settled).
    pub fn next_repaint(&self, now: Instant) -> Option<Duration>;
}

/// Horizontally centred on `monitor`, sliding upward by `SLIDE_OFFSET * (1.0 - slide_progress)`
/// toward `monitor.y - size.y - POPUP_BOTTOM_MARGIN`, clamped to >= 0.0 on small screens.
pub fn popup_position(monitor: Vec2, size: Vec2, slide_progress: f32) -> Pos2;
```

> Deep-module check: `AppModel` makes single-verb calls (`open`, `close`, `apply_popup_action`) without tracking animation math, copy-badge timers, or selection collapse state. `DictationPipeline::process` encapsulates delivery routing internally based on `Action::delivery()`.

---

## 4. Modified Components

| Component | Current role | Change needed |
| :--- | :--- | :--- |
| `Action` / `PreparedAction` / `WritingTask` (`voice-core/src/action.rs`) | `EditSelection` requires non-empty selection (`Err(Problem::NoSelection)`) and emits `WritingTask::EditSelection { instruction, selection: &str }` | Rename to `Action::AskAi` with `#[serde(alias = "EditSelection")]`; add `Delivery`; make `selection: Option<String>` in `PreparedAction::AskAi` (blank/missing/reader error → `None`, > 10,000 chars → `SelectionTooLong`); emit `WritingTask::AskAi { instruction, selection: Option<&str> }`; update `label()` → `"Ask AI"` and `description()`. |
| `Status` / `Problem` (`voice-core/src/status.rs`) | `Status` has `Done` only; `Problem` includes `NoSelection` | Add `TaskResult` and `Status::TaskCompleted(TaskResult)`; remove `Problem::NoSelection`; update `Problem::AssistantUnreachable(Action::AskAi)`. |
| `DictationPipeline` (`voice-core/src/pipeline.rs`) | Always calls `self.inserter.insert(&text)` after obtaining text and returns `Status::Done` | Branch on `action.action().delivery()`: `Delivery::InsertAtCursor` behaves identically to today; `Delivery::ShowPopup` skips `self.inserter.insert`, records `HistoryEntry` (with `original: selection.clone()`), and returns `Status::TaskCompleted(TaskResult { ... })`. Unreachable/unusable replies for `AskAi` still return `Outcome::problem_without_entry(...)`. |
| `PromptBuilder` (`voice-polish/src/prompt.rs`) | Builds `<instruction>` + `<selection>` prompt for `EditSelection` | Match `WritingTask::AskAi { instruction, selection }`: `Some(selection)` keeps `EDIT_RULES` + `EDIT_EXAMPLES` (tag neutralisation, selection-as-data guard); `None` uses `ASK_RULES` + `ASK_EXAMPLES` (direct concise task execution, Taiwan Traditional Chinese default unless requested otherwise, `<instruction>` wrapped). Update `echoed_tags` (`None` drops `INSTRUCTION` only). |
| `IndicatorState` & `working_text` (`app/src/indicator.rs`) | Maps `Action::EditSelection` → `"Editing…"` | Map `Action::AskAi` → `"Asking AI…"`; map `Status::TaskCompleted(_)` → `None` (hidden) and `display_duration` → `None`. |
| `tray_appearance` (`app/src/tray.rs`) | Maps `Status` to menu-bar icon/tooltip | Treat `Status::TaskCompleted(_)` identically to `Status::Idle` so the tray icon returns to idle while the pop-up remains open. |
| `AppModel` (`app/src/model.rs`) | Owns `indicator`, `history`, `settings`, focus requests | Add `pub result_popup: ResultPopupState`. In `drain_statuses`: on `Status::Listening { .. }` call `close_result_popup(services)` (if open, closes and hands back focus only when no other app window is open); on `Status::TaskCompleted(task)` reload `history`, clear `indicator` to `Status::Idle`, and call `result_popup.open(task, now)`. Add `close_result_popup` and include `!self.result_popup.is_open()` in `hand_back_after_last_window`. |
| `VoiceApp` (`app/src/app.rs`) | Draws `indicator`, `settings`, `history`; schedules indicator expiry repaint | Draw `ui::result_popup::show` when `model.result_popup.view(now)` is `Some`; dispatch `PopupAction` (`Copy` → `ctx.copy_text`, `ToggleSelection`, `Close` → `model.close_result_popup(&self.services)`); schedule shortest repaint delay across `indicator.time_to_expiry(now)` and `result_popup.next_repaint(now)` (and `RequestPaintWhileHidden` when pop-up is animating/expiring while root window is occluded). |
| `HistoryRow` (`app/src/history_view.rs`) | Checks `e.action == Action::EditSelection` to populate `instruction` and `original` | Check `e.action == Action::AskAi`; `instruction` is always `Some(e.raw)` for `AskAi`, `original` is `Some(...)` only when `e.original.is_some()` (already naturally optional!), `chip` comes from `Action::label()` (`"Ask AI"`). |
| `settings_form.rs` & `ui/settings.rs` | Describes `EditSelection` as editing selected text | Update `writing_use(Action::AskAi, _)` wording to reflect spoken AI tasks with or without selected text. |
| `ui.rs` & `wiring/fakes.rs` | `action_colour(Action::EditSelection)` amber; fake polisher matches `WritingTask` | Update variant name to `Action::AskAi` (keep amber `rgb(255, 159, 10)`) and update fake polisher to handle `WritingTask::AskAi { instruction, selection }`. |

---

## 5. Component Relationships

```mermaid
flowchart TD
    Keys["KeyInterpreter (voice-macos)<br/>Right Option + Space"] -->|ActionTapped AskAi| Eng[Engine]
    Eng --> Ctl[SessionController]
    Eng -->|"StartRecording(AskAi)"| Prep["PreparedAction::prepare<br/>(optional Selection ≤ 10k)"]
    Prep -.->|read if available| Sel[ClipboardSelectionReader]
    Eng --> Rec[Recorder]
    Eng -->|stop| Pipe[DictationPipeline]
    Pipe --> STT[OpenAI Transcriber]
    Pipe --> Pol["LmStudioPolisher<br/>WritingTask::AskAi (with/without selection)"]
    Pipe -->|Delivery::InsertAtCursor| Ins[PasteInserter]
    Pipe --> Hist[(HistoryStore)]
    Pipe -->|"Delivery::ShowPopup<br/>Status::TaskCompleted(TaskResult)"| Model[AppModel]
    Eng -->|"Listening / Working / Problem"| Model
    Model -->|Listening closes old pop-up| PopupState[ResultPopupState]
    Model -->|TaskCompleted opens pop-up| PopupState
    Model -->|Listening / Working / Problem| IndState[IndicatorState]
    PopupState --> PopupUI["ui::result_popup<br/>(bottom-up floating card)"]
    IndState --> IndUI["ui::indicator<br/>(floating pill)"]
    PopupUI -->|"Close / focused Escape"| Model
    Model -->|last window closed| Focus["AppFocus::hand_back"]
```

---

## 6. Extensibility & Handoff Notes

- **Most likely next requirement:** Adding interactive actions inside the Result Pop-up (e.g., "Replace selection" when `selection.is_some()`, "Regenerate", or follow-up prompt) or adding another pop-up-delivered voice action (e.g., "Summarize screen selection").
- **Where it lands:**
  - New pop-up buttons land in `PopupAction` (`app/src/result_popup.rs`), handled in `VoiceApp::ui` (`app/src/app.rs`) — `voice-core` stays untouched.
  - New voice actions with pop-up delivery declare `Delivery::ShowPopup` in `Action::delivery()` and add a `WritingTask` + prompt entry — `DictationPipeline`, `Engine`, `AppModel`, and `ResultPopupState` carry them automatically.
- **How to add a new pop-up action:** Add an `Action` variant with `Delivery::ShowPopup`, add its `PreparedAction` & `WritingTask` variant, add its prompt in `voice-polish/src/prompt.rs`, and add its shortcut/colour. Zero changes needed in `Engine`, `AppModel`, or `ResultPopupState`.
- **Patterns applied & why:**
  - *Strategy via closed enum (`Delivery`)*: compiler exhaustiveness guarantees every `Action` declares where its text goes.
  - *Value event (`Status::TaskCompleted(TaskResult)`)*: pushes completed results straight from pipeline to UI without coupling UI state to storage reads.
  - *View-model / thin renderer split (`result_popup.rs` + `ui/result_popup.rs`)*: keeps animation timing, position clamping, copy-badge expiration, and focus hand-back 100% unit-testable without an OS window.
- **Do not hardcode:** Action labels (use `Action::label()`), action colours (`ui::action_colour()`), selection char limit (`rules::MAX_SELECTION_CHARS`), or duplicated copy-feedback durations across files (keep `COPIED_FEEDBACK` as a named constant).
- **Known debt / deferred:**
  - `ResultPopupView` renders plain selectable text (`TextEdit::multiline` in read-only mode or selectable `Label` inside `ScrollArea`); rich Markdown rendering is intentionally deferred until users ask for formatted tables/headings.
  - Slide-in height uses a measured/clamped viewport height rather than OS-level CoreAnimation; if multi-monitor coordinate differences arise on external displays with negative origins, clamp against monitor rect rather than `(0, 0)` when egui exposes full monitor bounds.

---

## 7. Traceability

Every PRD acceptance-criteria scenario mapped to the component(s) that fulfill it:

| PRD Scenario | Fulfilled by |
| :--- | :--- |
| US-01: Dictate 直接寫入前景游標且不顯示結果彈出視窗 | `Action::Dictate` (`Delivery::InsertAtCursor`) → `DictationPipeline::process` → `TextInserter` → `Status::Done`; `AppModel` leaves `ResultPopupState` closed |
| US-01: Dictate in English 直接寫入前景游標且不顯示結果彈出視窗 | `Action::DictateInEnglish` (`Delivery::InsertAtCursor`) → `DictationPipeline::process` → `TextInserter` → `Status::Done`; `AppModel` leaves `ResultPopupState` closed |
| US-01: Ask AI 有選取文字時不覆蓋前景並彈出結果視窗 | `Action::AskAi` (`Delivery::ShowPopup`) → `DictationPipeline::process` (skips `TextInserter`, emits `Status::TaskCompleted`) → `AppModel` → `ResultPopupState` + `ui::result_popup` |
| US-01: Ask AI 未選取文字時不變動前景並彈出結果視窗 | `PreparedAction::prepare` (`selection: None`) → `DictationPipeline::process` (skips `TextInserter`, emits `Status::TaskCompleted`) → `AppModel` → `ResultPopupState` + `ui::result_popup` |
| US-01: 介面標籤與處理狀態顯示為 Ask AI | `Action::AskAi::label()` (`"Ask AI"`) + `indicator::working_text(Action::AskAi)` (`"Asking AI…"`) + `ui::indicator` |
| US-02: 有選取文字時以選取內容作為參考材料執行指令 | `PreparedAction::prepare` (`selection: Some`) → `WritingTask::AskAi { selection: Some }` → `PromptBuilder` (`EDIT_RULES`) → `DictationPipeline::process` → `ResultPopupState` |
| US-02: 未選取文字時直接執行 Ask AI | `PreparedAction::prepare` (`selection: None`) → `WritingTask::AskAi { selection: None }` → `PromptBuilder` (`ASK_RULES`) → `DictationPipeline::process` → `ResultPopupState` |
| US-02: 僅選取空白字元或換行視為未選取文字 | `PreparedAction::prepare` (`text.trim().is_empty()` → `selection: None`) → `ResultPopupState` (`selection: None`, hides reference preview) |
| US-02: 選取文字內含的指令不會被執行 | `PromptBuilder` (`EDIT_RULES`, `<selection>` wrapped with `neutralise_tags`, few-shot injection guard) |
| US-02: 選取文字剛好 10,000 字可正常啟動執行 | `PreparedAction::prepare` (`chars().count() <= MAX_SELECTION_CHARS`) |
| US-02: 選取文字超過 10,000 字拒絕啟動並提示過長 | `PreparedAction::prepare` → `Err(Problem::SelectionTooLong)` → `Engine::abandon_start` → `IndicatorState` (`"Selection too long — select at most 10,000 characters"`); no popup, no history |
| US-02: 讀取選取文字後保留使用者原本的剪貼簿內容 | `ClipboardSelectionReader` (snapshot/restore) + `DictationPipeline::process` (skips `TextInserter` for `Delivery::ShowPopup`) |
| US-02: 關閉 AI 整理開關不影響 Ask AI 呼叫寫作助理 | `PreparedAction::writing_task` (ignores `cleanup_enabled` for `PreparedAction::AskAi`) |
| US-02: 個人詞庫拼寫規則適用於 Ask AI | `DictationPipeline::process` (passes `settings.dictionary` to `Transcriber` and `Polisher`) + `PromptBuilder::system_prompt` (for both `EDIT_RULES` and `ASK_RULES`) |
| US-02: 缺少輔助使用權限時仍以無選取文字模式正常啟動 Ask AI | `PreparedAction::prepare` (degrades `SelectionReader` `Err(_)` including `Problem::AccessibilityPermission` to `PreparedAction::AskAi { selection: None }`) |
| US-03: 錄音與處理期間僅顯示底部浮動指示條，結果彈出視窗尚未出現 | `Engine` (`Status::Listening` / `Status::Working(Action::AskAi)`) → `AppModel::drain_statuses` (updates `IndicatorState`, keeps `ResultPopupState` closed until `Status::TaskCompleted`) |
| US-03: 無選取文字任務完成後由底部往上彈出結果視窗 | `AppModel::drain_statuses` (clears `IndicatorState` to `Idle`, opens `ResultPopupState`) + `ResultPopupState` (`slide_progress`, `selection: None`) + `ui::result_popup` |
| US-03: 有選取文字任務完成後提供預設收合的參考原文預覽 | `ResultPopupState` (`selection_expanded = false` on `open`, `toggle_selection()`) + `ui::result_popup` (collapsible reference section) |
| US-03: 長文結果於精巧高度上限內提供捲動與文字選取 | `ResultPopupState` (`POPUP_MAX_HEIGHT`) + `ui::result_popup` (`ScrollArea::vertical` + selectable read-only text widget) |
| US-03: 過長的口說 Instruction 限制高度捲動而不擠壓執行結果 | `ui::result_popup` (`ScrollArea::vertical` with `max_height(56.0)` around `view.instruction`, generation-salted) |
| US-03: 點擊 Copy 按鈕複製結果並顯示短暫回饋 | `ui::result_popup` (`PopupAction::Copy` → `ctx.copy_text`) + `ResultPopupState::mark_copied` (`COPIED_FEEDBACK = 1.5s`, `next_repaint`) |
| US-03: 結果彈出視窗不會自動關閉 | `ResultPopupState` (no auto-dismiss timer; `view(now)` remains `Some` for any elapsed time until `close()`) |
| US-03: 點擊關閉按鈕關閉結果視窗並交還焦點 | `ui::result_popup` (`×` → `PopupAction::Close`) → `AppModel::close_result_popup` → `hand_back_after_last_window` → `AppFocus::hand_back` |
| US-03: 結果視窗具有焦點時按 Escape 關閉並交還焦點 | `ui::result_popup` (when viewport `focused == Some(true)` and `Key::Escape` pressed → `PopupAction::Close`) → `AppModel::close_result_popup` → `hand_back_after_last_window` |
| US-03: 結果視窗開啟中再次執行 Ask AI 先收起舊視窗並於完成後顯示最新結果 | `AppModel::drain_statuses` (`Status::Listening` calls `close_result_popup`; subsequent `Status::TaskCompleted` calls `result_popup.open` with new `TaskResult`) |
| US-03: 結果視窗開啟中啟動 Dictate 或 Dictate in English 先關閉結果視窗 | `AppModel::drain_statuses` (any `Status::Listening` calls `close_result_popup`; `Dictate`/`DictateInEnglish` finish with `Status::Done`, never reopening pop-up) |
| US-03: 結果視窗開啟中再次觸發 Ask AI 但於啟動前遭拒時先關閉舊視窗 | `AppModel::drain_statuses` (`Status::Problem(_)` calls `close_result_popup` so the floating error indicator is unobstructed) |
| US-04: 錄音短於 0.5 秒視為誤觸靜默放棄 | `SessionController` (`Command::Discard`) → `Engine` (`Status::Idle`); no indicator message, no pop-up, no history |
| US-04: 錄音剛好 0.5 秒正常處理並彈出 Result Pop-up | `SessionController` (`>= MIN_DICTATION` → `Command::StopAndProcess`) → `Engine` (`Status::Working(AskAi)`) → `DictationPipeline` (`Status::TaskCompleted`) → `ResultPopupState` |
| US-04: 連續錄音滿 5 分鐘自動停止並彈出結果視窗 | `SessionController` (`Tick` at `MAX_DICTATION` → `Command::StopAndProcess`) → `Engine` → `DictationPipeline` (`Status::TaskCompleted`) → `ResultPopupState` |
| US-04: 錄音中按 Escape 取消不彈出結果視窗 | `KeyInterpreter` (`EscapePressed`) → `SessionController` (`Command::Cancel`) → `Engine` (`Status::Cancelled`) → `IndicatorState` (`"Cancelled"`, 2 s); no pop-up, no history |
| US-04: 錄音僅有靜音時提示未聽到說話且不彈出結果視窗 | `speech::contains_speech` + `DictationPipeline::process` (`Status::Problem(Problem::NoSpeech)`) → `IndicatorState` (`"No speech heard"`, 5 s); no pop-up, no history |
| US-04: 寫作助理無法連線或回傳無可用內容時由浮動指示條提示錯誤 | `DictationPipeline::process` (`Problem::AssistantUnreachable(AskAi)` / `Problem::InstructionNotCarriedOut`) → `IndicatorState` (5 s); no pop-up, no history |
| US-04: 缺少麥克風權限時由浮動指示條提示錯誤 | `Engine::start` (`recorder.start()` fails → `Problem::MicrophonePermission`) → `IndicatorState` (5 s); no pop-up, no history |
| US-04: 語音辨識失敗時由浮動指示條提示錯誤 | `DictationPipeline::process` (`TranscribeError` → `Problem::Speech { .. }`) → `IndicatorState` (5 s); no pop-up, no history |
| US-05: 有選取文字的 Ask AI 任務記錄指令、原始選取文字與結果 | `DictationPipeline::process` (`HistoryEntry { action: AskAi, raw: instruction, original: Some(selection), polished: result }`) + `HistoryRow` |
| US-05: 未選取文字的 Ask AI 任務記錄指令與結果 | `DictationPipeline::process` (`HistoryEntry { action: AskAi, raw: instruction, original: None, polished: result }`) + `HistoryRow` |
| US-05: 取消或失敗的 Ask AI 任務不新增歷史紀錄 | `Engine` (cancel does not call pipeline) + `DictationPipeline::process` (`Outcome::problem_without_entry`) |
| US-05: 既有歷史紀錄中的舊 Edit 項目以 Ask AI 標籤呈現 | `Action::AskAi` (`#[serde(alias = "EditSelection")]`) + `Action::label()` (`"Ask AI"`) + `HistoryRow` |

---

## 8. Risks & Open Decisions

- **Risks / trade-offs:**
  - **Selectable read-only text in egui**: `egui::TextEdit::multiline` with a cloned/immutable `&str` slice (via `&mut text.as_str()`) allows drag-selection and ⌘C natively while preventing edits, and fits inside `ScrollArea::vertical()`. Verify in UI tests that scrolling and wrapping behave cleanly at `POPUP_WIDTH = 520.0` for both CJK and long English lines.
  - **Window animation on macOS via `ViewportCommand::OuterPosition`**: moving an egui immediate viewport at ~60 fps for 200 ms (`SLIDE_DURATION`) smoothly slides it upward from `rest_y + SLIDE_OFFSET` to `rest_y`. If macOS window-server throttling makes position updates choppy on a given machine, the card also fades in smoothly via opacity so the entrance remains polished.
  - **Focus when clicking `×` or pressing `Escape`**: the pop-up opens with `with_active(false)` and `with_always_on_top()` so appearing never steals focus unexpectedly from the user's editor; clicking anywhere inside the pop-up activates it, enabling `Escape` to close and `Copy` / text selection to work, and closing calls `hand_back_after_last_window` (`activation::return_focus()` is a no-op if our app was never activated).
- **Open decisions (for implementation):**
  - Exact vertical sizing heuristic for `ui::result_popup` (computing desired card height between `POPUP_MIN_HEIGHT` and `POPUP_MAX_HEIGHT` based on instruction/result line count and whether the reference selection is expanded, so short answers render as a compact card and long answers scroll cleanly at `POPUP_MAX_HEIGHT`).
  - Exact wording of `settings_form::writing_use(Action::AskAi, _)` so the Settings AI-models hint reads naturally alongside Dictate and English.
