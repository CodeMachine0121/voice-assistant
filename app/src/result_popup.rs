//! View-model for the Ask AI result pop-up: lifecycle, bottom-up slide animation,
//! reference-selection toggle, copy feedback, sizing and positioning.
use eframe::egui::{Pos2, Vec2};
use std::time::{Duration, Instant};
use voice_core::{Action, TaskResult};

/// Fixed width of the result pop-up card.
pub const POPUP_WIDTH: f32 = 520.0;
/// Minimum height of the result pop-up card.
pub const POPUP_MIN_HEIGHT: f32 = 160.0;
/// Maximum height of the result pop-up card (longer results scroll inside).
pub const POPUP_MAX_HEIGHT: f32 = 420.0;
/// Resting gap between the bottom of the pop-up card and the bottom edge of the screen.
pub const POPUP_BOTTOM_MARGIN: f32 = 48.0;
/// How long the bottom-up slide-in animation runs.
pub const SLIDE_DURATION: Duration = Duration::from_millis(200);
/// Vertical distance (in logical points) the card rises during slide-in.
pub const SLIDE_OFFSET: f32 = 44.0;
/// Target frame cadence while the slide-in animation is running.
const SLIDE_FRAME: Duration = Duration::from_millis(16);
/// How long the "Copied" confirmation badge stays visible.
pub const COPIED_FEEDBACK: Duration = Duration::from_millis(1500);

/// User interaction emitted by the result pop-up viewport.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PopupAction {
    Copy,
    ToggleSelection,
    Close,
}

/// Optional reference selection shown in a collapsible section.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectionPreview<'a> {
    pub text: &'a str,
    pub char_count: usize,
    pub expanded: bool,
}

/// Snapshot of everything the result pop-up renderer needs for one frame.
#[derive(Debug, Clone, PartialEq)]
pub struct ResultPopupView<'a> {
    /// Monotonic counter incremented on every `open`, used to reset scroll and selection state.
    pub generation: u64,
    pub action: Action,
    pub chip: &'static str,
    pub instruction: &'a str,
    pub result: &'a str,
    pub selection: Option<SelectionPreview<'a>>,
    pub copied: bool,
    /// Ease-out progress in `[0.0, 1.0]` driving upward slide position and opacity.
    pub slide_progress: f32,
    /// Target window size clamped to `[POPUP_MIN_HEIGHT, POPUP_MAX_HEIGHT]`.
    pub size: Vec2,
}

#[derive(Debug, Clone)]
struct OpenPopup {
    generation: u64,
    task: TaskResult,
    opened_at: Instant,
    selection_expanded: bool,
    copied_at: Option<Instant>,
}

/// Owns the open/closed state, timers, and repaint tracking of the result pop-up.
#[derive(Debug, Clone, Default)]
pub struct ResultPopupState {
    open: Option<OpenPopup>,
    next_generation: u64,
    /// Whether an active animation or feedback timer was running on the previous poll.
    timer_active: bool,
    /// Whether a state change happened since the last polled frame.
    dirty: bool,
}

impl ResultPopupState {
    /// Opens (or replaces) the pop-up with `task`, starting the bottom-up slide at `now`.
    pub fn open(&mut self, task: TaskResult, now: Instant) {
        self.next_generation = self.next_generation.wrapping_add(1);
        self.open = Some(OpenPopup {
            generation: self.next_generation,
            task,
            opened_at: now,
            selection_expanded: false,
            copied_at: None,
        });
        self.timer_active = true;
        self.dirty = true;
    }

    /// Closes the pop-up; returns `true` if it was open.
    pub fn close(&mut self) -> bool {
        if self.open.take().is_some() {
            self.timer_active = false;
            self.dirty = true;
            true
        } else {
            false
        }
    }

    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }

    /// Toggles the collapsible reference selection preview when a selection is present.
    pub fn toggle_selection(&mut self) {
        if let Some(open) = &mut self.open {
            if open.task.selection.is_some() {
                open.selection_expanded = !open.selection_expanded;
                self.dirty = true;
            }
        }
    }

    /// Marks the result as copied at `now` and returns the result text for the clipboard.
    pub fn mark_copied(&mut self, now: Instant) -> Option<String> {
        let open = self.open.as_mut()?;
        open.copied_at = Some(now);
        self.timer_active = true;
        self.dirty = true;
        Some(open.task.result.clone())
    }

    /// `true` while the pop-up has a pending state change, an active animation/feedback
    /// timer, or on the exact frame a timer finishes so hidden viewports paint the settled state.
    pub fn poll_paint(&mut self, now: Instant) -> bool {
        let active = self.next_repaint(now).is_some();
        let dirty = std::mem::take(&mut self.dirty);
        let paint = dirty || active || self.timer_active;
        self.timer_active = active;
        paint
    }

    /// Computes what should be drawn at `now`; `None` when closed.
    pub fn view(&self, now: Instant) -> Option<ResultPopupView<'_>> {
        let open = self.open.as_ref()?;
        let selection = open.task.selection.as_deref().map(|text| SelectionPreview {
            text,
            char_count: text.chars().count(),
            expanded: open.selection_expanded,
        });
        let copied = open
            .copied_at
            .is_some_and(|at| now.saturating_duration_since(at) < COPIED_FEEDBACK);
        let slide_progress = slide_progress(now.saturating_duration_since(open.opened_at));
        let size = popup_size(
            &open.task.instruction,
            &open.task.result,
            selection.as_ref(),
        );
        Some(ResultPopupView {
            generation: open.generation,
            action: open.task.action,
            chip: open.task.action.label(),
            instruction: &open.task.instruction,
            result: &open.task.result,
            selection,
            copied,
            slide_progress,
            size,
        })
    }

    /// How soon the UI needs another frame (during slide-in or while the `Copied` badge is active).
    /// Returns `None` once settled: the pop-up never auto-dismisses.
    pub fn next_repaint(&self, now: Instant) -> Option<Duration> {
        let open = self.open.as_ref()?;
        let mut soonest: Option<Duration> = None;
        let slide_elapsed = now.saturating_duration_since(open.opened_at);
        if slide_elapsed < SLIDE_DURATION {
            let remaining = SLIDE_DURATION - slide_elapsed;
            soonest = Some(SLIDE_FRAME.min(remaining));
        }
        if let Some(copied_at) = open.copied_at {
            let copy_elapsed = now.saturating_duration_since(copied_at);
            if copy_elapsed < COPIED_FEEDBACK {
                let remaining = COPIED_FEEDBACK - copy_elapsed;
                soonest = Some(soonest.map_or(remaining, |s| s.min(remaining)));
            }
        }
        soonest
    }
}

/// Ease-out cubic progress in `[0.0, 1.0]` over `SLIDE_DURATION`.
fn slide_progress(elapsed: Duration) -> f32 {
    if elapsed >= SLIDE_DURATION {
        return 1.0;
    }
    let raw = (elapsed.as_secs_f32() / SLIDE_DURATION.as_secs_f32()).clamp(0.0, 1.0);
    1.0 - (1.0 - raw).powi(3)
}

/// Estimates a comfortable card height for the content, clamped to `[POPUP_MIN_HEIGHT, POPUP_MAX_HEIGHT]`.
pub fn popup_size(
    instruction: &str,
    result: &str,
    selection: Option<&SelectionPreview<'_>>,
) -> Vec2 {
    if instruction.is_empty() && result.is_empty() && selection.is_none() {
        return Vec2::new(POPUP_WIDTH, POPUP_MIN_HEIGHT);
    }
    let instruction_lines = estimate_lines(instruction, 48).min(3) as f32;
    let result_lines = estimate_lines(result, 42).max(2) as f32;
    let selection_height = match selection {
        None => 0.0,
        Some(sel) if !sel.expanded => 32.0,
        Some(sel) => {
            let lines = estimate_lines(sel.text, 52).clamp(1, 4) as f32;
            44.0 + lines * 18.0
        }
    };
    let chrome = 136.0;
    let estimated = chrome + instruction_lines * 18.0 + selection_height + result_lines * 22.0;
    Vec2::new(
        POPUP_WIDTH,
        estimated.clamp(POPUP_MIN_HEIGHT, POPUP_MAX_HEIGHT),
    )
}

/// Rough wrapped-line count used to pick initial viewport height.
fn estimate_lines(text: &str, chars_per_line: usize) -> usize {
    if text.is_empty() {
        return 1;
    }
    text.split('\n')
        .map(|line| {
            // CJK characters are roughly double width compared to ASCII.
            let visual_units: usize = line.chars().map(|c| if c.is_ascii() { 1 } else { 2 }).sum();
            visual_units.max(1).div_ceil(chars_per_line)
        })
        .sum()
}

/// Top-left corner that centres the pop-up horizontally on `monitor`, sliding upward
/// toward `POPUP_BOTTOM_MARGIN` above the bottom edge and never leaving small screens.
pub fn popup_position(monitor: Vec2, size: Vec2, slide_progress: f32) -> Pos2 {
    let t = if slide_progress.is_finite() {
        slide_progress.clamp(0.0, 1.0)
    } else {
        1.0
    };
    let x = ((monitor.x - size.x) / 2.0).max(0.0);
    let max_y = (monitor.y - size.y).max(0.0);
    let rest_y = (monitor.y - size.y - POPUP_BOTTOM_MARGIN).max(0.0);
    let y = (rest_y + SLIDE_OFFSET * (1.0 - t)).min(max_y);
    Pos2::new(x, y)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    fn sample_task(selection: Option<&str>, result: &str) -> TaskResult {
        TaskResult {
            action: Action::AskAi,
            instruction: "翻成英文".into(),
            selection: selection.map(str::to_string),
            result: result.into(),
        }
    }

    #[test]
    fn starts_closed_and_idle() {
        let now = Instant::now();
        let mut state = ResultPopupState::default();
        assert!(!state.is_open());
        assert_eq!(state.view(now), None);
        assert_eq!(state.next_repaint(now), None);
        assert_eq!(state.mark_copied(now), None);
        assert!(!state.close());
        state.toggle_selection();
        assert!(!state.is_open());
    }

    #[test]
    fn opening_without_selection_exposes_instruction_result_and_slide_progress() {
        let t0 = Instant::now();
        let mut state = ResultPopupState::default();
        state.open(sample_task(None, "We have a meeting tomorrow."), t0);

        assert!(state.is_open());
        let start = state.view(t0).unwrap();
        assert_eq!(start.action, Action::AskAi);
        assert_eq!(start.chip, "Ask AI");
        assert_eq!(start.instruction, "翻成英文");
        assert_eq!(start.result, "We have a meeting tomorrow.");
        assert_eq!(start.selection, None);
        assert!(!start.copied);
        assert_eq!(start.slide_progress, 0.0);

        let mid = state.view(t0 + SLIDE_DURATION / 2).unwrap();
        assert!(mid.slide_progress > 0.5 && mid.slide_progress < 1.0);

        let done = state.view(t0 + SLIDE_DURATION).unwrap();
        assert_eq!(done.slide_progress, 1.0);
    }

    #[test]
    fn selection_preview_starts_collapsed_and_toggles_open_and_closed() {
        let t0 = Instant::now();
        let mut state = ResultPopupState::default();
        state.open(
            sample_task(Some("我們明天開會"), "We have a meeting tomorrow."),
            t0,
        );

        let collapsed = state.view(t0).unwrap();
        assert_eq!(
            collapsed.selection,
            Some(SelectionPreview {
                text: "我們明天開會",
                char_count: 6,
                expanded: false,
            })
        );
        let collapsed_height = collapsed.size.y;

        state.toggle_selection();
        let expanded = state.view(t0).unwrap();
        assert_eq!(expanded.selection.as_ref().map(|s| s.expanded), Some(true));
        assert!(expanded.size.y >= collapsed_height);

        state.toggle_selection();
        assert_eq!(
            state
                .view(t0)
                .unwrap()
                .selection
                .as_ref()
                .map(|s| s.expanded),
            Some(false)
        );
    }

    #[test]
    fn toggling_selection_without_selection_is_a_noop() {
        let t0 = Instant::now();
        let mut state = ResultPopupState::default();
        state.open(sample_task(None, "Done."), t0);
        state.toggle_selection();
        assert_eq!(state.view(t0).unwrap().selection, None);
    }

    #[test]
    fn long_results_clamp_to_max_height_and_short_results_keep_min_height() {
        let short = popup_size("", "", None);
        assert_eq!(short.x, POPUP_WIDTH);
        assert_eq!(short.y, POPUP_MIN_HEIGHT);

        let one_line = popup_size("hi", "Hello.", None);
        assert_eq!(one_line.x, POPUP_WIDTH);
        assert!(one_line.y >= POPUP_MIN_HEIGHT && one_line.y < POPUP_MAX_HEIGHT);

        let long_result = (0..40)
            .map(|i| format!("Line {i}: a long line of output text"))
            .collect::<Vec<_>>()
            .join("\n");
        let long = popup_size("summarize", &long_result, None);
        assert_eq!(long.x, POPUP_WIDTH);
        assert_eq!(long.y, POPUP_MAX_HEIGHT);
    }

    #[test]
    fn position_slides_upward_to_bottom_center_and_never_leaves_tiny_screen() {
        let monitor = Vec2::new(1440.0, 900.0);
        let size = Vec2::new(POPUP_WIDTH, 240.0);
        let rest_y = monitor.y - size.y - POPUP_BOTTOM_MARGIN;

        let start = popup_position(monitor, size, 0.0);
        let end = popup_position(monitor, size, 1.0);
        assert_eq!(start.x, (monitor.x - size.x) / 2.0);
        assert_eq!(end, Pos2::new((monitor.x - size.x) / 2.0, rest_y));
        assert!(start.y > end.y);
        assert_eq!(start.y, rest_y + SLIDE_OFFSET);

        let tiny = popup_position(Vec2::new(200.0, 100.0), size, 0.0);
        assert_eq!(tiny, Pos2::new(0.0, 0.0));

        assert_eq!(popup_position(monitor, size, f32::NAN), end);
    }

    #[test]
    fn copy_returns_result_shows_copied_for_1500ms_and_keeps_popup_open() {
        let t0 = Instant::now();
        let mut state = ResultPopupState::default();
        state.open(sample_task(None, "We have a meeting tomorrow."), t0);

        let copied = state.mark_copied(t0 + ms(300));
        assert_eq!(copied.as_deref(), Some("We have a meeting tomorrow."));
        assert!(state.is_open());
        assert!(state.view(t0 + ms(300)).unwrap().copied);
        assert!(
            state
                .view(t0 + ms(300) + COPIED_FEEDBACK - ms(1))
                .unwrap()
                .copied
        );
        assert!(!state.view(t0 + ms(300) + COPIED_FEEDBACK).unwrap().copied);
        assert!(state.is_open());
    }

    #[test]
    fn popup_never_auto_dismisses_and_stops_repainting_once_settled() {
        let t0 = Instant::now();
        let mut state = ResultPopupState::default();
        state.open(sample_task(None, "Answer."), t0);

        assert!(state.next_repaint(t0).is_some());
        assert!(state.next_repaint(t0).unwrap() <= SLIDE_FRAME);
        assert_eq!(state.next_repaint(t0 + SLIDE_DURATION), None);
        assert!(state.view(t0 + Duration::from_secs(3600)).is_some());
    }

    #[test]
    fn next_repaint_tracks_both_slide_and_copied_timers() {
        let t0 = Instant::now();
        let mut state = ResultPopupState::default();
        state.open(sample_task(None, "Answer."), t0);
        state.mark_copied(t0);

        assert!(state.next_repaint(t0).unwrap() <= SLIDE_FRAME);
        assert_eq!(
            state.next_repaint(t0 + SLIDE_DURATION),
            Some(COPIED_FEEDBACK - SLIDE_DURATION)
        );
        assert_eq!(state.next_repaint(t0 + COPIED_FEEDBACK), None);
    }

    #[test]
    fn closing_returns_whether_popup_was_open_and_reopening_resets_state() {
        let t0 = Instant::now();
        let mut state = ResultPopupState::default();
        state.open(sample_task(Some("原文"), "Result 1"), t0);
        let first_gen = state.view(t0).unwrap().generation;
        state.toggle_selection();
        state.mark_copied(t0);

        assert!(state.close());
        assert!(!state.close());
        assert!(!state.is_open());

        state.open(sample_task(Some("原文 2"), "Result 2"), t0 + ms(500));
        let view = state.view(t0 + ms(500)).unwrap();
        assert_ne!(view.generation, first_gen);
        assert!(!view.copied);
        assert!(!view.selection.unwrap().expanded);
        assert_eq!(view.result, "Result 2");
    }

    #[test]
    fn poll_paint_tracks_dirty_changes_timers_and_settled_frame() {
        let t0 = Instant::now();
        let mut state = ResultPopupState::default();
        assert!(!state.poll_paint(t0));

        state.open(sample_task(None, "Answer."), t0);
        assert!(state.poll_paint(t0));
        let settled = t0 + SLIDE_DURATION;
        assert!(state.poll_paint(settled), "paints final settled frame");
        assert!(!state.poll_paint(settled), "idle once settled");

        // Toggling without a selection is a no-op and does not dirty the state.
        state.toggle_selection();
        assert!(!state.poll_paint(settled));

        // Copying activates feedback and fires once more when feedback expires.
        assert!(state.mark_copied(settled).is_some());
        assert!(state.poll_paint(settled));
        let expired = settled + COPIED_FEEDBACK;
        assert!(state.poll_paint(expired));
        assert!(!state.poll_paint(expired));

        // Closing dirties once then returns to idle.
        assert!(state.close());
        assert!(state.poll_paint(expired));
        assert!(!state.poll_paint(expired));
    }
}
