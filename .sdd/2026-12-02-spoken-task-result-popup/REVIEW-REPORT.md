# Review Report — 2026-12-02-spoken-task-result-popup

Rules: .sdd/REVIEW.md (last updated 2026-12-02)
Design: ARCH.md
Base branch: origin/main

Rounds are appended in order. Never edit a past round; record fixes and dismissals in
later rounds and in the Dismissals table.

---

## Round 1 — BLOCKED

- Date: 2026-12-02
- Reviewer: Gemini 4 Neon (High) / Google Antigravity — fresh context: yes
- Reviewed: `5e8c89499fa4c724eec9dc7d5e0511fa4a6ae703..4e42f6906dd01f181d3742b508adcc2fca5a4222` · working tree dirty (uncommitted `.sdd/` files only; no uncommitted source changes)
- Files reviewed: 28 (ignored: 1 — `.sdd/UL-MAP.md`)
- Scanners: built-in secret checks ran (0) · no external SARIF scanners installed (none configured in `.sdd/security-scanners.json`) · KEV data: 2026-12-01
- Ceiling: no external SAST or dependency scanner installed (manual security pass + built-in secret checks only); 0 outside-diff candidates not reviewed
- Actively exploited (KEV), anywhere in the repo: none (no dependency scanner installed to inventory crates)

### Findings

| ID | Grade | Tags | Location | Failing scenario | Status |
|----|-------|------|----------|------------------|--------|
| R1-1 | Important | | app/src/app.rs:102-123 (and app/src/model.rs:220-225, app/src/ui/result_popup.rs:41-44) | After the 200 ms slide-in settles (`popup_timer_active == false`) while the invisible root viewport counts as hidden (`visible() == Some(false)`), user triggers `Close` (`×` or focused `Escape`), `ToggleSelection`, or `Copy` in the Result Pop-up → `apply_popup_action` mutates `model.result_popup` after `ui::result_popup::show` has already rendered the old frame without requesting a repaint, sending `ViewportCommand::Close` / `RequestPaintWhileHidden`, or arming `model.popup_timer_active` → on the next `logic()` wake-up `take_in_messages` sees `changed == false`, `expired == false`, `popup_needs_paint == false`, skips `VoiceApp::ui`, and leaves the closed viewport open (blank after `Escape`), the toggled selection un-redrawn, or the `"Copied"` badge stuck after 1.5 s | open |
| R1-2 | Important | | app/src/ui/result_popup.rs:112-129 (paired with app/src/result_popup.rs:170-189) | User speaks a long Ask AI instruction (e.g., ~200+ words / ~20+ wrapped lines, or ~12+ lines with the reference selection expanded) → `popup_size` clamps the non-resizable viewport height to `POPUP_MAX_HEIGHT` (420 px) assuming at most 3 instruction lines, while `ui::result_popup::draw` renders `view.instruction` as an unbounded `ui.label` with no `ScrollArea` or `max_height` → the instruction box consumes the entire 420 px card and pushes the primary result `ScrollArea` (`result_popup_body`) off the bottom edge so the AI result cannot be seen or scrolled | open |
| R1-3 | Important | | app/src/model.rs:185-204 | With a previous Ask AI Result Pop-up open (`y = [H - size.y - 48, H - 48]`, width 520 px, always-on-top), user selects > 10,000 characters and presses Right Option + Space → `Engine::start` (`crates/voice-core/src/engine.rs:166-168`) fails in `PreparedAction::prepare` and publishes `Status::Problem(Problem::SelectionTooLong)` without ever emitting `Status::Listening` → `AppModel::drain_statuses` only closes `result_popup` on `Status::Listening`, so both `indicator` (`y = [H - 144, H - 96]`, width 420 px, completely inside the pop-up bounds) and the old `result_popup` render simultaneously, overlapping/obscuring the `"Selection too long"` error pill | open |
| R1-4 | Nit | | app/src/ui/result_popup.rs:152-185 | User scrolls partway down a long Ask AI result (or highlights a text range in `TextEdit::multiline`), closes the pop-up or runs a second Ask AI, and a new long result opens → because `ScrollArea` (`"result_popup_body"`, `"result_popup_selection"`) and its child `TextEdit` reuse static IDs inside the reused `"result_popup"` viewport, egui restores the prior task's scroll offset and selection range instead of opening at the top | open |

Status values: `open` · `fixed in round {k}` · `dismissed (see Dismissals)` · `recorded` (Pre-existing).

### Earlier findings re-checked this round

_None (Round 1)._

### Spec gaps

Business rules a finding revealed that the PRD does not state. Add them to `PRD.md` as
scenarios.

- When a Result Pop-up is open and a new Ask AI attempt is rejected before listening starts (e.g. selection > 10,000 characters), the old Result Pop-up should close so the indicator error message is clearly visible and not obscured.
- A long spoken instruction displayed in the Result Pop-up must be height-bounded (scrollable or truncated) so it can never crowd out the AI result body.

---

## Round 2 — PASS

- Date: 2026-12-02
- Reviewer: Gemini 4 Neon (High) / Google Antigravity — fresh context: yes
- Reviewed: `4e42f6906dd01f181d3742b508adcc2fca5a4222..0c377928a31e093e9f03d27cf39bdc933e03b3b0` · working tree dirty (uncommitted `.sdd/` files only; no uncommitted source changes)
- Files reviewed: 4 (ignored: 1 — `.sdd/UL-MAP.md`)
- Scanners: built-in secret checks ran (0) · no external SARIF scanners installed (none configured in `.sdd/security-scanners.json`) · KEV data: 2026-12-01
- Ceiling: no external SAST or dependency scanner installed (manual security pass + built-in secret checks only); 0 outside-diff candidates not reviewed
- Actively exploited (KEV), anywhere in the repo: none (no dependency scanner installed to inventory crates)

### Findings

_None._

### Earlier findings re-checked this round

| ID | Was | Now | Evidence |
|----|-----|-----|----------|
| R1-1 | open | fixed | `apply_popup_action` (`app/src/app.rs:105-128`) routes `Copy` / `ToggleSelection` / `Close` through `AppModel::mark_popup_copied` (`app/src/model.rs:247-252`), `toggle_popup_selection` (`app/src/model.rs:240-243`), and `close_result_popup` (`app/src/model.rs:287-293`), setting `popup_dirty = true` (and `popup_timer_active = true` on copy), sending `ViewportCommand::Close` on close (`app/src/app.rs:124`, `app/src/ui/result_popup.rs:42`), requesting an immediate repaint (`app/src/app.rs:127`), and scheduling copy expiry with a 20 ms margin (`app/src/app.rs:116`) |
| R1-2 | open | fixed | `view.instruction` is wrapped in a `ScrollArea::vertical().max_height(56.0).auto_shrink([false, true])` at `app/src/ui/result_popup.rs:124-134`, keeping the AI result body visible even with long instructions and expanded reference selection |
| R1-3 | open | fixed | `AppModel::drain_statuses` (`app/src/model.rs:190-205`) now closes an open Result Pop-up on `Status::Problem(_)` (as well as `Listening`, `Working`, `Cancelled`), so `Problem::SelectionTooLong` closes any prior pop-up before showing the indicator pill |
| R1-4 | open | fixed | `ResultPopupState` increments a monotonic `generation` on every `open` (`app/src/result_popup.rs:70-85`) and `ui::result_popup::draw` keys every `ScrollArea` and `TextEdit` by `view.generation` (`app/src/ui/result_popup.rs:125,161,168,183,189`), resetting scroll offset and selection state on new results |

### Spec gaps

_None newly identified in Round 2._

---

## Dismissals

Human-only. A dismissed `Important` finding no longer blocks.

| ID | Dismissed by | Date | Reason |
|----|--------------|------|--------|
| | | | |

---

## Summary

- Current verdict: PASS (round 2 of max 3)
- Open Important: none
- Security findings, all rounds: 0 found · 0 fixed · 0 dismissed
- Pre-existing recorded: 0
