<!-- Title (one line, Conventional Commit style, English):
feat(dictation): cancel recording silently on Escape without invoking AI
-->

## Risk: High

- Touches a Sensitive path — `crates/voice-polish/src/client.rs` (from bundled HTTP client reuse refactor)
- More than 800 changed lines — 3,614 changed lines (+2,172 / −1,442) across 32 non-ignored files (3 feature commits + 6 refactoring commits)
- Changes a public interface (`crates/voice-core`) — `crates/voice-core/src/engine.rs` (`EngineHandle::listening` and `EngineHandle::is_listening()`)
- Owners required: none found
- Warning: Sensitive path `crates/voice-polish/src/client.rs` has no `CODEOWNERS` rule, so the platform will not automatically require owner approval.
- Override: User explicitly proceeded despite `CONTRACT.md` flagging `BR-4` (`🟠 mis-asserted`: failed-start tests assert `!is_listening()` rather than an end-to-end `KeyInterpreter` passthrough check, and `listening` is briefly `true` before `recorder.start()` fails).

## Summary

Pressing `Escape` while recording any action (`Dictate`, `Dictate in English`, or `Ask AI`) now immediately stops and releases the microphone, discards the captured audio without calling the Speech Provider or Writing Assistant, inserts no text, keeps the Result Pop-up closed, records no History Entry, and silently hides the floating indicator while returning the menu-bar icon to `Idle` (no lingering "Cancelled" banner). `Escape` (including press, auto-repeat, and release) is intercepted strictly while `Listening` so it never leaks to the foreground app, and passes through untouched whenever the app is `Idle`, `Working`, or showing a focused Result Pop-up. This branch also includes six follow-up module-deepening refactors across clipboard, polish prompts/client, audio capture, app frame scheduling, settings model loading, and history view-model.

## Changes

| Area | What changed | Lines |
|---|---|---|
| `crates/voice-core` | Expose lock-free `listening: Arc<AtomicBool>` and `is_listening()` on `EngineHandle`, updated across every `Listening` entry/exit | +137 / −10 |
| `crates/voice-macos` | Add `Surroundings::is_listening()`, conditionally intercept/swallow `Escape` (press, repeat, release) only while listening, wire flag through `EventTapShortcuts`/`ShortcutService`, and consolidate clipboard primitives into `clipboard.rs` | +716 / −492 |
| `app` | Hide floating indicator immediately and reset menu-bar tray to `Idle` on `Status::Cancelled`; wire `engine.listening` into `ShortcutService`; deepen `AppModel`, `SettingsSession`/`ModelLoader`, and `HistoryViewModel` | +957 / −703 |
| `crates/voice-audio` | Bind capture sample rate and expose `DeviceHandle` (codebase-improvement refactor) | +203 / −123 |
| `crates/voice-polish` | Unify task prompt rules and reuse HTTP client in `LmStudioPolisher` (codebase-improvement refactor) | +159 / −114 |

## Testing

- `cargo fmt --all -- --check` on `7bf57cf`: passed
- `cargo clippy --workspace --all-targets -- -D warnings` on `7bf57cf`: passed
- `cargo test --workspace` on `7bf57cf`: 671/671 passed (0 failed, 12 ignored live-device/live-LLM integration tests)
- Spec conformance ([CONTRACT.md](.sdd/2026-12-03-escape-cancels-recording/CONTRACT.md)): 14/19 clauses conform (11/11 Gherkin acceptance scenarios conform; 1 mis-asserted `BR-4` overridden by user; 1 partial `NFR-1`; 3 unclear `BR-5`, `NFR-2`, `NFR-3`)
- Independent review ([REVIEW-REPORT.md](.sdd/2026-12-03-escape-cancels-recording/REVIEW-REPORT.md)): 1 round, PASS, reviewer Gemini 4 Neon (fresh context); 0 Important found, 0 fixed, 0 dismissed; 0 security findings

## How to revert

No schema, storage, or migration changes are included; reverting the merge commit is completely safe. Note that reverting the merge commit will also revert the six bundled refactoring commits (`f419505..9ceaf76`).

## Where to look first

1. `crates/voice-polish/src/client.rs:13-75` (~32 lines) — Sensitive path: confirm reusing the `ureq::Agent` inside `LmStudioPolisher` preserves timeouts, error mapping, and never leaks secrets or stale connections.
2. `crates/voice-macos/src/keys.rs:253-302` (~45 lines) — Core feature decision: verify `Escape` is only consumed when `around.is_listening()` is true, auto-repeats and release of a consumed press are swallowed across the `Listening → Idle` transition, and held modifier chords are still interrupted.
3. `crates/voice-core/src/engine.rs:112-204` (~55 lines) — Atomic `listening` flag lifecycle: verify `listening` is set `true` before `recorder.start()` and cleared on every exit path (`abandon_start`, `StopAndProcess`, `Discard`, `Cancel`, shutdown) so `Escape` can never get stuck intercepted.

## Known issues (not introduced here)

- Open `Nit` (`R1-1`, scope-drift): `crates/voice-polish/src/client.rs:13`, `crates/voice-audio/src/recorder.rs:36`, `crates/voice-macos/src/clipboard.rs:1`, `app/src/model.rs:228` — branch bundles six unrelated refactoring commits (`f419505..9ceaf76`) alongside the three feature commits (`3360548..6fd9f31`), elevating PR risk from Medium to High.
