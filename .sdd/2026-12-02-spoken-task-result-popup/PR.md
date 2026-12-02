<!-- Title (one line, Conventional Commit style, English):
feat(ask-ai): deliver spoken AI tasks in a bottom-up result pop-up
-->

## Risk: High

- Sensitive path touched — `crates/voice-polish/src/client.rs` (+28 / −7, test-only updates for `WritingTask::AskAi`), `crates/voice-storage/src/lib.rs` (+36 / −4, test-only updates for `Action::AskAi` persistence and legacy `"EditSelection"` load)
- More than 800 changed lines (excluding Ignore paths `.sdd/**`, `Cargo.lock`) — +2,184 / −250 (2,434 lines across 28 files)
- Changes a public interface (`crates/voice-core`) and serialized history schema — `crates/voice-core/src/action.rs` (`Action::EditSelection` → `Action::AskAi` with `#[serde(alias = "EditSelection")]`, new `Delivery`), `crates/voice-core/src/status.rs` (`Status::TaskCompleted(TaskResult)`), `crates/voice-core/src/lib.rs`, `crates/voice-core/src/pipeline.rs`, `crates/voice-core/src/engine.rs`, `crates/voice-core/src/controller.rs`
- Data compatibility note on revert — upgrading is backward-compatible with legacy `"EditSelection"` entries in `history.json`, but rolling back to an older build after new `"AskAi"` entries are saved will cause older builds to treat `history.json` as unreadable (backing it up and starting fresh)
- Owners required: none found (no `CODEOWNERS`, `.github/CODEOWNERS`, or `docs/CODEOWNERS` file in repository)
- Warning: changed Sensitive paths (`crates/voice-polish/src/client.rs`, `crates/voice-storage/src/lib.rs`) have no `CODEOWNERS` rule, so the hosting platform will not automatically require owner approval
- Override: user explicitly approved proceeding despite 3 low-confidence Jev `disagree` items in `.sdd/2026-12-02-spoken-task-result-popup/CONTRACT.md` (`AC-19` mis-asserted at Jev `shallow 0.28`, `NFR-3` mis-asserted at Jev `shallow 0.21`, and `AC-32` gap at Jev `not-implemented 0.15` where macOS mic permission checks live outside the engine snippet in `app/src/wiring/real.rs`; 0 violations found)

## Summary

The Right Option + Space shortcut is upgraded from "Edit selection" to **Ask AI**, allowing users to speak any task to the local Writing Assistant either with selected text as reference material or with no text selected at all (missing Accessibility permission or blank selection gracefully runs without selection, while selections over 10,000 characters are still refused). Dictate and Dictate in English continue inserting text directly at the front app's cursor, whereas Ask AI never modifies the front app and instead delivers its answer in a bottom-up sliding **Result Pop-up** showing the spoken instruction, an optional collapsed-by-default reference selection preview, a scrollable and selectable read-only result, a Copy button with temporary "Copied" feedback, and manual dismissal via `×` or focused `Escape`. Only one Result Pop-up exists at a time, starting any new recording or hitting a pre-listening error closes an open pop-up so it never overlaps the floating indicator, and legacy "Edit" history entries load seamlessly under the "Ask AI" label.

## Changes

| Area | What changed | Lines |
|---|---|---|
| `app` | Added Result Pop-up state/layout (`result_popup.rs`, `ui/result_popup.rs`), wired `TaskCompleted` / hidden-viewport repaints / focus hand-back in `app.rs` and `model.rs`, and updated indicator, tray, settings, and history labels to "Ask AI" | +1,632 / −47 |
| `crates/voice-core` | Renamed `Action::EditSelection` → `Action::AskAi` (with serde alias), added `Delivery` (`InsertAtCursor` vs `ShowPopup`) and `Status::TaskCompleted(TaskResult)`, made Ask AI selection optional with safe degradation | +356 / −173 |
| `crates/voice-polish` | Split Ask AI prompts for with-selection (strict data/instruction boundary) vs without-selection (direct task execution, Taiwan Traditional Chinese default) and updated client/live tests | +156 / −22 |
| `crates/voice-storage` | Added tests verifying `Action::AskAi` round-trip persistence (with/without `original`) and backward-compatible loading of legacy `"EditSelection"` history files | +36 / −4 |
| `crates/voice-macos` | Updated shortcut and key mapping references from `EditSelection` to `AskAi` | +4 / −4 |

## Testing

- `cargo fmt --all -- --check` on `66410f0`: passed
- `cargo clippy --workspace --all-targets -- -D warnings` on `66410f0`: passed
- `cargo test --workspace` on `66410f0`: 653/653 passed (0 failed; 12 hardware/live-API tests ignored by default: `voice_audio` 1, `voice_macos` 2, `voice_polish` `live_writing_assistant` 9)
- Spec conformance (`.sdd/2026-12-02-spoken-task-result-popup/CONTRACT.md`): 42/46 clauses conform (0 violations; 2 low-confidence `mis-asserted` [`AC-19`, `NFR-3`], 1 low-confidence `gap` [`AC-32`], 1 `unclear` [`NFR-1`])
- Independent review (`.sdd/2026-12-02-spoken-task-result-popup/REVIEW-REPORT.md`): 2 rounds, reviewer Gemini 4 Neon (High) / Google Antigravity (fresh context); 3 Important found (`R1-1`, `R1-2`, `R1-3`), 3 fixed, 0 dismissed by a human; 1 Nit (`R1-4`) fixed; 0 security findings

## How to revert

No feature flag guards this behavior. Reverting the merge commit cleanly removes all code changes, with one data caveat: any `"AskAi"` entries saved to `history.json` after upgrading will not deserialize on an older binary (the older `JsonFile` loader will back up `history.json` and start with empty history). To preserve those entries when rolling back, replace `"action": "AskAi"` with `"action": "EditSelection"` in `history.json` before launching the older build.

## Where to look first

1. `app/src/app.rs:105-171` (~67 lines) — Fixed `R1-1`: verify that `apply_popup_action` and `take_in_messages` send `ViewportCommand::Close`, request repaints while hidden, and schedule `"Copied"` badge expiry even when the invisible root viewport is occluded.
2. `app/src/model.rs:185-293` (~109 lines) — Fixed `R1-1` & `R1-3`: verify that `drain_statuses` closes any open Result Pop-up on `Listening`, `Working`, `Cancelled`, and `Problem` (including pre-listening `Problem::SelectionTooLong`) and only hands focus back when no other window remains open.
3. `app/src/ui/result_popup.rs:112-196` (~85 lines) — Fixed `R1-2` & `R1-4`: verify that the spoken instruction sits inside a height-bounded `ScrollArea` (`max_height(56.0)`) so long instructions cannot crowd out the scrollable/selectable AI result body, and that generation-salted widget IDs reset scroll and selection state on new tasks.

## Known issues (not introduced here)

- None open from independent review (0 pre-existing findings recorded, 0 open Nits).
- End-to-end latency for a 15-second recording (`NFR-1`, target <4 s) depends on external OpenAI STT and local AI server runtime and was not benchmarked in this offline test run.
