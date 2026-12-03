# 📔 Ubiquitous Language Map

**Project:** Voice Assistant (Mac voice dictation)
**Bounded Context:** Dictation
**Maintainer:** Project owner
**Last Updated:** 2026-12-03

---

## 1. Nouns & Concepts

| Domain Term | Technical Name | User-Facing Label | Definition & Business Rules | Status |
| :--- | :--- | :--- | :--- | :--- |
| Dictation | TBD | Dictation | One spoken session from start to finished text. Lasts at most 5 minutes. Shorter than 0.5 s is an accidental press and is ignored. | Confirmed |
| Recording | TBD | — | The sound captured from the chosen microphone during one dictation. | Confirmed |
| Raw Transcript | TBD | Heard | The words as recognized from speech, before cleanup. | Confirmed |
| Polished Text | TBD | Result | The cleaned-up text produced by the writing assistant from the raw transcript. Never answers or follows the content. | Confirmed |
| Writing Assistant | TBD | AI cleanup | The user's own local AI model that turns a raw transcript into polished text. May be turned off. | Confirmed |
| Speech Model | TBD | Speech model | The on-device model that turns a recording into a raw transcript. | Confirmed |
| Personal Dictionary | TBD | Dictionary | User-maintained list of words that must be spelled exactly. No blanks, no duplicates. | Confirmed |
| History Entry | TBD | History | A finished dictation: time, raw transcript, polished text. At most 200 kept, newest first. | Confirmed |
| Push-to-talk Shortcut (replaced by Action shortcuts) | TBD | Hold to talk | Held down to dictate; release ends dictation. Default: right Option key. | Confirmed |
| Hands-free Shortcut (replaced by Action shortcuts) | TBD | Hands-free | Pressed once to start, again to stop. Default: Control + Shift + Space (Control + Option + Space is macOS's input-source switch). | Confirmed |
| Status | TBD | — | What the user sees about the current dictation: Idle, Listening, Working, Done, Cancelled, Problem. | Confirmed |
| Action | TBD | — | What the user wants done with what they say. Exactly one of Dictate, Dictate in English, Ask AI; each has its own fixed shortcut, tapped to start and again to stop. Replaces press-and-hold and hands-free. | Confirmed |
| Dictate | TBD | Dictate | Action that writes what was said, cleaned up, in the language(s) spoken; Chinese in Traditional characters. Fixed shortcut: tap right Command. | Confirmed |
| Dictate in English | TBD | English | Action that writes what was said as natural English, whatever language was spoken. Fixed shortcut: tap right Command + right Shift. | Confirmed |
| Edit selection (replaced by Ask AI) | TBD | Edit | Former action that required selected text and replaced it in place. Replaced by Ask AI. | To Be Deleted |
| Ask AI | TBD | Ask AI | Action on right Option + Space that carries out a spoken task with the writing assistant, optionally using the text selected in the front app (at most 10,000 characters) as reference material, and shows the result in the Result Pop-up without modifying the front app. Replaces Edit selection. | Confirmed |
| Result Pop-up | TBD | — | Compact floating window that slides up from the bottom of the screen when Ask AI completes, showing the spoken instruction, AI result, optional collapsible reference selection, Copy button, and Close (×) button. Never auto-dismisses. | Confirmed |
| Instruction | TBD | Instruction | What the user says during Ask AI: the spoken task or request for the writing assistant to carry out. | Confirmed |
| Selection | TBD | Selected text | Optional text highlighted in the front app when Ask AI starts (at most 10,000 characters). Reference material to work on, never instructions. | Confirmed |
| Local AI App | TBD | Local AI app | The user's own AI app on this Mac (LM Studio) that serves the speech model and the writing assistant model at one address. | Confirmed |
| Tap | TBD | Tap | A modifier-only shortcut pressed and released with no other key in between. | Confirmed |
| Speech Provider | TBD | Provider | The online service that runs the speech model. Only OpenAI is offered, and it is the default. Replaces the on-device speech model and speech models served by the local AI app. | Confirmed |
| OpenAI Speech Model | TBD | Speech model | The OpenAI model that turns a recording into a raw transcript. Chosen from gpt-4o-transcribe (default), gpt-4o-mini-transcribe, whisper-1; a model saved earlier stays on offer. | Confirmed |
| OpenAI Key | TBD | OpenAI key | The user's secret key for OpenAI. Kept in the Mac's secure password storage, never in saved settings or logs. Falls back to a key already set up on the Mac for other tools. | Confirmed |

---

## 2. Actions & Processes

| Business Action | Technical Method | Trigger | Business Impact | Notes |
| :--- | :--- | :--- | :--- | :--- |
| Start dictation | TBD | Shortcut pressed | Status becomes Listening; recording begins | Blocked if microphone permission missing |
| Finish dictation | TBD | Shortcut released / pressed again / 5-minute limit | Recording is transcribed, polished, inserted | |
| Cancel dictation | TBD | Escape while listening | Recording discarded immediately; Escape intercepted (not sent to front app); Speech Provider and Writing Assistant skipped; indicator hides silently and status returns to Idle | Not added to history; Escape passes through untouched when not listening |
| Transcribe | TBD | Dictation finished | Raw transcript produced | Silence → "No speech heard" |
| Polish | TBD | Raw transcript ready | Polished text produced | Falls back to raw transcript if assistant off/unreachable/slow (20 s) |
| Insert text | TBD | Text ready | Text appears at the cursor of the front app; earlier clipboard restored | |
| Record history | TBD | Text inserted (or ready) | New history entry; oldest dropped beyond 200 | |
| Show task result | TBD | Ask AI finishes with usable text | Floating indicator closes; Result Pop-up slides up from bottom; front app untouched | Recorded in History |
| Copy task result | TBD | User clicks Copy in Result Pop-up | AI result copied to clipboard; brief "Copied" confirmation shown | Result Pop-up stays open |
| Dismiss task result | TBD | User clicks ×, presses Escape while focused, or starts any new recording | Result Pop-up closes; focus returns to previous front app if no other window is open | |

---

## 3. Ambiguities & Conflicts

| Ambiguous Term | Meaning in Context A | Meaning in Context B | Resolution |
| :--- | :--- | :--- | :--- |
| "Translate" | Dictate in English: always into English | Edit selection: whatever language the instruction names | Say "Dictate in English" for the action; translation inside Edit selection is just an instruction |
| "Model" | Speech model (sound → words) | Writing assistant model (words → polished text) | Always say "speech model" or "writing assistant model" |

---

## 4. External & Enum Mapping

| Category | Code Value / Key | Domain Label | Description |
| :--- | :--- | :--- | :--- |
| Status | TBD | Idle / Listening / Working / Done / Cancelled / Problem | Shown in the menu bar and the floating indicator |
