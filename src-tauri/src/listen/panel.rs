//! The small panel that floats over other apps while Pip takes dictation, so
//! an open microphone always has a clock and a way to stop on screen. It is a
//! real macOS panel and not a web page: it shows over full-screen apps, never
//! takes the keyboard away from them, and VoiceOver reads its buttons.
//!
//! Everything here runs on the main thread.

use std::cell::RefCell;

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSAccessibility, NSBackingStoreType, NSButton, NSColor, NSFont, NSPanel, NSScreen,
    NSStatusWindowLevel, NSTextField, NSWindowButton, NSWindowCollectionBehavior,
    NSWindowOcclusionState, NSWindowStyleMask, NSWindowTitleVisibility,
};
use objc2_foundation::{NSObject, NSObjectProtocol, NSPoint, NSRect, NSSize, NSString, ns_string};

const WIDTH: f64 = 348.0;
const HEIGHT: f64 = 48.0;
/// Room between the panel and the top of the screen.
const TOP: f64 = 12.0;

struct Presses {
    done: fn(),
    cancel: fn(),
}

define_class!(
    // SAFETY: NSObject has no rules for subclasses, and this has no Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "OutreinDictationPresses"]
    #[ivars = Presses]
    struct Target;

    // SAFETY: nothing to uphold.
    unsafe impl NSObjectProtocol for Target {}

    impl Target {
        #[unsafe(method(done:))]
        fn done(&self, _sender: Option<&AnyObject>) {
            (self.ivars().done)();
        }

        #[unsafe(method(cancel:))]
        fn cancel(&self, _sender: Option<&AnyObject>) {
            (self.ivars().cancel)();
        }
    }
);

impl Target {
    fn new(mtm: MainThreadMarker, presses: Presses) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(presses);
        // SAFETY: NSObject's plain init.
        unsafe { msg_send![super(this), init] }
    }
}

struct Panel {
    window: Retained<NSPanel>,
    words: Retained<NSTextField>,
    done: Retained<NSButton>,
    // A button doesn't keep what it calls alive.
    _target: Retained<Target>,
}

thread_local! {
    static PANEL: RefCell<Option<Panel>> = const { RefCell::new(None) };
}

fn rect(x: f64, y: f64, w: f64, h: f64) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(w, h))
}

impl Panel {
    fn new(mtm: MainThreadMarker, presses: Presses) -> Option<Self> {
        let style = NSWindowStyleMask::Titled
            | NSWindowStyleMask::FullSizeContentView
            | NSWindowStyleMask::NonactivatingPanel;
        let window = NSPanel::initWithContentRect_styleMask_backing_defer(
            NSPanel::alloc(mtm),
            rect(0.0, 0.0, WIDTH, HEIGHT),
            style,
            NSBackingStoreType::Buffered,
            false,
        );
        // SAFETY: the panel is kept in PANEL and never closed.
        unsafe { window.setReleasedWhenClosed(false) };
        window.setTitle(ns_string!("Pip is listening"));
        window.setTitleVisibility(NSWindowTitleVisibility::Hidden);
        window.setTitlebarAppearsTransparent(true);
        for b in [
            NSWindowButton::CloseButton,
            NSWindowButton::MiniaturizeButton,
            NSWindowButton::ZoomButton,
        ] {
            if let Some(b) = window.standardWindowButton(b) {
                b.setHidden(true);
            }
        }
        window.setFloatingPanel(true);
        window.setLevel(NSStatusWindowLevel);
        window.setHidesOnDeactivate(false);
        window.setBecomesKeyOnlyIfNeeded(true);
        window.setMovableByWindowBackground(true);
        window.setCollectionBehavior(
            NSWindowCollectionBehavior::CanJoinAllSpaces
                | NSWindowCollectionBehavior::FullScreenAuxiliary
                | NSWindowCollectionBehavior::Stationary
                | NSWindowCollectionBehavior::IgnoresCycle,
        );

        let target = Target::new(mtm, presses);
        let object: &AnyObject = &target;
        let content = window.contentView()?;

        let dot = NSTextField::labelWithString(ns_string!("●"), mtm);
        dot.setTextColor(Some(&NSColor::systemRedColor()));
        dot.setFrame(rect(16.0, 15.0, 16.0, 18.0));
        dot.setAccessibilityElement(false);
        content.addSubview(&dot);

        let words = NSTextField::labelWithString(ns_string!(""), mtm);
        // Digits of one width, so the clock doesn't make the line jump.
        words.setFont(Some(&NSFont::monospacedDigitSystemFontOfSize_weight(
            13.0, 0.23,
        )));
        words.setFrame(rect(34.0, 15.0, 160.0, 18.0));
        content.addSubview(&words);

        // SAFETY: the target has both methods, with an action's signature.
        let (cancel, done) = unsafe {
            (
                NSButton::buttonWithTitle_target_action(
                    ns_string!("Cancel"),
                    Some(object),
                    Some(sel!(cancel:)),
                    mtm,
                ),
                NSButton::buttonWithTitle_target_action(
                    ns_string!("Done"),
                    Some(object),
                    Some(sel!(done:)),
                    mtm,
                ),
            )
        };
        cancel.setFrame(rect(192.0, 8.0, 74.0, 32.0));
        done.setFrame(rect(266.0, 8.0, 70.0, 32.0));
        content.addSubview(&cancel);
        content.addSubview(&done);
        Some(Self {
            window,
            words,
            done,
            _target: target,
        })
    }

    /// Top middle of the screen the person is working on.
    fn place(&self, mtm: MainThreadMarker) {
        if let Some(screen) = NSScreen::mainScreen(mtm) {
            let f = screen.visibleFrame();
            self.window.setFrameOrigin(NSPoint::new(
                f.origin.x + (f.size.width - WIDTH) / 2.0,
                f.origin.y + f.size.height - HEIGHT - TOP,
            ));
        }
    }
}

/// Shows the panel, or changes what it says. Returns whether macOS has it on
/// screen for the person right now; just after the first call it may not yet.
pub fn show(words: &str, can_finish: bool, done: fn(), cancel: fn()) -> bool {
    let Some(mtm) = MainThreadMarker::new() else {
        return false;
    };
    PANEL.with_borrow_mut(|slot| {
        if slot.is_none() {
            *slot = Panel::new(mtm, Presses { done, cancel });
        }
        let Some(p) = slot else { return false };
        p.words.setStringValue(&NSString::from_str(words));
        p.done.setEnabled(can_finish);
        if !p.window.isVisible() {
            p.place(mtm);
            // Shows it without making Outrein the active app.
            p.window.orderFrontRegardless();
        }
        p.window
            .occlusionState()
            .contains(NSWindowOcclusionState::Visible)
    })
}

pub fn hide() {
    PANEL.with_borrow(|slot| {
        if let Some(p) = slot {
            p.window.orderOut(None);
        }
    });
}
