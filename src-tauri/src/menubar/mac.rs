//! Native polish for the menu bar menu on macOS. muda builds plain NSMenu
//! rows; when the menu starts tracking, this dresses them the way Apple's
//! own menu extras look: section headers and badges (macOS 14), grey
//! subtitles (macOS 14.4), the colour Pip beside the greeting, and "Stop"
//! rows that appear while Option is held. Each step checks the macOS version
//! that has it, so macOS 13 keeps the plain rows.

use std::ptr::NonNull;

use block2::RcBlock;
use objc2::{AnyThread, MainThreadMarker};
use objc2_app_kit::{
    NSEventModifierFlags, NSImage, NSMenu, NSMenuDidBeginTrackingNotification, NSMenuItem,
    NSMenuItemBadge,
};
use objc2_foundation::{
    NSData, NSNotification, NSNotificationCenter, NSOperatingSystemVersion, NSOperationQueue,
    NSProcessInfo, NSSize, NSString,
};

use super::Mood;

/// The disabled rows the menu uses as section titles.
const HEADERS: &[&str] = &[
    "Needs You",
    "This Morning",
    "To Look At",
    "Working",
    "Recent",
];
/// Rows whose text after the tab is a count, shown as a badge.
const BADGED: &[&str] = &["Dream Journal", "New Models"];
/// Rows whose text after the tab is a shortcut, which stays where it is.
const SHORTCUT: &[&str] = &["Quick Ask"];
/// The first word of every greeting, which marks the header row.
const GREETINGS: &[&str] = &["Good morning", "Good afternoon", "Good evening", "Up late"];

fn at_least(major: isize, minor: isize) -> bool {
    NSProcessInfo::processInfo().isOperatingSystemAtLeastVersion(NSOperatingSystemVersion {
        majorVersion: major,
        minorVersion: minor,
        patchVersion: 0,
    })
}

/// Watches for the menu bar menu to open. Call once, on the main thread.
pub fn install() {
    if MainThreadMarker::new().is_none() {
        return;
    }
    let block = RcBlock::new(|note: NonNull<NSNotification>| {
        // SAFETY: AppKit passes a valid notification for the block's duration.
        let note = unsafe { note.as_ref() };
        let Some(menu) = note.object().and_then(|o| o.downcast::<NSMenu>().ok()) else {
            return;
        };
        if is_ours(&menu) {
            super::seen();
            dress(&menu);
        }
    });
    let center = NSNotificationCenter::defaultCenter();
    // SAFETY: the name is AppKit's own constant, the object filter is nil and
    // the block runs on the main queue, where AppKit menus live.
    let token = unsafe {
        center.addObserverForName_object_queue_usingBlock(
            Some(NSMenuDidBeginTrackingNotification),
            None,
            Some(&*NSOperationQueue::mainQueue()),
            &block,
        )
    };
    // The observer lives as long as the app.
    std::mem::forget(token);
}

/// The menu bar menu starts with a greeting and ends with Quit Outrein.
fn is_ours(menu: &NSMenu) -> bool {
    let items = menu.itemArray().to_vec();
    let first = items
        .first()
        .map(|i| i.title().to_string())
        .unwrap_or_default();
    let last = items
        .last()
        .map(|i| i.title().to_string())
        .unwrap_or_default();
    last == "Quit Outrein" && GREETINGS.contains(&first.as_str())
}

fn pip_image(mood: Mood) -> Option<objc2::rc::Retained<NSImage>> {
    let bytes: &[u8] = match mood {
        Mood::Working | Mood::Computer => {
            include_bytes!("../../../brand/pip/menubar/header-working.png")
        }
        Mood::Needs => include_bytes!("../../../brand/pip/menubar/header-listening.png"),
        Mood::Asleep => include_bytes!("../../../brand/pip/menubar/header-dreaming.png"),
        Mood::Done => include_bytes!("../../../brand/pip/menubar/header-done.png"),
        Mood::Error => include_bytes!("../../../brand/pip/menubar/header-error.png"),
        Mood::Idle | Mood::Offline => include_bytes!("../../../brand/pip/menubar/header-idle.png"),
    };
    let image = NSImage::initWithData(NSImage::alloc(), &NSData::with_bytes(bytes))?;
    image.setSize(NSSize::new(32.0, 32.0));
    Some(image)
}

fn dress(menu: &NSMenu) {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let headers = at_least(14, 0);
    let subtitles = at_least(14, 4);
    let items = menu.itemArray().to_vec();
    for (i, item) in items.iter().enumerate() {
        if let Some(sub) = item.submenu() {
            dress(&sub);
        }
        let title = item.title().to_string();
        // The greeting gets Pip, and the status line under it as its subtitle.
        if i == 0 && GREETINGS.contains(&title.as_str()) {
            if let Some(image) = pip_image(super::current_mood()) {
                item.setImage(Some(&*image));
            }
            if subtitles && let Some(status) = items.get(1) {
                item.setSubtitle(Some(&*status.title()));
                status.setHidden(true);
            }
            continue;
        }
        if title.starts_with(super::STOP_PREFIX) {
            item.setAlternate(true);
            item.setKeyEquivalentModifierMask(NSEventModifierFlags::Option);
            continue;
        }
        let section = HEADERS.contains(&title.as_str()) || title.starts_with("Ollama ·");
        if headers && section && !item.isEnabled() {
            let header = NSMenuItem::sectionHeaderWithTitle(&NSString::from_str(&title), mtm);
            menu.insertItem_atIndex(&header, menu.indexOfItem(item));
            item.setHidden(true);
            continue;
        }
        let Some((main, extra)) = title.split_once('\t') else {
            continue;
        };
        if SHORTCUT.contains(&main) {
            continue;
        }
        if headers && BADGED.contains(&main) {
            let badge = NSMenuItemBadge::initWithString(
                NSMenuItemBadge::alloc(),
                &NSString::from_str(extra),
            );
            item.setTitle(&NSString::from_str(main));
            item.setBadge(Some(&*badge));
        } else if subtitles {
            item.setTitle(&NSString::from_str(main));
            item.setSubtitle(Some(&*NSString::from_str(extra)));
        }
    }
}
