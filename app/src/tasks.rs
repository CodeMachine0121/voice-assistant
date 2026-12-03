//! Background loader for the local AI app's model list: owns its channel, deduplicates
//! in-flight refreshes, and remembers which address was queried.
use crate::wiring::{ModelListFn, RepaintHandle};
use crossbeam_channel::{unbounded, Receiver, Sender};

/// Shown in a model list while the local AI app is being asked.
pub const CHECKING: &str = "Checking…";
/// Shown in a model list when the local AI app reports nothing to pick.
pub const NO_MODELS: &str = "No models — open your local AI app and load one";

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum ModelsState {
    #[default]
    NotLoaded,
    Loading,
    Loaded(Vec<String>),
    Failed {
        address: String,
        error: String,
    },
}

impl ModelsState {
    /// Result of "Check connection": what the local AI app answered.
    pub fn connection_line(&self) -> Option<String> {
        match self {
            ModelsState::NotLoaded => None,
            ModelsState::Loading => Some(CHECKING.to_string()),
            ModelsState::Loaded(models) => Some(match models.len() {
                0 => "Connected — no models available".to_string(),
                1 => "Connected — 1 model available".to_string(),
                n => format!("Connected — {n} models available"),
            }),
            ModelsState::Failed { address, .. } => {
                Some(format!("Local AI app not reachable at {address}"))
            }
        }
    }

    /// Note under a model list while it has nothing to pick.
    pub fn list_note(&self) -> Option<&'static str> {
        match self {
            ModelsState::Loading => Some(CHECKING),
            ModelsState::Loaded(models) if models.is_empty() => Some(NO_MODELS),
            ModelsState::Failed { .. } => Some(NO_MODELS),
            _ => None,
        }
    }

    pub fn models(&self) -> &[String] {
        match self {
            ModelsState::Loaded(models) => models,
            _ => &[],
        }
    }
}

struct LoadResult {
    address: String,
    outcome: Result<Vec<String>, String>,
}

/// Self-contained background model-list loader for the Settings window.
pub struct ModelLoader {
    state: ModelsState,
    tx: Sender<LoadResult>,
    rx: Receiver<LoadResult>,
}

impl Default for ModelLoader {
    fn default() -> Self {
        Self::new()
    }
}

impl ModelLoader {
    pub fn new() -> Self {
        let (tx, rx) = unbounded();
        Self {
            state: ModelsState::NotLoaded,
            tx,
            rx,
        }
    }

    /// Starts fetching models from `url` unless a fetch is already in flight.
    pub fn refresh(&mut self, list: ModelListFn, url: &str, repaint: RepaintHandle) {
        if self.is_loading() {
            return;
        }
        let address = url.trim().to_string();
        self.state = ModelsState::Loading;
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let outcome = list(&address);
            let _ = tx.send(LoadResult { address, outcome });
            repaint.request();
        });
    }

    /// Applies any completed background fetch to the loader state.
    pub fn poll(&mut self) {
        for LoadResult { address, outcome } in self.rx.try_iter() {
            self.state = match outcome {
                Ok(models) => ModelsState::Loaded(models),
                Err(error) => ModelsState::Failed { address, error },
            };
        }
    }

    pub fn is_loading(&self) -> bool {
        matches!(self.state, ModelsState::Loading)
    }

    pub fn state(&self) -> &ModelsState {
        &self.state
    }

    pub fn models(&self) -> &[String] {
        self.state.models()
    }

    pub fn connection_line(&self) -> Option<String> {
        self.state.connection_line()
    }

    pub fn list_note(&self) -> Option<&'static str> {
        self.state.list_note()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    fn wait_done(loader: &mut ModelLoader) {
        let deadline = Instant::now() + Duration::from_secs(2);
        while loader.is_loading() {
            assert!(Instant::now() < deadline, "loader did not finish");
            std::thread::sleep(Duration::from_millis(5));
            loader.poll();
        }
    }

    #[test]
    fn loader_fetches_models_and_reports_connected_count() {
        let mut loader = ModelLoader::new();
        assert_eq!(loader.connection_line(), None);
        assert_eq!(loader.list_note(), None);

        let list: ModelListFn = Arc::new(|url| Ok(vec![format!("m@{url}"), "second".into()]));
        loader.refresh(list, " http://x:1234/v1 ", RepaintHandle::default());
        assert!(loader.is_loading());
        assert_eq!(loader.connection_line().as_deref(), Some(CHECKING));
        assert_eq!(loader.list_note(), Some(CHECKING));

        wait_done(&mut loader);
        assert_eq!(loader.models(), ["m@http://x:1234/v1", "second"]);
        assert_eq!(
            loader.connection_line().as_deref(),
            Some("Connected — 2 models available")
        );
        assert_eq!(loader.list_note(), None);
    }

    #[test]
    fn loader_remembers_the_queried_address_on_failure() {
        let mut loader = ModelLoader::new();
        let list: ModelListFn = Arc::new(|_| Err("refused".into()));

        loader.refresh(list, " http://my-mac:9999/v1 ", RepaintHandle::default());
        wait_done(&mut loader);

        assert_eq!(
            loader.connection_line().as_deref(),
            Some("Local AI app not reachable at http://my-mac:9999/v1")
        );
        assert_eq!(loader.list_note(), Some(NO_MODELS));
        assert!(loader.models().is_empty());
    }

    #[test]
    fn loader_ignores_duplicate_refresh_while_in_flight() {
        let calls = Arc::new(AtomicUsize::new(0));
        let counted = calls.clone();
        let list: ModelListFn = Arc::new(move |_| {
            counted.fetch_add(1, Ordering::SeqCst);
            std::thread::sleep(Duration::from_millis(40));
            Ok(vec!["a".into()])
        });
        let mut loader = ModelLoader::new();

        loader.refresh(list.clone(), "http://x", RepaintHandle::default());
        loader.refresh(list, "http://y", RepaintHandle::default());
        wait_done(&mut loader);

        assert_eq!(calls.load(Ordering::SeqCst), 1);
        assert_eq!(
            loader.connection_line().as_deref(),
            Some("Connected — 1 model available")
        );
    }

    #[test]
    fn dropping_the_loader_while_in_flight_does_not_panic() {
        let list: ModelListFn = Arc::new(|_| {
            std::thread::sleep(Duration::from_millis(20));
            Ok(vec![])
        });
        let mut loader = ModelLoader::new();
        loader.refresh(list, "http://x", RepaintHandle::default());
        drop(loader);
        std::thread::sleep(Duration::from_millis(40));
    }

    #[test]
    fn empty_loaded_list_reports_no_models_available() {
        let mut loader = ModelLoader::new();
        let list: ModelListFn = Arc::new(|_| Ok(vec![]));
        loader.refresh(list, "http://x", RepaintHandle::default());
        wait_done(&mut loader);

        assert_eq!(
            loader.connection_line().as_deref(),
            Some("Connected — no models available")
        );
        assert_eq!(loader.list_note(), Some(NO_MODELS));
    }
}
