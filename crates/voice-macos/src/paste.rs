//! Text insertion by clipboard + ⌘V, putting the earlier clipboard content back.
//!
//! The order of operations lives in [`ClipboardPaste`], which talks to the
//! clipboard, the keyboard and the permission check through small traits so it
//! can be tested with fakes. The system implementations live in [`crate::clipboard`].
use crate::clipboard::{AccessCheck, Clipboard, Keyboard, SystemClipboard, SystemKeyboard};
use crate::permissions::MacPermissions;
use std::time::Duration;
use voice_core::{Problem, TextInserter};

/// How long the front app gets to read the clipboard before it is restored. Apps that
/// handle ⌘V asynchronously (Electron apps, busy browsers) read it noticeably late.
const PASTE_SETTLE: Duration = Duration::from_millis(500);

struct ClipboardPaste<C, K, A> {
    clipboard: C,
    keyboard: K,
    access: A,
    settle: Duration,
}

impl<C: Clipboard, K: Keyboard, A: AccessCheck> ClipboardPaste<C, K, A> {
    fn insert(&self, text: &str) -> Result<(), Problem> {
        if !self.access.accessibility_granted() {
            self.clipboard.set_text(text).map_err(clipboard_problem)?;
            return Err(Problem::AccessibilityPermission);
        }
        let previous = self.clipboard.snapshot();
        let ours = self.clipboard.set_text(text).map_err(clipboard_problem)?;
        // On failure the text stays on the clipboard so the user can still paste it.
        self.keyboard.paste().map_err(|e| {
            Problem::Other(format!("Could not paste – text left on clipboard ({e})"))
        })?;
        std::thread::sleep(self.settle);
        previous.restore_if_unchanged(&self.clipboard, ours, "the paste");
        Ok(())
    }
}

fn clipboard_problem(e: String) -> Problem {
    Problem::Other(format!("Clipboard unavailable ({e})"))
}

/// Inserts text at the cursor of the front app by pasting it, then puts back
/// whatever the clipboard held before (text, images, files, rich text – or nothing).
pub struct PasteInserter {
    inner: ClipboardPaste<SystemClipboard, SystemKeyboard, MacPermissions>,
}

impl PasteInserter {
    pub fn new() -> Self {
        Self {
            inner: ClipboardPaste {
                clipboard: SystemClipboard,
                keyboard: SystemKeyboard,
                access: MacPermissions,
                settle: PASTE_SETTLE,
            },
        }
    }
}

impl Default for PasteInserter {
    fn default() -> Self {
        Self::new()
    }
}

impl TextInserter for PasteInserter {
    fn insert(&self, text: &str) -> Result<(), Problem> {
        self.inner.insert(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clipboard::testing::{item, snapshot, text, Access, FakeClipboard, PNG, RTF, TEXT};
    use crate::clipboard::ClipboardSnapshot;
    use std::cell::RefCell;

    /// Records what was on the clipboard at each ⌘V.
    struct FakeKeyboard<'a> {
        clipboard: &'a FakeClipboard,
        pasted: RefCell<Vec<ClipboardSnapshot>>,
        broken: bool,
        /// Copied by another app right after the paste.
        copied_meanwhile: Option<ClipboardSnapshot>,
    }

    impl<'a> FakeKeyboard<'a> {
        fn on(clipboard: &'a FakeClipboard) -> Self {
            Self {
                clipboard,
                pasted: RefCell::new(Vec::new()),
                broken: false,
                copied_meanwhile: None,
            }
        }
    }

    impl Keyboard for &FakeKeyboard<'_> {
        fn paste(&self) -> Result<(), String> {
            if self.broken {
                return Err("no event source".into());
            }
            self.pasted.borrow_mut().push(self.clipboard.current());
            if let Some(other) = &self.copied_meanwhile {
                self.clipboard.write(other.clone());
            }
            Ok(())
        }

        fn copy(&self) -> Result<(), String> {
            Err("not used when pasting".into())
        }
    }

    fn inserter<'a>(
        clipboard: &'a FakeClipboard,
        keyboard: &'a FakeKeyboard<'a>,
        granted: bool,
    ) -> ClipboardPaste<&'a FakeClipboard, &'a FakeKeyboard<'a>, Access> {
        ClipboardPaste {
            clipboard,
            keyboard,
            access: Access(granted),
            settle: Duration::ZERO,
        }
    }

    fn hello() -> ClipboardSnapshot {
        text("Hello.")
    }

    #[test]
    fn text_is_pasted_from_the_clipboard() {
        let clipboard = FakeClipboard::holding(text("invoice-42"));
        let keyboard = FakeKeyboard::on(&clipboard);

        let result = inserter(&clipboard, &keyboard, true).insert("Hello.");

        assert_eq!((result, keyboard.pasted.take()), (Ok(()), vec![hello()]));
    }

    #[test]
    fn earlier_clipboard_text_is_restored() {
        let clipboard = FakeClipboard::holding(text("invoice-42"));
        let keyboard = FakeKeyboard::on(&clipboard);

        inserter(&clipboard, &keyboard, true)
            .insert("Hello.")
            .unwrap();

        assert_eq!(clipboard.current(), text("invoice-42"));
    }

    #[test]
    fn earlier_image_is_restored_byte_for_byte() {
        let image: &[u8] = &[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0xff];
        let before = snapshot(vec![item(&[(PNG, image)])]);
        let clipboard = FakeClipboard::holding(before.clone());
        let keyboard = FakeKeyboard::on(&clipboard);

        let result = inserter(&clipboard, &keyboard, true).insert("Hello.");

        assert_eq!(
            (result, keyboard.pasted.take(), clipboard.current()),
            (Ok(()), vec![hello()], before)
        );
    }

    #[test]
    fn every_item_and_representation_is_restored() {
        let before = snapshot(vec![
            item(&[(RTF, b"{\\rtf1 \\b bold}"), (TEXT, b"bold")]),
            item(&[("public.file-url", b"file:///Users/me/a.pdf")]),
            item(&[("public.file-url", b"file:///Users/me/b.pdf")]),
        ]);
        let clipboard = FakeClipboard::holding(before.clone());
        let keyboard = FakeKeyboard::on(&clipboard);

        inserter(&clipboard, &keyboard, true)
            .insert("Hello.")
            .unwrap();

        assert_eq!(clipboard.current(), before);
    }

    #[test]
    fn empty_clipboard_stays_empty() {
        let clipboard = FakeClipboard::default();
        let keyboard = FakeKeyboard::on(&clipboard);

        let result = inserter(&clipboard, &keyboard, true).insert("Hello.");

        assert_eq!(
            (result, keyboard.pasted.take(), clipboard.current()),
            (Ok(()), vec![hello()], ClipboardSnapshot::default())
        );
    }

    #[test]
    fn content_copied_during_the_paste_is_kept() {
        let clipboard = FakeClipboard::holding(text("invoice-42"));
        let keyboard = FakeKeyboard {
            copied_meanwhile: Some(text("copied meanwhile")),
            ..FakeKeyboard::on(&clipboard)
        };

        let result = inserter(&clipboard, &keyboard, true).insert("Hello.");

        assert_eq!(
            (result, keyboard.pasted.take(), clipboard.current()),
            (Ok(()), vec![hello()], text("copied meanwhile"))
        );
    }

    #[test]
    fn missing_accessibility_leaves_text_on_clipboard() {
        let clipboard = FakeClipboard::holding(snapshot(vec![item(&[(PNG, &[1, 2, 3])])]));
        let keyboard = FakeKeyboard::on(&clipboard);

        let result = inserter(&clipboard, &keyboard, false).insert("Hello.");

        assert_eq!(
            (result, keyboard.pasted.take(), clipboard.current()),
            (Err(Problem::AccessibilityPermission), vec![], hello())
        );
    }

    #[test]
    fn clipboard_failure_is_reported_without_pasting() {
        for granted in [true, false] {
            let clipboard = FakeClipboard::default().with_broken();
            let keyboard = FakeKeyboard::on(&clipboard);

            let result = inserter(&clipboard, &keyboard, granted).insert("Hello.");

            assert!(
                matches!(result, Err(Problem::Other(_))) && keyboard.pasted.take().is_empty(),
                "granted={granted}: {result:?}"
            );
        }
    }

    #[test]
    fn paste_failure_leaves_text_on_clipboard() {
        let clipboard = FakeClipboard::holding(text("invoice-42"));
        let keyboard = FakeKeyboard {
            broken: true,
            ..FakeKeyboard::on(&clipboard)
        };

        let result = inserter(&clipboard, &keyboard, true).insert("Hello.");

        assert!(
            matches!(result, Err(Problem::Other(_))) && clipboard.current() == hello(),
            "{result:?}"
        );
    }

    #[test]
    fn failing_to_restore_the_clipboard_still_counts_as_inserted() {
        let clipboard = FakeClipboard::holding(text("invoice-42")).with_restore_broken();
        let keyboard = FakeKeyboard::on(&clipboard);

        let result = inserter(&clipboard, &keyboard, true).insert("Hello.");

        assert_eq!(result, Ok(()));
    }
}
