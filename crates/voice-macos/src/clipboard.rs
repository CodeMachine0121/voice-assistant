//! macOS clipboard, command-key synthesis, and transactional clipboard restoration
//! shared by text pasting and selection reading.
use crate::permissions::MacPermissions;
use core_graphics::event::{CGEvent, CGEventFlags, CGEventTapLocation};
use core_graphics::event_source::{CGEventSource, CGEventSourceStateID};
use objc2::rc::{autoreleasepool, Retained};
use objc2::runtime::ProtocolObject;
use objc2_app_kit::{NSPasteboard, NSPasteboardItem, NSPasteboardTypeString, NSPasteboardWriting};
use objc2_foundation::{NSArray, NSData, NSString};

/// Virtual key code of "V".
const KEY_V: u16 = 9;
/// Virtual key code of "C".
const KEY_C: u16 = 8;
/// The pasteboard type of plain UTF-8 text (`NSPasteboardTypeString`).
const PLAIN_TEXT: &str = "public.utf8-plain-text";

/// One clipboard item: every representation it offered, as (type, bytes).
pub(crate) type ClipboardItem = Vec<(String, Vec<u8>)>;

/// Everything the clipboard held at one moment. No items means an empty clipboard.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ClipboardSnapshot {
    pub(crate) items: Vec<ClipboardItem>,
}

impl ClipboardSnapshot {
    /// The plain text of the first item that offers some.
    pub(crate) fn text(&self) -> Option<String> {
        self.data(PLAIN_TEXT)
            .map(|bytes| String::from_utf8_lossy(bytes).into_owned())
    }

    /// The bytes of the first representation of type `kind`.
    pub(crate) fn data(&self, kind: &str) -> Option<&[u8]> {
        self.items.iter().find_map(|item| {
            item.iter()
                .find(|(offered, _)| offered == kind)
                .map(|(_, bytes)| bytes.as_slice())
        })
    }

    /// Restores this snapshot unless another write bumped the clipboard's change count
    /// past `expected_change_count`. Restoration errors are logged rather than surfaced
    /// because the primary clipboard operation has already completed.
    pub(crate) fn restore_if_unchanged<C: Clipboard>(
        self,
        clipboard: &C,
        expected_change_count: isize,
        operation: &str,
    ) {
        if clipboard.change_count() != expected_change_count {
            log::info!("clipboard changed during {operation}; leaving it as it is");
            return;
        }
        if let Err(e) = clipboard.restore(self) {
            log::warn!("could not restore the clipboard after {operation}: {e}");
        }
    }

    /// Drops items that offered no readable data, so they do not restore as blanks.
    fn without_empty_items(mut self) -> Self {
        self.items.retain(|item| !item.is_empty());
        self
    }
}

pub(crate) trait Clipboard {
    fn snapshot(&self) -> ClipboardSnapshot;
    /// Replaces the clipboard content with `text` and returns the change count
    /// the clipboard has right after that write.
    fn set_text(&self, text: &str) -> Result<isize, String>;
    /// A counter every write to the clipboard bumps, whichever app makes it.
    fn change_count(&self) -> isize;
    /// Replaces the clipboard content with `snapshot`.
    fn restore(&self, snapshot: ClipboardSnapshot) -> Result<(), String>;
}

pub(crate) trait Keyboard {
    /// Sends ⌘V to the front app.
    fn paste(&self) -> Result<(), String>;
    /// Sends ⌘C to the front app.
    fn copy(&self) -> Result<(), String>;
}

pub(crate) trait AccessCheck {
    fn accessibility_granted(&self) -> bool;
}

/// The general pasteboard, through AppKit.
pub(crate) struct SystemClipboard;

impl Clipboard for SystemClipboard {
    fn snapshot(&self) -> ClipboardSnapshot {
        autoreleasepool(|_| {
            let items = NSPasteboard::generalPasteboard()
                .pasteboardItems()
                .map(|items| items.iter().map(|item| item_data(&item)).collect())
                .unwrap_or_default();
            ClipboardSnapshot { items }
        })
        .without_empty_items()
    }

    fn set_text(&self, text: &str) -> Result<isize, String> {
        autoreleasepool(|_| {
            let pasteboard = NSPasteboard::generalPasteboard();
            pasteboard.clearContents();
            // SAFETY: an immutable string constant exported by AppKit.
            let string_type = unsafe { NSPasteboardTypeString };
            if !pasteboard.setString_forType(&NSString::from_str(text), string_type) {
                return Err("pasteboard refused the text".to_string());
            }
            Ok(pasteboard.changeCount())
        })
    }

    fn change_count(&self) -> isize {
        autoreleasepool(|_| NSPasteboard::generalPasteboard().changeCount())
    }

    fn restore(&self, snapshot: ClipboardSnapshot) -> Result<(), String> {
        autoreleasepool(|_| {
            let items = snapshot
                .items
                .into_iter()
                .map(pasteboard_item)
                .collect::<Result<Vec<_>, _>>()?;
            let pasteboard = NSPasteboard::generalPasteboard();
            pasteboard.clearContents();
            if items.is_empty() || pasteboard.writeObjects(&NSArray::from_retained_slice(&items)) {
                Ok(())
            } else {
                Err("pasteboard refused the earlier content".to_string())
            }
        })
    }
}

/// Every type the item offers whose data can be read right now.
fn item_data(item: &NSPasteboardItem) -> ClipboardItem {
    item.types()
        .iter()
        .filter_map(|kind| {
            let data = item.dataForType(&kind)?;
            Some((kind.to_string(), data.to_vec()))
        })
        .collect()
}

fn pasteboard_item(
    representations: ClipboardItem,
) -> Result<Retained<ProtocolObject<dyn NSPasteboardWriting>>, String> {
    let item = NSPasteboardItem::new();
    for (kind, bytes) in representations {
        if !item.setData_forType(&NSData::with_bytes(&bytes), &NSString::from_str(&kind)) {
            return Err(format!("pasteboard item refused data of type {kind}"));
        }
    }
    Ok(ProtocolObject::from_retained(item))
}

pub(crate) struct SystemKeyboard;

impl SystemKeyboard {
    /// Presses and releases `key` with Command and nothing else. The flags are set
    /// explicitly: the user may still be holding Option, and the front app must see
    /// ⌘C / ⌘V rather than ⌘⌥C.
    fn command_key(key: u16) -> Result<(), String> {
        let event = |down| {
            let source = CGEventSource::new(CGEventSourceStateID::HIDSystemState)
                .map_err(|()| "no event source".to_string())?;
            let event = CGEvent::new_keyboard_event(source, key, down)
                .map_err(|()| "no keyboard event".to_string())?;
            event.set_flags(CGEventFlags::CGEventFlagCommand);
            Ok::<_, String>(event)
        };
        let (down, up) = (event(true)?, event(false)?);
        down.post(CGEventTapLocation::HID);
        up.post(CGEventTapLocation::HID);
        Ok(())
    }
}

impl Keyboard for SystemKeyboard {
    fn paste(&self) -> Result<(), String> {
        Self::command_key(KEY_V)
    }

    fn copy(&self) -> Result<(), String> {
        Self::command_key(KEY_C)
    }
}

impl AccessCheck for MacPermissions {
    fn accessibility_granted(&self) -> bool {
        MacPermissions::accessibility_granted()
    }
}

#[cfg(test)]
pub(crate) mod testing {
    use super::*;
    use std::cell::{Cell, RefCell};

    pub(crate) const TEXT: &str = PLAIN_TEXT;
    pub(crate) const PNG: &str = "public.png";
    pub(crate) const RTF: &str = "public.rtf";

    pub(crate) fn item(representations: &[(&str, &[u8])]) -> ClipboardItem {
        representations
            .iter()
            .map(|(kind, bytes)| (kind.to_string(), bytes.to_vec()))
            .collect()
    }

    pub(crate) fn snapshot(items: Vec<ClipboardItem>) -> ClipboardSnapshot {
        ClipboardSnapshot { items }
    }

    pub(crate) fn text(value: &str) -> ClipboardSnapshot {
        snapshot(vec![item(&[(TEXT, value.as_bytes())])])
    }

    #[derive(Default)]
    pub(crate) struct FakeClipboard {
        pub(crate) content: RefCell<ClipboardSnapshot>,
        pub(crate) changes: Cell<isize>,
        pub(crate) broken: bool,
        pub(crate) restore_broken: bool,
        /// How often the change count was read; stands in for time passing.
        reads: Cell<usize>,
        /// Writes that land when the change count is read for the n-th time.
        scheduled: RefCell<Vec<(usize, ClipboardSnapshot)>>,
    }

    impl FakeClipboard {
        pub(crate) fn holding(content: ClipboardSnapshot) -> Self {
            Self {
                content: RefCell::new(content),
                ..Self::default()
            }
        }

        pub(crate) fn with_broken(mut self) -> Self {
            self.broken = true;
            self
        }

        pub(crate) fn with_restore_broken(mut self) -> Self {
            self.restore_broken = true;
            self
        }

        pub(crate) fn current(&self) -> ClipboardSnapshot {
            self.content.borrow().clone()
        }

        /// Another app copying something.
        pub(crate) fn write(&self, content: ClipboardSnapshot) {
            *self.content.borrow_mut() = content;
            self.changes.set(self.changes.get() + 1);
        }

        /// `content` is written just before the change count is read for the `read`-th time.
        pub(crate) fn schedule(&self, read: usize, content: ClipboardSnapshot) {
            self.scheduled.borrow_mut().push((read, content));
        }
    }

    impl Clipboard for &FakeClipboard {
        fn snapshot(&self) -> ClipboardSnapshot {
            self.current()
        }

        fn set_text(&self, value: &str) -> Result<isize, String> {
            if self.broken {
                return Err("pasteboard refused".into());
            }
            self.write(text(value));
            Ok(self.changes.get())
        }

        fn change_count(&self) -> isize {
            self.reads.set(self.reads.get() + 1);
            let due: Vec<_> = {
                let mut scheduled = self.scheduled.borrow_mut();
                let (due, later) = scheduled
                    .drain(..)
                    .partition(|(read, _)| *read <= self.reads.get());
                *scheduled = later;
                due
            };
            for (_, content) in due {
                self.write(content);
            }
            self.changes.get()
        }

        fn restore(&self, content: ClipboardSnapshot) -> Result<(), String> {
            if self.restore_broken {
                return Err("pasteboard refused".into());
            }
            self.write(content);
            Ok(())
        }
    }

    pub(crate) struct Access(pub(crate) bool);

    impl AccessCheck for Access {
        fn accessibility_granted(&self) -> bool {
            self.0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::testing::{item, snapshot, text, FakeClipboard, PNG, RTF, TEXT};
    use super::*;

    #[test]
    fn snapshot_text_is_the_first_plain_text_offered() {
        let content = snapshot(vec![
            item(&[(PNG, &[1])]),
            item(&[(RTF, b"{\\rtf1 x}"), (TEXT, "第一".as_bytes())]),
            item(&[(TEXT, b"second")]),
        ]);

        assert_eq!(content.text().as_deref(), Some("第一"));
    }

    #[test]
    fn snapshot_without_plain_text_has_no_text() {
        let content = snapshot(vec![item(&[(PNG, &[1])])]);

        assert_eq!(content.text(), None);
    }

    #[test]
    fn items_without_readable_data_are_left_out() {
        let read = snapshot(vec![Vec::new(), item(&[(PNG, &[7])]), Vec::new()]);

        assert_eq!(
            read.without_empty_items(),
            snapshot(vec![item(&[(PNG, &[7])])])
        );
    }

    #[test]
    fn restore_if_unchanged_puts_snapshot_back_when_count_matches() {
        let clipboard = FakeClipboard::holding(text("before"));
        let previous = (&clipboard).snapshot();
        let ours = (&clipboard).set_text("temporary").unwrap();

        previous.restore_if_unchanged(&&clipboard, ours, "test");

        assert_eq!(clipboard.current(), text("before"));
    }

    #[test]
    fn restore_if_unchanged_preserves_newer_external_write() {
        let clipboard = FakeClipboard::holding(text("before"));
        let previous = (&clipboard).snapshot();
        let ours = (&clipboard).set_text("temporary").unwrap();
        clipboard.write(text("copied externally"));

        previous.restore_if_unchanged(&&clipboard, ours, "test");

        assert_eq!(clipboard.current(), text("copied externally"));
    }

    #[test]
    fn restore_if_unchanged_swallows_restore_errors() {
        let clipboard = FakeClipboard::holding(text("before")).with_restore_broken();
        let previous = (&clipboard).snapshot();
        let ours = (&clipboard).set_text("temporary").unwrap();

        previous.restore_if_unchanged(&&clipboard, ours, "test");

        assert_eq!(clipboard.current(), text("temporary"));
    }

    /// Touches the real clipboard; run by hand with `--ignored`. The user's
    /// clipboard is put back afterwards.
    #[test]
    #[ignore = "uses the real system clipboard"]
    fn system_clipboard_round_trips_custom_types() {
        let system = SystemClipboard;
        let users = system.snapshot();
        let custom = snapshot(vec![
            item(&[
                ("com.voice-assistant.test", &[0, 1, 2, 254, 255]),
                (TEXT, b"marker"),
            ]),
            item(&[("com.voice-assistant.test", b"second item")]),
        ]);

        system.restore(custom.clone()).unwrap();
        let taken = system.snapshot();
        let ours = system.set_text("overwritten").unwrap();
        let count_matches = system.change_count() == ours;
        let overwritten = system.snapshot();
        system.restore(taken.clone()).unwrap();
        let restored = system.snapshot();
        system.restore(ClipboardSnapshot::default()).unwrap();
        let emptied = system.snapshot();
        system.restore(users).unwrap();

        assert_eq!(taken, custom);
        assert!(count_matches);
        assert_eq!(overwritten, text("overwritten"));
        assert_eq!(restored, custom);
        assert_eq!(emptied, ClipboardSnapshot::default());
    }
}
