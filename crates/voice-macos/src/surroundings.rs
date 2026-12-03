//! The system facts the shortcut interpreter checks before it accepts a tap.
use crate::keys::Surroundings;
use objc2::rc::autoreleasepool;
use objc2_app_kit::NSWorkspace;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

#[link(name = "Carbon", kind = "framework")]
extern "C" {
    fn IsSecureEventInputEnabled() -> u8;
}

/// Asks macOS directly and reads the engine's listening flag. Every answer is
/// cheap and safe from any thread.
#[derive(Debug, Clone)]
pub(crate) struct SystemSurroundings {
    listening: Arc<AtomicBool>,
}

impl SystemSurroundings {
    pub(crate) fn new(listening: Arc<AtomicBool>) -> Self {
        Self { listening }
    }
}

impl Surroundings for SystemSurroundings {
    fn secure_input(&self) -> bool {
        // SAFETY: plain query without arguments.
        unsafe { IsSecureEventInputEnabled() != 0 }
    }

    fn frontmost_app(&self) -> Option<i32> {
        autoreleasepool(|_| {
            NSWorkspace::sharedWorkspace()
                .frontmostApplication()
                .map(|app| app.processIdentifier())
        })
    }

    fn is_listening(&self) -> bool {
        self.listening.load(Ordering::Acquire)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Talks to the real system; the answers depend on the machine, so only
    /// their shape is checked.
    #[test]
    fn system_surroundings_can_be_asked() {
        let around = SystemSurroundings::new(Arc::new(AtomicBool::new(false)));

        let _ = around.secure_input();
        let app = around.frontmost_app();

        assert!(app.is_none_or(|pid| pid > 0), "{app:?}");
    }

    #[test]
    fn system_surroundings_reflects_shared_listening_flag() {
        let listening = Arc::new(AtomicBool::new(false));
        let around = SystemSurroundings::new(Arc::clone(&listening));

        assert!(!around.is_listening());
        listening.store(true, Ordering::Release);
        assert!(around.is_listening());
        listening.store(false, Ordering::Release);
        assert!(!around.is_listening());
    }
}
