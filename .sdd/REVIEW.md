# Review Rules

Project policy for `/review` and `/pr-prep`. Every reviewer reads this file, whichever
model or AI provider runs the review. Keep it short and concrete; add a rule when a
human finds a class of bug the review missed, or when the review keeps raising the same
false alarm.

**Last updated:** 2026-12-02

---

## Fail conditions

A hit on any of these is always `Important`, even if the code otherwise works.

- `crates/voice-core` introduces platform, network, or file I/O dependencies or side effects.
- Business rules placed in `app/` instead of `crates/voice-core` (`app` is wiring and UI only).
- `unwrap()` or `expect()` in non-test code without a documented invariant.
- Spec identifiers (story IDs like `US-01`, scenario numbers, or document names such as `PRD`, `ARCH`, `BRIEF`) in code, comments, test names, or commit messages.
- API keys or secrets (e.g. OpenAI key from Keychain) written to logs, errors, storage files, or UI state.

## Do not report

Never raised, at any grade. Usually what linters and formatters already enforce.

- Formatting, whitespace, or import ordering enforced by `cargo fmt`.
- Warnings already enforced by `cargo clippy --workspace --all-targets -- -D warnings`.
- Naming taste or missing docstrings/comments (other than missing invariant comments on `unwrap()`/`expect()`).

## Ignore paths

Excluded from the reviewed diff and from the size count in `/pr-prep`.

- Cargo.lock
- .sdd/**

## Evidence

- Every finding cites `file:line` and one concrete failing scenario (given this input or state → this wrong result).

## Sensitive paths

Any change under these paths makes the pull request `High` risk in `/pr-prep` and should
be covered by CODEOWNERS (or the platform's equivalent).

- crates/voice-macos/src/keychain.rs
- crates/voice-macos/src/permissions.rs
- crates/voice-stt/src/key.rs
- crates/voice-stt/src/openai.rs
- crates/voice-polish/src/client.rs
- crates/voice-storage/**
- app/Info.plist
- scripts/bundle.sh

## Security scanners

Scanners are configured in `.sdd/security-scanners.json` (see the review skill's
`references/security-scanners.example.json`). Without it, `/review` uses the common
scanners it finds installed.

## Risk thresholds

Used by `/pr-prep`. Counted on changed lines outside Ignore paths.

| Level | Rule |
|---|---|
| High | Touches a Sensitive path, **or** more than 800 changed lines |
| Medium | Changes a data schema, a public interface (`crates/voice-core`), a dependency manifest (`Cargo.toml`) or configuration, **or** more than 300 changed lines |
| Low | Everything else |

---

## Lessons

One line per rule added after an escaped bug or a recurring false alarm, so the reason
survives.

| Date | Rule added or changed | Why |
|---|---|---|
| 2026-12-02 | Initial review rules | Derived from CLAUDE.md, Makefile, and workspace layout |
