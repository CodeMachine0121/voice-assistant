# 錄音中按 Escape 靜默取消（Escape Cancels Recording）— Architecture Design

**Status:** Confirmed
**Source PRD:** `.sdd/2026-12-03-escape-cancels-recording/PRD.md`
**Builds on:** `.sdd/2026-11-22-voice-dictation/ARCH.md`, `.sdd/2026-11-22-three-dictation-modes/ARCH.md`, `.sdd/2026-12-02-spoken-task-result-popup/ARCH.md`
**Tech context:** Rust 2021 · Cargo workspace (hexagonal ports & adapters) · egui/eframe · macOS `CGEventTap` (`voice-macos`) · `voice-core` state machine & background engine

---

## 1. Design Goal & Guiding Principle

- **In one sentence:** Expose a lock-free `listening` signal from `voice-core::Engine`, feed it into `voice-macos::Surroundings` so `KeyInterpreter` conditionally intercepts and swallows `Escape` (press, auto-repeat, and release) strictly while listening, and make `app` treat `Status::Cancelled` as an immediate silent return to `Idle` (hiding the floating indicator and resetting the menu-bar icon with no lingering banner).
- **Guiding principle:** Keep the OS event-tap callback lock-free and side-effect-free by extending the existing `Surroundings` seam with `is_listening(&self) -> bool` backed by an `Arc<AtomicBool>` owned by `Engine`, and mirror the proven `swallowing_space` state-tracking pattern inside `KeyInterpreter` for `Escape`. `voice-core` preserves `Status::Cancelled` as an explicit domain status while `app` decides presentation (immediate hide / Idle tray), keeping `voice-core` decoupled from UI policy.

---

## 2. Change Scope

| Area | Action | What / Why |
| :--- | :--- | :--- |
| `crates/voice-core/src/engine.rs` | **Modify** | Add `pub listening: Arc<AtomicBool>` and `pub fn is_listening(&self) -> bool` to `EngineHandle`. Update `Worker` to set `listening` to `true` (`Ordering::Release`) upon entering `Listening` (before `recorder.start()` opens the mic) and back to `false` immediately on `abandon_start`, `Command::StopAndProcess`, `Command::Discard`, `Command::Cancel`, and shutdown. |
| `crates/voice-macos/src/keys.rs` | **Modify** | Add `fn is_listening(&self) -> bool` to `Surroundings`. Add `swallowing_escape: bool` to `KeyInterpreter`. In `key_down`, when `keycode == keycode::ESCAPE`: swallow auto-repeats if `swallowing_escape`; on initial press when `around.is_listening()`, set `swallowing_escape = true` and return `KeyDecision { event: Some(EscapePressed), consume: true }`; otherwise clear `swallowing_escape` and return `KeyDecision::PASS` (after `self.interrupt()` so held modifier chords are still interrupted). In `key_up`, swallow `ESCAPE` release when `swallowing_escape` is `true` and clear it. |
| `crates/voice-macos/src/surroundings.rs` | **Modify** | Store `listening: Arc<AtomicBool>` inside `SystemSurroundings` (with `SystemSurroundings::new(listening)`) and implement `Surroundings::is_listening` via `self.listening.load(Ordering::Acquire)`. |
| `crates/voice-macos/src/shortcuts.rs` | **Modify** | Pass `listening: Arc<AtomicBool>` into `EventTapShortcuts::start(sink, listening)` and construct `SystemSurroundings::new(listening)`. Update unit tests (`World` implements `is_listening` with an `AtomicBool`). |
| `crates/voice-macos/src/service.rs` | **Modify** | Pass `listening: Arc<AtomicBool>` into `ShortcutService::spawn(sink, listening)` and forward it to `EventTapShortcuts::start` on each retry attempt. |
| `app/src/wiring/real.rs` & `app/src/wiring/testing.rs` | **Modify** | In `real.rs`, pass `Arc::clone(&engine.listening)` to `ShortcutService::spawn`. In `testing.rs`, initialize `listening: Arc::new(AtomicBool::new(false))` on the test `EngineHandle`. |
| `app/src/indicator.rs` & `app/src/ui/indicator.rs` | **Modify** | Map `Status::Cancelled` to `None` in `indicator_view` and `display_duration` so the floating indicator hides immediately with no 2-second toast; remove the now-unused `IndicatorKind::Cancelled` variant and its draw/accent arms to keep Clippy clean. |
| `app/src/tray.rs` | **Modify** | Map `Status::Cancelled` to the same idle appearance as `Status::Idle` / `Status::TaskCompleted(_)` (`("idle", "", [140, 140, 146])`). |
| `app/src/model.rs` | **Modify** (tests only) | Update `AppModel` unit tests to assert that `Status::Cancelled` hides the indicator immediately (`view(now) == None`), keeps `result_popup` closed, and leaves history untouched. |
| `crates/voice-core/src/controller.rs` | **Not touched** | Already transitions `State::Listening → State::Idle` with `Some(Command::Cancel)` on `EscapePressed` for all actions regardless of elapsed duration, ignores `EscapePressed` in `Idle` and `Processing`, and allows immediate re-start. |
| `crates/voice-core/src/pipeline.rs`, `crates/voice-stt`, `crates/voice-polish`, `crates/voice-storage`, `crates/voice-audio` | **Not touched** | `Command::Cancel` already calls `recorder.cancel()` and never invokes `DictationPipeline`, `Transcriber`, `Polisher`, `TextInserter`, or `HistoryStore`. |
| `app/src/ui/result_popup.rs` | **Not touched** | Focused `Escape` dismissal already reads `Key::Escape` from egui's viewport; once `voice-macos` stops consuming `Escape` while not listening, focused `Escape` on `Result Pop-up` continues to work cleanly. |

---

## 3. New Classes / Modules

No new classes or modules are needed. All required responsibilities map cleanly onto existing seams (`EngineHandle`, `Surroundings`, `KeyInterpreter`, `IndicatorState`, `tray_appearance`); adding wrapper types would only add indirection.

### Updated Public / Internal Contracts

```rust
// crates/voice-core/src/engine.rs
#[derive(Clone)]
pub struct EngineHandle {
    pub shortcuts: Sender<ShortcutEvent>,
    pub settings: Sender<Settings>,
    pub status: Receiver<Status>,
    /// True while a recording session is active (from start until stopped, discarded, cancelled, or failed).
    pub listening: Arc<AtomicBool>,
}

impl EngineHandle {
    pub fn is_listening(&self) -> bool {
        self.listening.load(Ordering::Acquire)
    }
}

// crates/voice-macos/src/keys.rs
pub trait Surroundings {
    fn secure_input(&self) -> bool;
    fn frontmost_app(&self) -> Option<i32>;
    /// Whether the dictation engine is currently listening for speech.
    fn is_listening(&self) -> bool;
}

// crates/voice-macos/src/shortcuts.rs
impl EventTapShortcuts {
    pub fn start(
        sink: Sender<ShortcutEvent>,
        listening: Arc<AtomicBool>,
    ) -> Result<ShortcutListener, Problem>;
}

// crates/voice-macos/src/service.rs
impl ShortcutService {
    pub fn spawn(sink: Sender<ShortcutEvent>, listening: Arc<AtomicBool>) -> ShortcutHandle;
}
```

> Deep-module check: `EventTapShortcuts` and `KeyInterpreter` remain single-entry (`on_key(input, around) -> KeyDecision`). Callers never coordinate key-up tracking or atomic ordering; `KeyInterpreter` encapsulates the full press → repeat → release swallowing lifecycle internally.

---

## 4. Modified Components

| Component | Current role | Change needed |
| :--- | :--- | :--- |
| `EngineHandle` & `Worker` (`crates/voice-core/src/engine.rs`) | Manages `SessionController`, `Recorder`, and `DictationPipeline` on a background thread; publishes `Status` | Add `listening: Arc<AtomicBool>` shared between `Worker` and `EngineHandle`. Set `true` in `Worker::start` before publishing `Status::Listening` and before `recorder.start()`. Set `false` in `Worker::abandon_start`, `Command::StopAndProcess`, `Command::Discard`, `Command::Cancel`, and `Worker::run` shutdown. |
| `Surroundings` & `KeyInterpreter` (`crates/voice-macos/src/keys.rs`) | Pure keyboard state machine; always returns `KeyDecision { event: Some(EscapePressed), consume: false }` on non-repeat Escape down | Add `is_listening(&self) -> bool` to `Surroundings`. Track `swallowing_escape: bool` on `KeyInterpreter`. In `key_down`: call `self.interrupt()` first, then for `keycode::ESCAPE`: swallow repeats while `swallowing_escape`; if `!autorepeat && around.is_listening()`, set `swallowing_escape = true` and emit `EscapePressed` with `consume: true`; otherwise clear `swallowing_escape` and return `KeyDecision::PASS`. In `key_up`: if `keycode::ESCAPE && swallowing_escape`, clear flag and return `KeyDecision::SWALLOW`. |
| `SystemSurroundings` (`crates/voice-macos/src/surroundings.rs`) | Queries macOS `IsSecureEventInputEnabled` and `NSWorkspace.frontmostApplication` | Hold `listening: Arc<AtomicBool>` via `SystemSurroundings::new(listening)` and return `self.listening.load(Ordering::Acquire)` in `is_listening()`. |
| `EventTapShortcuts` & `ShortcutService` (`crates/voice-macos/src/shortcuts.rs`, `service.rs`) | Creates and supervises `CGEventTap` thread | Accept `listening: Arc<AtomicBool>` and pass `Arc::clone(&listening)` into `SystemSurroundings::new(...)` on each start attempt. |
| `wiring::real` & `wiring::testing` (`app/src/wiring/real.rs`, `testing.rs`) | Composes production and test services | Wire `Arc::clone(&engine.listening)` into `ShortcutService::spawn`; initialize `listening` in test `EngineHandle`. |
| `IndicatorState` / `indicator_view` / `display_duration` (`app/src/indicator.rs`, `app/src/ui/indicator.rs`) | Shows `"Cancelled"` pill for 2 seconds (`SHORT_MESSAGE`) | Return `None` for `Status::Cancelled` in both `indicator_view` and `display_duration`; remove unused `IndicatorKind::Cancelled` and its rendering arms. |
| `tray_appearance` (`app/src/tray.rs`) | Shows `"Cancelled"` title and `"Voice Assistant – cancelled"` tooltip for `Status::Cancelled` | Match `Status::Cancelled` alongside `Status::Idle | Status::TaskCompleted(_)` so the menu-bar icon returns immediately to idle. |

---

## 5. Component Relationships

```mermaid
flowchart TD
    Tap["CGEventTap (voice-macos/shortcuts.rs)"] -->|KeyInput| Keys["KeyInterpreter (keys.rs)"]
    Keys -->|queries is_listening| Surr["SystemSurroundings (surroundings.rs)"]
    Surr -.->|AtomicBool Acquire| Flag[("Arc<AtomicBool> listening")]
    Keys -->|"Listening: consume=true + EscapePressed<br/>Not listening: consume=false (PASS)"| Tap
    Tap -->|EscapePressed| Eng["Engine Worker (voice-core/engine.rs)"]
    Eng -->|store true/false Release| Flag
    Eng --> Ctl["SessionController (controller.rs)"]
    Ctl -->|Command::Cancel| Eng
    Eng -->|"recorder.cancel() (no STT / no AI)"| Rec["CpalRecorder (voice-audio)"]
    Eng -->|Status::Cancelled| Model["AppModel (app/src/model.rs)"]
    Model -->|indicator_view = None| Ind["IndicatorState (indicator.rs)"]
    Model -->|tray_appearance = Idle| Tray["Tray (tray.rs)"]
```

---

## 6. Extensibility & Handoff Notes

- **Most likely next requirement:** Supporting additional listening-only hotkeys (e.g., a key to pause/resume or switch action mid-recording) or allowing `Escape` to abort an in-flight `Working` network request.
- **Where it lands:**
  - Any new listening-only key interception lands in `KeyInterpreter::key_down` / `key_up` using the existing `Surroundings::is_listening()` check — no new thread synchronization needed.
  - If `Working` cancellation is later requested, widen the atomic state from `AtomicBool` to `AtomicU8` (representing `Idle / Listening / Working`) behind `Surroundings` and pass a cancellation token into `DictationPipeline::process`.
- **How to add it:** Extend `Surroundings` with the new query method (or state enum), handle the key in `KeyInterpreter`, and map the new `ShortcutEvent` in `SessionController`.
- **Patterns applied & why:**
  - *Read-only environment port (`Surroundings`)*: keeps `KeyInterpreter` 100% deterministic and unit-testable without OS APIs or background threads.
  - *Lock-free atomic state publication (`Arc<AtomicBool>`)*: guarantees the `CGEventTap` callback never blocks on a mutex or channel, preventing macOS `TAP_DISABLED_BY_TIMEOUT`.
  - *Press-scoped swallow latch (`swallowing_escape`)*: mirrors `swallowing_space`, preventing orphan key-up / auto-repeat leaks across the `Listening → Idle` transition.
- **Do not hardcode:** Do not check `Status` strings in UI or bypass `Surroundings` by querying global statics in `KeyInterpreter`.
- **Known debt / deferred:**
  - If `Escape` is pressed in the sub-millisecond window between `ActionTapped` being sent from the tap thread and `Worker::start` setting `listening = true`, `Escape` passes through because recording has not yet begun (the user has not seen the Listening indicator yet). Acceptable trade-off to keep `Engine` as the single source of truth for session state.

---

## 7. Traceability

Every PRD acceptance-criteria scenario mapped to the component(s) that fulfill it:

| PRD Scenario | Fulfilled by |
| :--- | :--- |
| US-01: Dictate 錄音中按 Escape 立即取消且靜默回到待機 | `KeyInterpreter` (`EscapePressed`, `consume: true`) → `SessionController` (`Command::Cancel`) → `Worker::execute` (`listening = false`, `recorder.cancel()`, skips `DictationPipeline`, emits `Status::Cancelled`) → `indicator_view` (`None`) + `tray_appearance` (Idle) |
| US-01: Dictate in English 錄音中按 Escape 立即取消且靜默回到待機 | Same path for `Action::DictateInEnglish` (`SessionController` + `Worker::execute` + `indicator_view` + `tray_appearance`) |
| US-01: Ask AI 錄音中按 Escape 立即取消且不開啟 Result Pop-up | Same path for `Action::AskAi`; `Worker::execute` never invokes `DictationPipeline`; `AppModel::drain_statuses` keeps `ResultPopupState` closed and does not reload history |
| US-01: 剛開始錄音未滿 0.5 秒時按 Escape 立即取消並回到待機 | `SessionController::handle` matches `Shortcut(EscapePressed)` in `State::Listening` unconditionally without checking `MIN_DICTATION` → `Command::Cancel` → `Worker::execute` → `indicator_view` (`None`) |
| US-01: 按 Escape 取消錄音後可立即開始新的錄音 | `SessionController::handle` transitions `State::Listening → State::Idle` on `EscapePressed`; `Worker::execute` clears `self.running = None` and `listening = false`; next `ActionTapped(Dictate)` starts fresh (`IndicatorState::set_status` resets `listening_since` to `now`) |
| US-01: 錄音中按住右側 Command 時按 Escape 仍取消錄音且不誤觸重啟 | `KeyInterpreter::key_down` calls `self.interrupt()` before checking `keycode::ESCAPE`, invalidating the in-progress modifier chord while emitting `EscapePressed` (`consume: true`) |
| US-02: 錄音中按下並放開 Escape 時被本應用攔截，不透傳給前景應用程式 | `SystemSurroundings::is_listening()` (`true`) → `KeyInterpreter` (`swallowing_escape = true`, `consume: true` on down, `KeyDecision::SWALLOW` on up) → `EventTapShortcuts` `tap_callback` returns `null_mut()` |
| US-02: 錄音中長按 Escape 時，當次按壓的重複與放開事件皆不透傳，之後的新按壓恢復透傳 | `KeyInterpreter` (`swallowing_escape` swallows repeats and release even after `Worker` flips `listening` to `false`; `key_up` clears `swallowing_escape`, so the next `Escape` down observes `is_listening() == false` and returns `KeyDecision::PASS`) |
| US-02: 待機狀態下按 Escape 完全透傳給前景應用程式 | `SystemSurroundings::is_listening()` (`false`) → `KeyInterpreter::key_down` returns `KeyDecision::PASS` (`event: None, consume: false`) → `tap_callback` returns original `event` |
| US-02: 處理中（Working）按 Escape 不中止任務且透傳給前景應用程式 | `Worker::execute(Command::StopAndProcess)` sets `listening = false` before `recorder.stop()` / `pipeline.process(...)`; `SystemSurroundings::is_listening()` is `false` → `KeyInterpreter` returns `KeyDecision::PASS`, and `SessionController` stays in `State::Processing` |
| US-02: Result Pop-up 開啟且未錄音時，聚焦狀態按 Escape 仍可關閉 Result Pop-up | `listening` is `false` while `Idle` / `TaskCompleted` → `KeyInterpreter` passes `Escape` through → `ui::result_popup` receives `Key::Escape` when focused → `PopupAction::Close` → `AppModel::close_result_popup` → `AppFocus::hand_back` |

---

## 8. Risks & Open Decisions

- **Risks / trade-offs:**
  - **Changing `EngineHandle` struct fields**: Adding `pub listening: Arc<AtomicBool>` is a small workspace-internal API update (`voice-core` → `app/src/wiring/{real,testing}.rs`). Because `voice-core` and `app` are updated together in this feature branch, all callers compile-check at once.
  - **Existing tests expecting `"Cancelled"` text**: `app/src/indicator.rs`, `app/src/tray.rs`, and `app/src/model.rs` have unit tests asserting `"Cancelled"` display text and 2-second expiry; those tests must be updated to assert immediate hide / Idle appearance, while `crates/voice-core/src/engine.rs` tests continue asserting `Status::Cancelled` from the engine.
  - **Existing `keys.rs` / `shortcuts.rs` tests**: Tests asserting `EscapePressed` with `consume: false` when not listening must be updated to cover both `is_listening() == true` (consumed + emitted + repeat/up swallowed) and `is_listening() == false` (passed through, `event: None`).
- **Open decisions (for implementation):**
  - None — all contracts, atomic orderings, and test updates are fully specified above.
