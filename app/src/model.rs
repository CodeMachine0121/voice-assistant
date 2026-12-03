//! State of the running app, apart from how it is drawn.
use crate::focus::FocusRequest;
use crate::history_view::HistoryViewModel;
use crate::indicator::IndicatorState;
use crate::permissions_view::{PermissionRow, PermissionSnapshot};
use crate::result_popup::{PopupAction, ResultPopupState};
use crate::settings_form::{assistant_choices, SettingsForm};
use crate::tasks::ModelLoader;
use crate::tray::{tray_appearance, TrayAppearance, TrayCommand};
use crate::wiring::{SaveError, Services, SettingsChange};
use crossbeam_channel::Receiver;
use std::time::{Duration, Instant};
use voice_core::{History, Settings, Status};
use voice_stt::KeyStatus;

/// Small wake-up margin added to timed expiry waits so the frame lands after expiry.
const TIMER_SLACK: Duration = Duration::from_millis(20);

/// What the UI shell needs to do after one `AppModel::tick`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FramePlan {
    pub quit: bool,
    /// Request a painted frame even when the invisible root viewport counts as hidden.
    pub paint_while_hidden: bool,
    /// When the next timed update (indicator expiry or pop-up animation/feedback) falls due.
    pub next_repaint: Option<Duration>,
    /// Menu-bar icon appearance for the current effective status.
    pub tray: TrayAppearance,
}

/// Side effects for the UI shell to perform after a result pop-up action.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PopupOutcome {
    pub copy_text: Option<String>,
    pub close_viewport: bool,
    pub repaint_after: Option<Duration>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Notice {
    Saved,
    Problem(String),
}

/// What the Settings footer shows next to the Save button.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FooterState {
    Idle,
    Saved,
    Problem(String),
}

/// One opening of the Settings window: the form being edited and its background work.
pub struct SettingsSession {
    pub form: SettingsForm,
    stored: Settings,
    /// Input devices, read when the window opened.
    pub devices: Vec<String>,
    pub models: ModelLoader,
    pub notice: Option<Notice>,
    /// Where the OpenAI key comes from. Read when the window opens and after the key
    /// changes, never per frame: every read may reach the Keychain.
    pub key_status: KeyStatus,
    /// What macOS allows, re-read while the window is open.
    pub permissions: PermissionSnapshot,
}

impl SettingsSession {
    pub fn open(services: &Services) -> Self {
        let stored = services.settings_store.load();
        let mut session = Self {
            form: SettingsForm::from_settings(&stored),
            stored,
            devices: (services.list_input_devices)(),
            models: ModelLoader::new(),
            notice: None,
            key_status: services.speech_key.status(),
            permissions: PermissionSnapshot::take(&services.permissions, Instant::now()),
        };
        // The model lists are asked for as soon as the window opens.
        session.refresh_models(services);
        session
    }

    /// Device names for the picker; a chosen device that is not plugged in stays listed.
    pub fn microphone_options(&self) -> Vec<String> {
        let mut options = self.devices.clone();
        if let Some(chosen) = &self.form.microphone {
            if !options.contains(chosen) {
                options.push(chosen.clone());
            }
        }
        options
    }

    /// Writing model choices for the picker, preserving any saved model no longer listed.
    pub fn assistant_choices(&self) -> Vec<String> {
        assistant_choices(self.models.models(), &self.form.assistant_model)
    }

    pub fn refresh_models(&mut self, services: &Services) {
        self.models.refresh(
            services.list_models.clone(),
            &self.form.assistant_url,
            services.repaint.clone(),
        );
    }

    /// Takes in what the background work has reported so far.
    pub fn drain_tasks(&mut self) {
        self.models.poll();
    }

    pub fn can_save(&self) -> bool {
        self.form.problem().is_none()
    }

    pub fn is_dirty(&self) -> bool {
        self.form.is_changed_from(&self.stored)
    }

    pub fn save_enabled(&self) -> bool {
        self.can_save() && self.is_dirty()
    }

    /// Whether the currently stored Keychain entry can be removed from Settings.
    pub fn can_remove_key(&self) -> bool {
        matches!(self.key_status, KeyStatus::Saved | KeyStatus::Unreadable)
    }

    /// Status message or badge shown in the Settings footer.
    pub fn footer_state(&self) -> FooterState {
        match &self.notice {
            Some(Notice::Saved) if !self.is_dirty() => FooterState::Saved,
            Some(Notice::Problem(message)) => FooterState::Problem(message.clone()),
            _ => self
                .form
                .address_problem()
                .map_or(FooterState::Idle, |p| FooterState::Problem(p.to_string())),
        }
    }

    /// Permission rows refreshed at most once per `permissions_view::RECHECK_EVERY`.
    pub fn permission_rows(&mut self, services: &Services, now: Instant) -> Vec<PermissionRow> {
        self.permissions
            .current(&services.permissions, now)
            .to_vec()
    }

    pub fn save(&mut self, services: &Services) {
        if let Some(problem) = self.form.problem() {
            self.notice = Some(Notice::Problem(problem));
            return;
        }
        // A word typed but not yet added would otherwise be silently dropped.
        self.form.add_word();
        let settings = self.form.to_settings();
        let change = SettingsChange {
            settings: settings.clone(),
            new_key: self.form.typed_key().map(str::to_string),
        };
        match (services.save_settings)(&change) {
            Ok(()) => {
                self.key_status = services.speech_key.status();
                self.form = SettingsForm::from_settings(&settings);
                self.stored = settings;
                self.notice = Some(Notice::Saved);
            }
            Err(SaveError::Key(e)) => {
                self.notice = Some(Notice::Problem(format!(
                    "Could not save the OpenAI key: {e}"
                )))
            }
            Err(SaveError::Settings(e)) => {
                self.notice = Some(Notice::Problem(format!("Could not save: {e}")))
            }
        }
    }
}

impl SettingsSession {
    /// Forgets the saved OpenAI key right away (not waiting for Save).
    pub fn remove_key(&mut self, services: &Services) {
        self.notice = match services.speech_key.remove() {
            Ok(()) => {
                self.key_status = services.speech_key.status();
                None
            }
            Err(e) => Some(Notice::Problem(format!(
                "Could not remove the OpenAI key: {e}"
            ))),
        };
    }
}

pub struct AppModel {
    pub indicator: IndicatorState,
    pub result_popup: ResultPopupState,
    /// Last loaded history, shown by the History window.
    pub history: History,
    pub history_view: HistoryViewModel,
    pub history_open: bool,
    pub settings: Option<SettingsSession>,
    /// The Settings window should come to the front.
    pub settings_focus: FocusRequest,
    /// The History window should come to the front.
    pub history_focus: FocusRequest,
    pub quit_requested: bool,
}

impl AppModel {
    pub fn new(now: Instant) -> Self {
        Self {
            indicator: IndicatorState::new(now),
            result_popup: ResultPopupState::default(),
            history: History::default(),
            history_view: HistoryViewModel::default(),
            history_open: false,
            settings: None,
            settings_focus: FocusRequest::default(),
            history_focus: FocusRequest::default(),
            quit_requested: false,
        }
    }

    /// Processes all pending engine statuses and tray commands at `now`, returning
    /// the complete frame plan (quit, hidden-paint wake-up, next timer, and tray appearance).
    pub fn tick(
        &mut self,
        services: &Services,
        commands: &Receiver<TrayCommand>,
        now: Instant,
    ) -> FramePlan {
        let mut changed = self.drain_statuses(services, now);
        for command in commands.try_iter() {
            changed = true;
            self.handle_command(command, services, now);
        }
        let tray = tray_appearance(&self.indicator.effective_status(now));
        if self.quit_requested {
            return FramePlan {
                quit: true,
                paint_while_hidden: false,
                next_repaint: None,
                tray,
            };
        }
        let expired = self.indicator.take_expiry(now);
        let popup_paint = self.result_popup.poll_paint(now);
        let indicator_wait = self.indicator.time_to_expiry(now).map(|w| w + TIMER_SLACK);
        let popup_wait = self.result_popup.next_repaint(now);
        let next_repaint = match (indicator_wait, popup_wait) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
        FramePlan {
            quit: false,
            paint_while_hidden: changed || expired || popup_paint,
            next_repaint,
            tray,
        }
    }

    /// Takes in every status the engine has published; history is reloaded after each
    /// finished action (Done, TaskCompleted, or a problem that may still have recorded
    /// an entry). Any status that shows the bottom floating indicator (listening,
    /// working, cancelled, or a problem such as selection-too-long before listening)
    /// closes an open result pop-up so the two never overlap. `true` when any status arrived.
    pub fn drain_statuses(&mut self, services: &Services, now: Instant) -> bool {
        let mut any = false;
        for status in services.engine.status.try_iter() {
            any = true;
            match status {
                Status::Listening { .. } | Status::Working(_) | Status::Cancelled => {
                    self.close_result_popup(services);
                    self.indicator.set_status(status, now);
                }
                Status::TaskCompleted(task) => {
                    self.history = services.history_store.load();
                    self.indicator.set_status(Status::Idle, now);
                    self.result_popup.open(task, now);
                }
                Status::Problem(_) => {
                    self.close_result_popup(services);
                    self.history = services.history_store.load();
                    self.indicator.set_status(status, now);
                }
                Status::Done => {
                    self.history = services.history_store.load();
                    self.indicator.set_status(status, now);
                }
                Status::Idle => {
                    self.indicator.set_status(status, now);
                }
            }
        }
        any
    }

    /// Applies one user action from the result pop-up and reports any UI side effects.
    pub fn handle_popup_action(
        &mut self,
        services: &Services,
        action: PopupAction,
        now: Instant,
    ) -> PopupOutcome {
        match action {
            PopupAction::Copy => {
                let copy_text = self.result_popup.mark_copied(now);
                let repaint_after = copy_text
                    .as_ref()
                    .and_then(|_| self.result_popup.next_repaint(now))
                    .map(|wait| wait + TIMER_SLACK);
                PopupOutcome {
                    copy_text,
                    close_viewport: false,
                    repaint_after,
                }
            }
            PopupAction::ToggleSelection => {
                self.result_popup.toggle_selection();
                PopupOutcome::default()
            }
            PopupAction::Close => {
                self.close_result_popup(services);
                PopupOutcome {
                    copy_text: None,
                    close_viewport: true,
                    repaint_after: None,
                }
            }
        }
    }

    /// Opening a window also brings it to the front with keyboard focus, whether it
    /// is new or already open behind other apps' windows.
    pub fn handle_command(&mut self, command: TrayCommand, services: &Services, now: Instant) {
        match command {
            TrayCommand::Settings => {
                if self.settings.is_none() {
                    self.settings = Some(SettingsSession::open(services));
                }
                (services.app_focus.bring_to_front)();
                self.settings_focus.request(now);
            }
            TrayCommand::History => {
                self.history = services.history_store.load();
                self.history_open = true;
                (services.app_focus.bring_to_front)();
                self.history_focus.request(now);
            }
            TrayCommand::Quit => self.quit_requested = true,
        }
    }

    pub fn close_settings(&mut self, services: &Services) {
        self.settings = None;
        self.settings_focus.cancel();
        self.hand_back_after_last_window(services);
    }

    pub fn close_history(&mut self, services: &Services) {
        self.history_open = false;
        self.history_focus.cancel();
        self.hand_back_after_last_window(services);
    }

    pub fn close_result_popup(&mut self, services: &Services) {
        if self.result_popup.close() {
            self.hand_back_after_last_window(services);
        }
    }

    /// Once no window is left, the app the user was in gets focus back, so the next
    /// dictation pastes there and not into this app.
    fn hand_back_after_last_window(&self, services: &Services) {
        if self.settings.is_none() && !self.history_open && !self.result_popup.is_open() {
            (services.app_focus.hand_back)();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tasks::ModelsState;
    use crate::wiring::testing::{test_services, FocusMove, Probe};
    use chrono::Local;
    use crossbeam_channel::unbounded;
    use std::sync::Mutex;
    use std::time::Duration;
    use voice_core::{Action, HistoryEntry, Problem, TaskResult};

    fn entry(text: &str) -> HistoryEntry {
        HistoryEntry {
            at: Local::now(),
            action: Action::Dictate,
            original: None,
            raw: format!("raw {text}"),
            polished: text.to_string(),
        }
    }

    fn store_history(services: &Services, texts: &[&str]) {
        let mut history = History::default();
        for t in texts {
            history.record(entry(t));
        }
        services.history_store.save(&history).unwrap();
    }

    fn publish(probe: &Probe, statuses: &[Status]) {
        for s in statuses {
            probe.send_status(s.clone());
        }
    }

    fn wait_for_models(session: &mut SettingsSession) {
        for _ in 0..200 {
            session.drain_tasks();
            if !session.models.is_loading() {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!(
            "background work did not finish: {:?}",
            session.models.state()
        );
    }

    #[test]
    fn statuses_reach_the_indicator() {
        let (services, probe) = test_services();
        let now = Instant::now();
        let mut model = AppModel::new(now);
        publish(&probe, &[Status::Working(Action::DictateInEnglish)]);
        model.drain_statuses(&services, now);
        assert_eq!(model.indicator.view(now).unwrap().text, "Translating…");
    }

    #[test]
    fn the_latest_status_wins() {
        let (services, probe) = test_services();
        let now = Instant::now();
        let mut model = AppModel::new(now);
        publish(
            &probe,
            &[
                Status::Listening {
                    action: Action::Dictate,
                    level: 0.2,
                },
                Status::Problem(Problem::NoSpeech),
            ],
        );
        model.drain_statuses(&services, now);
        assert_eq!(model.indicator.view(now).unwrap().text, "No speech heard");
    }

    #[test]
    fn done_reloads_history() {
        let (services, probe) = test_services();
        let now = Instant::now();
        let mut model = AppModel::new(now);
        store_history(&services, &["Hello."]);
        publish(&probe, &[Status::Done]);
        model.drain_statuses(&services, now);
        assert_eq!(model.history.entries().len(), 1);
    }

    #[test]
    fn saving_keeps_a_word_typed_but_not_yet_added() {
        let (services, _probe) = test_services();
        let mut session = SettingsSession::open(&services);
        session.form.new_word = "Kubernetes".to_string();
        session.save(&services);
        assert_eq!(session.notice, Some(Notice::Saved));
        assert_eq!(
            services.settings_store.load().dictionary.words(),
            ["Kubernetes".to_string()]
        );
        assert!(session.form.new_word.is_empty());
    }

    #[test]
    fn a_problem_outcome_also_reloads_history() {
        let (services, probe) = test_services();
        let now = Instant::now();
        let mut model = AppModel::new(now);
        store_history(&services, &["hello there"]);
        publish(
            &probe,
            &[Status::Problem(Problem::AssistantUnreachable(
                Action::Dictate,
            ))],
        );
        model.drain_statuses(&services, now);
        assert_eq!(model.history.entries().len(), 1);
    }

    #[test]
    fn other_statuses_leave_history_alone() {
        let (services, probe) = test_services();
        let now = Instant::now();
        let mut model = AppModel::new(now);
        store_history(&services, &["Hello."]);
        publish(
            &probe,
            &[Status::Working(Action::Dictate), Status::Cancelled],
        );
        model.drain_statuses(&services, now);
        assert!(model.history.entries().is_empty());
    }

    #[test]
    fn history_command_reloads_and_opens() {
        let (services, _probe) = test_services();
        let mut model = AppModel::new(Instant::now());
        store_history(&services, &["a", "b"]);
        model.handle_command(TrayCommand::History, &services, Instant::now());
        assert!(model.history_open);
        assert_eq!(model.history.entries().len(), 2);
        model.close_history(&services);
        assert!(!model.history_open);
    }

    #[test]
    fn settings_command_opens_once() {
        let (services, _probe) = test_services();
        let mut model = AppModel::new(Instant::now());
        model.handle_command(TrayCommand::Settings, &services, Instant::now());
        model.settings.as_mut().unwrap().form.assistant_model = "edited".into();
        model.handle_command(TrayCommand::Settings, &services, Instant::now());
        assert_eq!(
            model.settings.as_ref().unwrap().form.assistant_model,
            "edited"
        );
        model.close_settings(&services);
        assert!(model.settings.is_none());
    }

    #[test]
    fn opening_settings_brings_it_to_the_front() {
        let (services, probe) = test_services();
        let now = Instant::now();
        let mut model = AppModel::new(now);
        model.handle_command(TrayCommand::Settings, &services, now);
        assert_eq!(probe.times_brought_to_front(), 1);
        assert!(model.settings_focus.poll(false, now));
        assert!(!model.history_focus.poll(false, now));
    }

    #[test]
    fn choosing_settings_again_brings_the_open_window_back_to_the_front() {
        let (services, probe) = test_services();
        let now = Instant::now();
        let mut model = AppModel::new(now);
        model.handle_command(TrayCommand::Settings, &services, now);
        assert!(
            !model.settings_focus.poll(true, now),
            "focused: request done"
        );

        model.handle_command(TrayCommand::Settings, &services, now);

        assert_eq!(probe.times_brought_to_front(), 2);
        assert!(model.settings_focus.poll(false, now));
    }

    #[test]
    fn opening_history_brings_it_to_the_front_every_time() {
        let (services, probe) = test_services();
        let now = Instant::now();
        let mut model = AppModel::new(now);
        model.handle_command(TrayCommand::History, &services, now);
        assert!(model.history_focus.poll(false, now));
        assert!(!model.history_focus.poll(true, now));

        model.handle_command(TrayCommand::History, &services, now);

        assert_eq!(probe.times_brought_to_front(), 2);
        assert!(model.history_focus.poll(false, now));
        assert!(!model.settings_focus.poll(false, now));
    }

    #[test]
    fn closing_a_window_stops_asking_for_focus() {
        let (services, _probe) = test_services();
        let now = Instant::now();
        let mut model = AppModel::new(now);
        model.handle_command(TrayCommand::Settings, &services, now);
        model.handle_command(TrayCommand::History, &services, now);
        model.close_settings(&services);
        model.close_history(&services);
        assert!(!model.settings_focus.poll(false, now));
        assert!(!model.history_focus.poll(false, now));
    }

    #[test]
    fn quitting_does_not_bring_the_app_to_the_front() {
        let (services, probe) = test_services();
        let mut model = AppModel::new(Instant::now());
        model.handle_command(TrayCommand::Quit, &services, Instant::now());
        assert_eq!(probe.times_brought_to_front(), 0);
    }

    #[test]
    fn closing_settings_while_history_is_open_keeps_focus() {
        let (services, probe) = test_services();
        let now = Instant::now();
        let mut model = AppModel::new(now);
        model.handle_command(TrayCommand::Settings, &services, now);
        model.handle_command(TrayCommand::History, &services, now);

        model.close_settings(&services);

        assert!(!probe.focus_moves().contains(&FocusMove::HandBack));
    }

    #[test]
    fn closing_the_last_window_hands_focus_back() {
        let (services, probe) = test_services();
        let now = Instant::now();
        let mut model = AppModel::new(now);
        model.handle_command(TrayCommand::Settings, &services, now);
        model.handle_command(TrayCommand::History, &services, now);
        model.close_settings(&services);

        model.close_history(&services);

        assert_eq!(
            probe.focus_moves(),
            [
                FocusMove::BringToFront,
                FocusMove::BringToFront,
                FocusMove::HandBack
            ]
        );
    }

    #[test]
    fn closing_history_alone_hands_focus_back() {
        let (services, probe) = test_services();
        let now = Instant::now();
        let mut model = AppModel::new(now);
        model.handle_command(TrayCommand::History, &services, now);

        model.close_history(&services);

        assert_eq!(probe.focus_moves().last(), Some(&FocusMove::HandBack));
    }

    #[test]
    fn statuses_never_move_focus() {
        let (services, probe) = test_services();
        let now = Instant::now();
        let mut model = AppModel::new(now);
        model.handle_command(TrayCommand::Settings, &services, now);
        model.close_settings(&services);

        publish(
            &probe,
            &[Status::Working(Action::Dictate), Status::Cancelled],
        );
        assert!(model.drain_statuses(&services, now));

        assert_eq!(
            probe.focus_moves(),
            [FocusMove::BringToFront, FocusMove::HandBack],
            "dictating after a window closed leaves focus with the app dictated into"
        );
    }

    fn task_result(instruction: &str, selection: Option<&str>, result: &str) -> TaskResult {
        TaskResult {
            action: Action::AskAi,
            instruction: instruction.into(),
            selection: selection.map(str::to_string),
            result: result.into(),
        }
    }

    #[test]
    fn task_completed_opens_result_popup_reloads_history_and_hides_indicator() {
        let (services, probe) = test_services();
        let now = Instant::now();
        let mut model = AppModel::new(now);
        store_history(&services, &["We have a meeting tomorrow."]);
        publish(
            &probe,
            &[
                Status::Working(Action::AskAi),
                Status::TaskCompleted(task_result(
                    "翻成英文",
                    Some("我們明天開會"),
                    "We have a meeting tomorrow.",
                )),
            ],
        );

        model.drain_statuses(&services, now);

        assert!(model.result_popup.is_open());
        let view = model.result_popup.view(now).unwrap();
        assert_eq!(view.instruction, "翻成英文");
        assert_eq!(view.result, "We have a meeting tomorrow.");
        assert_eq!(model.indicator.view(now), None);
        assert_eq!(model.history.entries().len(), 1);
        assert!(probe.focus_moves().is_empty());
    }

    #[test]
    fn listening_working_done_cancelled_and_problem_keep_result_popup_closed() {
        let (services, probe) = test_services();
        let now = Instant::now();
        let mut model = AppModel::new(now);
        publish(
            &probe,
            &[
                Status::Listening {
                    action: Action::AskAi,
                    level: 0.3,
                },
                Status::Working(Action::AskAi),
                Status::Done,
                Status::Cancelled,
                Status::Problem(Problem::NoSpeech),
            ],
        );

        model.drain_statuses(&services, now);

        assert!(!model.result_popup.is_open());
    }

    #[test]
    fn problem_statuses_show_indicator_duration_without_opening_popup() {
        let cases = [
            (
                Status::Problem(Problem::SelectionTooLong),
                "Selection too long — select at most 10,000 characters",
                Duration::from_secs(5),
            ),
            (
                Status::Problem(Problem::MicrophonePermission),
                "Microphone access needed – System Settings › Privacy & Security › Microphone",
                Duration::from_secs(5),
            ),
        ];

        for (status, expected_text, duration) in cases {
            let (services, probe) = test_services();
            let now = Instant::now();
            let mut model = AppModel::new(now);
            publish(&probe, &[status]);
            model.drain_statuses(&services, now);

            assert!(!model.result_popup.is_open());
            assert_eq!(model.indicator.view(now).unwrap().text, expected_text);
            assert!(model
                .indicator
                .view(now + duration - Duration::from_millis(1))
                .is_some());
            assert_eq!(model.indicator.view(now + duration), None);
        }
    }

    #[test]
    fn cancelled_hides_indicator_immediately_without_opening_popup_or_recording_history() {
        let (services, probe) = test_services();
        let now = Instant::now();
        let mut model = AppModel::new(now);
        store_history(&services, &["Earlier."]);
        publish(
            &probe,
            &[Status::Listening {
                action: Action::AskAi,
                level: 0.4,
            }],
        );
        model.drain_statuses(&services, now);
        assert!(model.indicator.view(now).is_some());

        let cancelled_at = now + Duration::from_secs(1);
        publish(&probe, &[Status::Cancelled]);
        model.drain_statuses(&services, cancelled_at);

        assert_eq!(model.indicator.view(cancelled_at), None);
        assert_eq!(model.indicator.time_to_expiry(cancelled_at), None);
        assert!(!model.result_popup.is_open());
        assert!(model.history.entries().is_empty());
        assert!(probe.focus_moves().is_empty());
    }

    #[test]
    fn problem_before_listening_closes_open_result_popup_so_indicator_is_visible() {
        let (services, probe) = test_services();
        let now = Instant::now();
        let mut model = AppModel::new(now);
        publish(
            &probe,
            &[Status::TaskCompleted(task_result(
                "ask",
                None,
                "Old answer",
            ))],
        );
        model.drain_statuses(&services, now);
        assert!(model.result_popup.is_open());

        // Selection too long arrives directly without Status::Listening.
        publish(&probe, &[Status::Problem(Problem::SelectionTooLong)]);
        model.drain_statuses(&services, now + Duration::from_secs(1));

        assert!(!model.result_popup.is_open());
        assert_eq!(
            model
                .indicator
                .view(now + Duration::from_secs(1))
                .unwrap()
                .text,
            "Selection too long — select at most 10,000 characters"
        );
    }

    #[test]
    fn closing_result_popup_hands_focus_back_only_when_no_other_window_is_open() {
        let (services, probe) = test_services();
        let now = Instant::now();
        let mut model = AppModel::new(now);
        publish(
            &probe,
            &[Status::TaskCompleted(task_result("hi", None, "Hello."))],
        );
        model.drain_statuses(&services, now);

        // Open Settings while result pop-up is open; closing Settings keeps focus.
        model.handle_command(TrayCommand::Settings, &services, now);
        model.close_settings(&services);
        assert!(!probe.focus_moves().contains(&FocusMove::HandBack));

        // Closing the result pop-up last hands focus back.
        model.close_result_popup(&services);
        assert!(!model.result_popup.is_open());
        assert_eq!(probe.focus_moves().last(), Some(&FocusMove::HandBack));
    }

    #[test]
    fn starting_a_new_ask_ai_closes_old_popup_and_shows_latest_result() {
        let (services, probe) = test_services();
        let now = Instant::now();
        let mut model = AppModel::new(now);
        publish(
            &probe,
            &[Status::TaskCompleted(task_result(
                "first", None, "Result 1",
            ))],
        );
        model.drain_statuses(&services, now);
        assert!(model.result_popup.is_open());

        publish(
            &probe,
            &[Status::Listening {
                action: Action::AskAi,
                level: 0.1,
            }],
        );
        model.drain_statuses(&services, now + Duration::from_secs(1));
        assert!(!model.result_popup.is_open());

        publish(
            &probe,
            &[Status::TaskCompleted(task_result(
                "second", None, "Result 2",
            ))],
        );
        model.drain_statuses(&services, now + Duration::from_secs(2));
        assert_eq!(
            model
                .result_popup
                .view(now + Duration::from_secs(2))
                .unwrap()
                .result,
            "Result 2"
        );
    }

    #[test]
    fn starting_dictate_or_english_closes_popup_and_does_not_reopen_on_done() {
        for action in [Action::Dictate, Action::DictateInEnglish] {
            let (services, probe) = test_services();
            let now = Instant::now();
            let mut model = AppModel::new(now);
            publish(
                &probe,
                &[Status::TaskCompleted(task_result("ask", None, "Answer"))],
            );
            model.drain_statuses(&services, now);
            assert!(model.result_popup.is_open());

            publish(
                &probe,
                &[
                    Status::Listening { action, level: 0.2 },
                    Status::Working(action),
                    Status::Done,
                ],
            );
            model.drain_statuses(&services, now + Duration::from_secs(1));
            assert!(!model.result_popup.is_open(), "{action:?}");
        }
    }

    #[test]
    fn tick_plans_hidden_paints_timers_and_tray_updates() {
        let (services, probe) = test_services();
        let now = Instant::now();
        let mut model = AppModel::new(now);
        let (_tx, commands) = unbounded();

        let idle = model.tick(&services, &commands, now);
        assert!(!idle.quit);
        assert!(!idle.paint_while_hidden);
        assert_eq!(idle.next_repaint, None);
        assert_eq!(idle.tray, tray_appearance(&Status::Idle));

        publish(
            &probe,
            &[Status::TaskCompleted(task_result("ask", None, "Answer"))],
        );
        let opened = model.tick(&services, &commands, now);
        assert!(opened.paint_while_hidden);
        assert!(opened.next_repaint.is_some());

        let settled = now + crate::result_popup::SLIDE_DURATION;
        let final_frame = model.tick(&services, &commands, settled);
        assert!(final_frame.paint_while_hidden);
        assert_eq!(final_frame.next_repaint, None);
        assert!(!model.tick(&services, &commands, settled).paint_while_hidden);
    }

    #[test]
    fn handle_popup_action_returns_copy_close_and_repaint_outcomes() {
        let (services, probe) = test_services();
        let now = Instant::now();
        let mut model = AppModel::new(now);
        let (_tx, commands) = unbounded();
        publish(
            &probe,
            &[Status::TaskCompleted(task_result(
                "ask",
                Some("ref"),
                "Answer",
            ))],
        );
        let settled = now + crate::result_popup::SLIDE_DURATION;
        model.tick(&services, &commands, settled);

        let toggle = model.handle_popup_action(&services, PopupAction::ToggleSelection, settled);
        assert_eq!(toggle, PopupOutcome::default());
        assert!(model.tick(&services, &commands, settled).paint_while_hidden);

        let copy = model.handle_popup_action(&services, PopupAction::Copy, settled);
        assert_eq!(copy.copy_text.as_deref(), Some("Answer"));
        assert!(!copy.close_viewport);
        assert!(copy.repaint_after.is_some());

        let close = model.handle_popup_action(&services, PopupAction::Close, settled);
        assert!(close.close_viewport);
        assert!(!model.result_popup.is_open());
        assert_eq!(probe.focus_moves(), [FocusMove::HandBack]);
    }

    #[test]
    fn draining_reports_whether_any_status_arrived() {
        let (services, probe) = test_services();
        let now = Instant::now();
        let mut model = AppModel::new(now);
        assert!(!model.drain_statuses(&services, now));
        publish(&probe, &[Status::Working(Action::Dictate)]);
        assert!(model.drain_statuses(&services, now));
        assert!(!model.drain_statuses(&services, now));
    }

    #[test]
    fn opening_and_closing_windows_again_and_again_moves_focus_every_time() {
        let (services, probe) = test_services();
        let now = Instant::now();
        let mut model = AppModel::new(now);
        for _ in 0..3 {
            model.handle_command(TrayCommand::Settings, &services, now);
            model.close_settings(&services);
            model.handle_command(TrayCommand::History, &services, now);
            model.close_history(&services);
        }

        let round = [FocusMove::BringToFront, FocusMove::HandBack];
        assert_eq!(probe.focus_moves(), round.repeat(6));
    }

    #[test]
    fn reopening_after_handing_back_shows_the_window_again() {
        let (services, probe) = test_services();
        let now = Instant::now();
        let mut model = AppModel::new(now);
        model.handle_command(TrayCommand::History, &services, now);
        model.close_history(&services);

        model.handle_command(TrayCommand::History, &services, now);

        assert!(model.history_open);
        assert!(model.history_focus.poll(false, now));
        assert_eq!(probe.times_brought_to_front(), 2);
    }

    #[test]
    fn a_message_expiring_is_noticed_once() {
        let (services, probe) = test_services();
        let now = Instant::now();
        let mut model = AppModel::new(now);
        let (_tx, commands) = unbounded();
        publish(&probe, &[Status::Done]);
        let initial = model.tick(&services, &commands, now);
        assert!(initial.paint_while_hidden);
        assert!(!model.tick(&services, &commands, now).paint_while_hidden);

        let later = now + model.indicator.time_to_expiry(now).unwrap();
        assert!(model.tick(&services, &commands, later).paint_while_hidden);
        assert!(
            !model.tick(&services, &commands, later).paint_while_hidden,
            "noticed only once"
        );
    }

    #[test]
    fn a_status_that_does_not_expire_is_never_reported_as_expired() {
        let (services, probe) = test_services();
        let now = Instant::now();
        let mut model = AppModel::new(now);
        let (_tx, commands) = unbounded();
        assert!(!model.tick(&services, &commands, now).paint_while_hidden);
        publish(&probe, &[Status::Working(Action::Dictate)]);
        assert!(model.tick(&services, &commands, now).paint_while_hidden);
        assert!(
            !model
                .tick(&services, &commands, now + Duration::from_secs(600))
                .paint_while_hidden
        );
    }

    #[test]
    fn quit_command_requests_quit() {
        let (services, _probe) = test_services();
        let mut model = AppModel::new(Instant::now());
        assert!(!model.quit_requested);
        model.handle_command(TrayCommand::Quit, &services, Instant::now());
        assert!(model.quit_requested);
    }

    #[test]
    fn session_starts_from_stored_settings_and_devices() {
        let (services, _probe) = test_services();
        services
            .settings_store
            .save(&Settings {
                microphone: Some("USB Mic".into()),
                ..Settings::default()
            })
            .unwrap();
        let session = SettingsSession::open(&services);
        assert_eq!(session.form.microphone.as_deref(), Some("USB Mic"));
        assert_eq!(session.devices, ["Mic A"]);
        assert!(!session.is_dirty());
        assert_eq!(session.notice, None);
    }

    #[test]
    fn unplugged_microphone_stays_selectable() {
        let (services, _probe) = test_services();
        let mut session = SettingsSession::open(&services);
        assert_eq!(session.microphone_options(), ["Mic A"]);
        session.form.microphone = Some("Mic A".into());
        assert_eq!(session.microphone_options(), ["Mic A"]);
        session.form.microphone = Some("Old Mic".into());
        assert_eq!(session.microphone_options(), ["Mic A", "Old Mic"]);
    }

    #[test]
    fn save_persists_applies_and_resets_dirtiness() {
        let (services, probe) = test_services();
        let mut session = SettingsSession::open(&services);
        session.form.cleanup_enabled = false;
        assert!(session.is_dirty());
        session.save(&services);
        assert_eq!(session.notice, Some(Notice::Saved));
        assert!(!session.is_dirty());
        assert!(!services.settings_store.load().cleanup_enabled);
        assert_eq!(probe.engine_settings().len(), 1);
        assert_eq!(probe.applied_settings().len(), 1);
    }

    #[test]
    fn invalid_form_is_not_saved() {
        let (services, probe) = test_services();
        let mut session = SettingsSession::open(&services);
        session.form.assistant_url = " ".into();
        assert!(!session.can_save());
        session.save(&services);
        assert!(matches!(&session.notice, Some(Notice::Problem(m)) if m.contains("address")));
        assert!(probe.engine_settings().is_empty());
        assert_eq!(services.settings_store.load(), Settings::default());
    }

    #[test]
    fn storage_failure_is_shown_and_keeps_the_form_dirty() {
        let (services, probe) = test_services();
        probe.fail_saving("disk full");
        let mut session = SettingsSession::open(&services);
        session.form.cleanup_enabled = false;
        session.save(&services);
        assert_eq!(
            session.notice,
            Some(Notice::Problem("Could not save: disk full".into()))
        );
        assert!(session.is_dirty());
    }

    #[test]
    fn opening_settings_lists_the_models_the_local_ai_app_reports() {
        let (mut services, _probe) = test_services();
        services.list_models =
            std::sync::Arc::new(|_| Ok(vec!["breeze-asr-25".into(), "twil-8b".into()]));
        let mut session = SettingsSession::open(&services);
        assert!(session.models.is_loading());
        wait_for_models(&mut session);
        assert_eq!(
            session.models.state(),
            &ModelsState::Loaded(vec!["breeze-asr-25".into(), "twil-8b".into()])
        );
    }

    #[test]
    fn checking_the_connection_asks_the_typed_address() {
        let (mut services, _probe) = test_services();
        let asked = std::sync::Arc::new(Mutex::new(Vec::new()));
        let seen = asked.clone();
        services.list_models = std::sync::Arc::new(move |url| {
            seen.lock().unwrap().push(url.to_string());
            Err("refused".into())
        });
        let mut session = SettingsSession::open(&services);
        wait_for_models(&mut session);
        session.form.assistant_url = " http://my-mac:9999/v1 ".into();
        session.refresh_models(&services);
        wait_for_models(&mut session);
        assert_eq!(
            asked.lock().unwrap().last().map(String::as_str),
            Some("http://my-mac:9999/v1")
        );
        assert_eq!(
            session.models.connection_line().as_deref(),
            Some("Local AI app not reachable at http://my-mac:9999/v1")
        );
    }

    #[test]
    fn refreshing_lists_the_models_again() {
        let (services, _probe) = test_services();
        let mut session = SettingsSession::open(&services);
        wait_for_models(&mut session);
        session.refresh_models(&services);
        assert!(session.models.is_loading());
        wait_for_models(&mut session);
        assert_eq!(
            session.models.state(),
            &ModelsState::Loaded(vec!["model-a".into()])
        );
    }

    #[test]
    fn footer_state_and_key_removal_follow_session_rules() {
        let (services, _probe) = test_services();
        let mut session = SettingsSession::open(&services);
        assert_eq!(session.footer_state(), FooterState::Idle);
        assert!(!session.save_enabled());
        assert!(!session.can_remove_key());

        session.form.assistant_url = "  ".into();
        assert_eq!(
            session.footer_state(),
            FooterState::Problem("Enter the local AI app address.".into())
        );
        assert!(!session.save_enabled());

        session.form.assistant_url = "http://localhost:1234/v1".into();
        session.form.cleanup_enabled = false;
        assert!(session.save_enabled());
        session.save(&services);
        assert_eq!(session.footer_state(), FooterState::Saved);
        assert!(!session.save_enabled());

        session.form.new_key = "sk-test".into();
        session.save(&services);
        assert!(session.can_remove_key());
    }

    #[test]
    fn saving_a_chosen_speech_model_reaches_the_adapters() {
        let (services, probe) = test_services();
        let mut session = SettingsSession::open(&services);
        session.form.speech.model = "gpt-4o-mini-transcribe".into();

        session.save(&services);

        let applied = probe.applied_settings();
        assert_eq!(applied[0].speech.model, "gpt-4o-mini-transcribe");
    }

    #[test]
    fn saving_a_typed_key_keeps_it_out_of_the_settings_and_clears_the_field() {
        let (services, probe) = test_services();
        let mut session = SettingsSession::open(&services);
        session.form.new_key = "sk-test".into();

        session.save(&services);

        assert_eq!(probe.saved_key().as_deref(), Some("sk-test"));
        assert_eq!(session.key_status, KeyStatus::Saved);
        assert_eq!(session.notice, Some(Notice::Saved));
        assert_eq!(session.form.new_key, "");
        assert!(!session.is_dirty());
        let stored = serde_json::to_string(&services.settings_store.load()).unwrap();
        assert!(!stored.contains("sk-test"), "{stored}");
    }

    #[test]
    fn reopening_settings_never_shows_the_saved_key() {
        let (services, _probe) = test_services();
        services.speech_key.save("sk-test").unwrap();

        let session = SettingsSession::open(&services);

        assert_eq!(session.form.new_key, "");
        assert_eq!(session.key_status, KeyStatus::Saved);
    }

    #[test]
    fn saving_with_the_key_field_empty_keeps_the_saved_key() {
        let (services, probe) = test_services();
        services.speech_key.save("sk-saved").unwrap();
        let mut session = SettingsSession::open(&services);
        session.form.cleanup_enabled = false;

        session.save(&services);

        assert_eq!(probe.saved_key().as_deref(), Some("sk-saved"));
        assert!(!services.settings_store.load().cleanup_enabled);
    }

    #[test]
    fn a_key_that_cannot_be_kept_saves_nothing_else() {
        let (services, probe) = test_services();
        probe.fail_key_storage("keychain locked");
        let mut session = SettingsSession::open(&services);
        session.form.new_key = "sk-test".into();
        session.form.cleanup_enabled = false;

        session.save(&services);

        assert_eq!(
            session.notice,
            Some(Notice::Problem(
                "Could not save the OpenAI key: keychain locked".into()
            ))
        );
        assert!(services.settings_store.load().cleanup_enabled);
        assert!(probe.applied_settings().is_empty());
        assert_eq!(session.form.new_key, "sk-test", "typed key kept for retry");
    }

    #[test]
    fn settings_that_cannot_be_kept_leave_the_saved_key_as_it_was() {
        let (services, probe) = test_services();
        services.speech_key.save("sk-old").unwrap();
        probe.fail_saving("disk full");
        let mut session = SettingsSession::open(&services);
        session.form.new_key = "sk-new".into();

        session.save(&services);

        assert_eq!(
            session.notice,
            Some(Notice::Problem("Could not save: disk full".into()))
        );
        assert_eq!(probe.saved_key().as_deref(), Some("sk-old"));
        assert_eq!(session.form.new_key, "sk-new", "typed key kept for retry");
    }

    #[test]
    fn a_saved_key_that_cannot_be_read_can_still_be_replaced() {
        let (services, probe) = test_services();
        services.speech_key.save("sk-old").unwrap();
        probe.fail_key_reading("the Keychain item is not text");
        let mut session = SettingsSession::open(&services);
        assert_eq!(session.key_status, KeyStatus::Unreadable);
        session.form.new_key = "sk-new".into();

        session.save(&services);

        assert_eq!(session.notice, Some(Notice::Saved));
        assert_eq!(probe.saved_key().as_deref(), Some("sk-new"));
    }

    #[test]
    fn removing_the_key_forgets_it() {
        let (services, probe) = test_services();
        services.speech_key.save("sk-saved").unwrap();
        let mut session = SettingsSession::open(&services);

        session.remove_key(&services);

        assert_eq!(probe.saved_key(), None);
        assert_eq!(session.key_status, KeyStatus::Missing);
        assert_eq!(session.notice, None);
    }

    #[test]
    fn a_key_that_cannot_be_removed_is_reported() {
        let (services, probe) = test_services();
        services.speech_key.save("sk-saved").unwrap();
        probe.fail_key_storage("keychain locked");
        let mut session = SettingsSession::open(&services);

        session.remove_key(&services);

        assert_eq!(
            session.notice,
            Some(Notice::Problem(
                "Could not remove the OpenAI key: keychain locked".into()
            ))
        );
        assert_eq!(probe.saved_key().as_deref(), Some("sk-saved"));
    }

    #[test]
    fn refreshing_twice_while_loading_starts_one_request() {
        let (mut services, _probe) = test_services();
        let calls = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let counted = calls.clone();
        services.list_models = std::sync::Arc::new(move |_| {
            counted.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            std::thread::sleep(Duration::from_millis(40));
            Ok(vec!["model-a".into()])
        });
        let mut session = SettingsSession::open(&services);
        session.refresh_models(&services);
        wait_for_models(&mut session);
        assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 1);
    }
}
