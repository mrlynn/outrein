//! The accessibility API and an Esc watcher, through plain C calls.
//!
//! Elements are never kept between calls: a read walks the tree and copies
//! what it needs into `Node`s, and a press walks back down by child index.
//! That keeps CoreFoundation objects on one thread and out of shared state.

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering as AtomicOrdering};

use core_foundation::array::{CFArray, CFArrayRef};
use core_foundation::base::{CFRelease, CFType, CFTypeRef, TCFType};
use core_foundation::boolean::CFBoolean;
use core_foundation::dictionary::CFDictionary;
use core_foundation::number::CFNumber;
use core_foundation::string::{CFString, CFStringRef};

use super::{AppInfo, Desktop, Node};

type AXUIElementRef = CFTypeRef;
type AXError = i32;
const AX_SUCCESS: AXError = 0;
const AX_VALUE_CGPOINT: u32 = 1;
const AX_VALUE_CGSIZE: u32 = 2;

/// Per-element limits, so a huge app can't stall a turn.
const MAX_DEPTH: usize = 40;
const MAX_NODES: usize = 3_000;
const MAX_WINDOWS: usize = 3;

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXIsProcessTrusted() -> bool;
    fn AXIsProcessTrustedWithOptions(options: CFTypeRef) -> bool;
    static kAXTrustedCheckOptionPrompt: CFStringRef;
    fn AXUIElementCreateApplication(pid: i32) -> AXUIElementRef;
    fn AXUIElementCopyAttributeValue(
        element: AXUIElementRef,
        attribute: CFStringRef,
        value: *mut CFTypeRef,
    ) -> AXError;
    fn AXUIElementCopyActionNames(element: AXUIElementRef, names: *mut CFArrayRef) -> AXError;
    fn AXUIElementPerformAction(element: AXUIElementRef, action: CFStringRef) -> AXError;
    fn AXUIElementSetAttributeValue(
        element: AXUIElementRef,
        attribute: CFStringRef,
        value: CFTypeRef,
    ) -> AXError;
    fn AXUIElementSetMessagingTimeout(element: AXUIElementRef, seconds: f32) -> AXError;
    fn AXValueGetType(value: CFTypeRef) -> u32;
    fn AXValueGetValue(value: CFTypeRef, kind: u32, out: *mut c_void) -> bool;
}

#[repr(C)]
#[derive(Default)]
struct CGSize {
    width: f64,
    height: f64,
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct CGPoint {
    x: f64,
    y: f64,
}

/// An AX element we own (released on drop).
struct El(CFType);

impl El {
    fn app(pid: i32) -> Option<El> {
        let raw = unsafe { AXUIElementCreateApplication(pid) };
        if raw.is_null() {
            return None;
        }
        let el = El(unsafe { CFType::wrap_under_create_rule(raw) });
        unsafe { AXUIElementSetMessagingTimeout(el.raw(), 1.0) };
        Some(el)
    }

    fn raw(&self) -> AXUIElementRef {
        self.0.as_CFTypeRef()
    }

    fn attr(&self, name: &str) -> Option<CFType> {
        let key = CFString::new(name);
        let mut out: CFTypeRef = std::ptr::null();
        let err = unsafe {
            AXUIElementCopyAttributeValue(self.raw(), key.as_concrete_TypeRef(), &mut out)
        };
        if err != AX_SUCCESS || out.is_null() {
            return None;
        }
        Some(unsafe { CFType::wrap_under_create_rule(out) })
    }

    fn string(&self, name: &str) -> String {
        self.attr(name)
            .and_then(|v| v.downcast::<CFString>())
            .map(|s| s.to_string())
            .unwrap_or_default()
    }

    fn boolean(&self, name: &str) -> Option<bool> {
        let v = self.attr(name)?;
        if let Some(b) = v.downcast::<CFBoolean>() {
            return Some(b.into());
        }
        v.downcast::<CFNumber>()
            .and_then(|n| n.to_i64())
            .map(|n| n != 0)
    }

    /// A value as text: strings as is, numbers and booleans spelled out.
    fn value(&self) -> Option<String> {
        let v = self.attr("AXValue")?;
        if let Some(s) = v.downcast::<CFString>() {
            return Some(s.to_string());
        }
        if let Some(b) = v.downcast::<CFBoolean>() {
            return Some(if bool::from(b) { "1" } else { "0" }.into());
        }
        if let Some(n) = v.downcast::<CFNumber>() {
            if let Some(i) = n.to_i64() {
                return Some(i.to_string());
            }
            return n.to_f64().map(|f| f.to_string());
        }
        None
    }

    fn elements(&self, name: &str) -> Vec<El> {
        let Some(v) = self.attr(name) else {
            return Vec::new();
        };
        if v.instance_of::<CFArray<CFType>>() {
            let arr: CFArray<CFType> =
                unsafe { CFArray::wrap_under_get_rule(v.as_CFTypeRef() as CFArrayRef) };
            return arr.iter().map(|e| El(e.clone())).collect();
        }
        Vec::new()
    }

    fn element(&self, name: &str) -> Option<El> {
        self.attr(name).map(El)
    }

    fn size(&self) -> Option<(f64, f64)> {
        let v = self.attr("AXSize")?;
        unsafe {
            if AXValueGetType(v.as_CFTypeRef()) != AX_VALUE_CGSIZE {
                return None;
            }
            let mut s = CGSize::default();
            AXValueGetValue(
                v.as_CFTypeRef(),
                AX_VALUE_CGSIZE,
                &mut s as *mut CGSize as *mut c_void,
            )
            .then_some((s.width, s.height))
        }
    }

    fn position(&self) -> Option<(f64, f64)> {
        let v = self.attr("AXPosition")?;
        unsafe {
            if AXValueGetType(v.as_CFTypeRef()) != AX_VALUE_CGPOINT {
                return None;
            }
            let mut p = CGPoint::default();
            AXValueGetValue(
                v.as_CFTypeRef(),
                AX_VALUE_CGPOINT,
                &mut p as *mut CGPoint as *mut c_void,
            )
            .then_some((p.x, p.y))
        }
    }

    fn set(&self, name: &str, value: &CFType) -> Result<(), AXError> {
        let key = CFString::new(name);
        match unsafe {
            AXUIElementSetAttributeValue(
                self.raw(),
                key.as_concrete_TypeRef(),
                value.as_CFTypeRef(),
            )
        } {
            AX_SUCCESS => Ok(()),
            err => Err(err),
        }
    }

    fn actions(&self) -> Vec<String> {
        let mut out: CFArrayRef = std::ptr::null();
        let err = unsafe { AXUIElementCopyActionNames(self.raw(), &mut out) };
        if err != AX_SUCCESS || out.is_null() {
            return Vec::new();
        }
        let arr: CFArray<CFString> = unsafe { CFArray::wrap_under_create_rule(out) };
        arr.iter().map(|s| s.to_string()).collect()
    }

    fn perform(&self, action: &str) -> Result<(), AXError> {
        let name = CFString::new(action);
        match unsafe { AXUIElementPerformAction(self.raw(), name.as_concrete_TypeRef()) } {
            AX_SUCCESS => Ok(()),
            err => Err(err),
        }
    }

    fn read(&self, depth: usize, budget: &mut usize) -> Node {
        *budget = budget.saturating_sub(1);
        let role = self.string("AXRole");
        let subrole = self.string("AXSubrole");
        let secure = subrole == "AXSecureTextField";
        let mut node = Node {
            title: self.string("AXTitle"),
            description: self.string("AXDescription"),
            value: if secure { None } else { self.value() },
            enabled: self.boolean("AXEnabled").unwrap_or(true),
            focused: self.boolean("AXFocused").unwrap_or(false),
            secure,
            pressable: self.actions().iter().any(|a| a == "AXPress"),
            size: self.size(),
            position: self.position(),
            role,
            subrole,
            children: Vec::new(),
        };
        if node.title.is_empty() && node.description.is_empty() && !secure {
            // Controls named by a label elsewhere, such as a field after "To:".
            node.description = self.string("AXHelp");
        }
        if depth < MAX_DEPTH {
            for c in self.elements("AXChildren") {
                if *budget == 0 {
                    break;
                }
                node.children.push(c.read(depth + 1, budget));
            }
        }
        node
    }

    /// The app's windows (focused one first), then its menu bar.
    fn roots(&self, menus: bool) -> Vec<El> {
        let mut out: Vec<El> = self.elements("AXWindows");
        if let Some(focused) = self.element("AXFocusedWindow")
            && let Some(i) = out.iter().position(|w| w.0 == focused.0)
        {
            let w = out.remove(i);
            out.insert(0, w);
        }
        out.truncate(MAX_WINDOWS);
        if menus && let Some(bar) = self.element("AXMenuBar") {
            out.push(bar);
        }
        out
    }
}

fn ax_message(err: AXError) -> &'static str {
    match err {
        -25204 => "the app didn't answer in time (it may be busy)",
        -25205 => "this element can't do that",
        -25202 => "the element is gone",
        -25211 => "macOS refused: OpenHarness needs Accessibility access",
        -25212 | -25213 => "the app can't be read through accessibility",
        _ => "the accessibility call failed",
    }
}

pub struct Mac;

impl Desktop for Mac {
    fn supported(&self) -> bool {
        true
    }

    fn trusted(&self) -> bool {
        unsafe { AXIsProcessTrusted() }
    }

    fn apps(&self) -> Vec<AppInfo> {
        use objc2_app_kit::{NSApplicationActivationPolicy, NSWorkspace};
        let ws = NSWorkspace::sharedWorkspace();
        let mut out = Vec::new();
        for app in ws.runningApplications().iter() {
            if app.activationPolicy() != NSApplicationActivationPolicy::Regular {
                continue;
            }
            let Some(bundle_id) = app.bundleIdentifier().map(|s| s.to_string()) else {
                continue;
            };
            let name = app
                .localizedName()
                .map(|s| s.to_string())
                .unwrap_or_else(|| bundle_id.clone());
            out.push(AppInfo {
                name,
                bundle_id,
                pid: app.processIdentifier(),
            });
        }
        out
    }

    fn read(&self, app: &AppInfo, menus: bool) -> Result<Vec<Node>, String> {
        let el = El::app(app.pid).ok_or("the app can't be read")?;
        let roots = el.roots(menus);
        if roots.is_empty() {
            return Err(format!(
                "{} has no open window that can be read. Ask the person to open one.",
                app.name
            ));
        }
        let mut budget = MAX_NODES;
        Ok(roots.iter().map(|r| r.read(0, &mut budget)).collect())
    }

    fn press(&self, app: &AppInfo, path: &[usize], role: &str) -> Result<(), String> {
        walk(app, path, role)?
            .perform("AXPress")
            .map_err(|e| format!("couldn't press it: {}", ax_message(e)))
    }

    fn focus(&self, app: &AppInfo, path: &[usize], role: &str) -> Result<(), String> {
        walk(app, path, role)?
            .set("AXFocused", &CFBoolean::true_value().as_CFType())
            .map_err(|e| format!("couldn't put the cursor there: {}", ax_message(e)))
    }

    fn set_value(
        &self,
        app: &AppInfo,
        path: &[usize],
        role: &str,
        text: &str,
    ) -> Result<(), String> {
        let el = walk(app, path, role)?;
        if el.string("AXSubrole") == "AXSecureTextField" {
            return Err("that's a password field".into());
        }
        el.set("AXValue", &CFString::new(text).as_CFType())
            .map_err(|e| format!("couldn't set the text: {}", ax_message(e)))
    }

    fn focused_secure(&self, app: &AppInfo) -> bool {
        El::app(app.pid)
            .and_then(|a| a.element("AXFocusedUIElement"))
            .is_some_and(|f| f.string("AXSubrole") == "AXSecureTextField")
    }

    fn type_text(&self, app: &AppInfo, text: &str) -> Result<(), String> {
        let units: Vec<u16> = text.encode_utf16().collect();
        // Events carry at most 20 UTF-16 units each.
        for chunk in units.chunks(20) {
            for down in [true, false] {
                let ev = Event::key(0, down)?;
                unsafe { CGEventKeyboardSetUnicodeString(ev.0, chunk.len(), chunk.as_ptr()) };
                ev.post_to(app.pid);
            }
            std::thread::sleep(std::time::Duration::from_millis(8));
        }
        Ok(())
    }

    fn key(&self, app: &AppInfo, key: &super::actions::Key) -> Result<(), String> {
        for down in [true, false] {
            let ev = Event::key(key.code, down)?;
            unsafe { CGEventSetFlags(ev.0, key.flags) };
            ev.post_to(app.pid);
        }
        Ok(())
    }

    fn scroll(&self, _app: &AppInfo, at: (f64, f64), dx: i32, dy: i32) -> Result<(), String> {
        // Scroll wheel: positive is up and left, so flip the signs.
        let raw = unsafe {
            CGEventCreateScrollWheelEvent2(std::ptr::null(), SCROLL_LINE, 2, -dy, -dx, 0)
        };
        let ev = Event::wrap(raw)?;
        unsafe { CGEventSetLocation(ev.0, CGPoint { x: at.0, y: at.1 }) };
        ev.post();
        Ok(())
    }

    fn click_at(&self, app: &AppInfo, at: (f64, f64)) -> Result<(), String> {
        activate(app.pid);
        std::thread::sleep(std::time::Duration::from_millis(150));
        let back = unsafe {
            let here = CGEventCreate(std::ptr::null());
            let p = if here.is_null() {
                None
            } else {
                Some(CGEventGetLocation(here))
            };
            if !here.is_null() {
                CFRelease(here as CFTypeRef);
            }
            p
        };
        let point = CGPoint { x: at.0, y: at.1 };
        for kind in [MOUSE_MOVED, LEFT_DOWN, LEFT_UP] {
            let raw = unsafe { CGEventCreateMouseEvent(std::ptr::null(), kind, point, 0) };
            let ev = Event::wrap(raw)?;
            if kind != MOUSE_MOVED {
                unsafe { CGEventSetIntegerValueField(ev.0, CLICK_STATE_FIELD, 1) };
            }
            ev.post();
            std::thread::sleep(std::time::Duration::from_millis(30));
        }
        if let Some(p) = back {
            unsafe { CGWarpMouseCursorPosition(p) };
        }
        Ok(())
    }

    fn installed(&self, query: &str) -> Option<AppInfo> {
        let q = query.trim().trim_end_matches(".app").to_lowercase();
        if q.is_empty() {
            return None;
        }
        let home = std::env::var("HOME").unwrap_or_default();
        let dirs = [
            "/Applications".to_string(),
            "/Applications/Utilities".to_string(),
            "/System/Applications".to_string(),
            "/System/Applications/Utilities".to_string(),
            format!("{home}/Applications"),
        ];
        for dir in dirs {
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            for e in entries.flatten() {
                let file = e.file_name().to_string_lossy().to_string();
                let Some(name) = file.strip_suffix(".app") else {
                    continue;
                };
                let Some(bundle_id) = bundle_id_of(&e.path()) else {
                    continue;
                };
                if name.to_lowercase() == q || bundle_id.to_lowercase() == q {
                    return Some(AppInfo {
                        name: name.to_string(),
                        bundle_id,
                        pid: 0,
                    });
                }
            }
        }
        None
    }

    fn launch(&self, app: &AppInfo) -> Result<AppInfo, String> {
        let status = std::process::Command::new("open")
            .args(["-b", &app.bundle_id])
            .status()
            .map_err(|e| format!("couldn't run open: {e}"))?;
        if !status.success() {
            return Err(format!("macOS couldn't open {}", app.name));
        }
        for _ in 0..40 {
            if let Some(running) = self
                .apps()
                .into_iter()
                .find(|a| a.bundle_id.eq_ignore_ascii_case(&app.bundle_id))
            {
                return Ok(running);
            }
            std::thread::sleep(std::time::Duration::from_millis(250));
        }
        Err(format!("{} didn't finish opening in 10 seconds", app.name))
    }
    fn screen_trusted(&self) -> bool {
        unsafe { CGPreflightScreenCaptureAccess() }
    }
    fn capture(&self, app: &AppInfo) -> Result<super::capture::Shot, String> {
        let (id, frame) =
            front_window(app.pid).ok_or_else(|| format!("{} has no window on screen", app.name))?;
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or_default();
        let path = std::env::temp_dir().join(format!("openharness-shot-{}-{nanos}.png", app.pid));
        // screencapture asks ScreenCaptureKit for one window, under this
        // app's Screen Recording grant. -o leaves out the shadow, -x the sound.
        let status = std::process::Command::new("/usr/sbin/screencapture")
            .args(["-x", "-o", "-t", "png", &format!("-l{id}")])
            .arg(&path)
            .status()
            .map_err(|e| format!("couldn't run screencapture: {e}"))?;
        let bytes = std::fs::read(&path);
        let _ = std::fs::remove_file(&path);
        match bytes {
            Ok(b) if status.success() && !b.is_empty() => {
                Ok(super::capture::Shot { bytes: b, frame })
            }
            _ => Err(format!(
                "macOS couldn't take a picture of {}'s window",
                app.name
            )),
        }
    }
}

/// Walks from the app's roots (windows, then the menu bar) down `path`,
/// checking the element still has `role`.
fn walk(app: &AppInfo, path: &[usize], role: &str) -> Result<El, String> {
    let el = El::app(app.pid).ok_or("the app can't be read")?;
    let (first, rest) = path.split_first().ok_or("no element")?;
    let mut roots = el.roots(true);
    if *first >= roots.len() {
        return Err("the window is gone".into());
    }
    let mut cur = roots.swap_remove(*first);
    for i in rest {
        let mut kids = cur.elements("AXChildren");
        if *i >= kids.len() {
            return Err("the window changed; read it again".into());
        }
        cur = kids.swap_remove(*i);
    }
    if cur.string("AXRole") != role {
        return Err("the window changed; read it again".into());
    }
    Ok(cur)
}

fn bundle_id_of(app: &std::path::Path) -> Option<String> {
    let out = std::process::Command::new("plutil")
        .args(["-extract", "CFBundleIdentifier", "raw", "-o", "-"])
        .arg(app.join("Contents/Info.plist"))
        .output()
        .ok()?;
    let id = String::from_utf8(out.stdout).ok()?.trim().to_string();
    (out.status.success() && !id.is_empty()).then_some(id)
}

fn activate(pid: i32) {
    use objc2_app_kit::{NSApplicationActivationOptions, NSRunningApplication};
    if let Some(app) = NSRunningApplication::runningApplicationWithProcessIdentifier(pid) {
        app.activateWithOptions(NSApplicationActivationOptions::empty());
    }
}

fn frontmost_pid() -> Option<i32> {
    use objc2_app_kit::NSWorkspace;
    NSWorkspace::sharedWorkspace()
        .frontmostApplication()
        .map(|a| a.processIdentifier())
}

/// A CGEvent we made, marked as ours so the input watcher can tell it from
/// the person's, and released on drop.
struct Event(CGEventRef);

impl Event {
    fn wrap(raw: CGEventRef) -> Result<Event, String> {
        if raw.is_null() {
            return Err("macOS refused to make the event".into());
        }
        unsafe { CGEventSetIntegerValueField(raw, USER_DATA_FIELD, OURS) };
        Ok(Event(raw))
    }

    fn key(code: u16, down: bool) -> Result<Event, String> {
        Event::wrap(unsafe { CGEventCreateKeyboardEvent(std::ptr::null(), code, down) })
    }

    fn post_to(&self, pid: i32) {
        unsafe { CGEventPostToPid(pid, self.0) };
    }

    fn post(&self) {
        unsafe { CGEventPost(HID_TAP, self.0) };
    }
}

impl Drop for Event {
    fn drop(&mut self) {
        unsafe { CFRelease(self.0 as CFTypeRef) };
    }
}

/// Adds the app to Privacy & Security › Accessibility (macOS shows its own
/// prompt the first time), then opens that pane.
pub fn request_access() {
    unsafe {
        let key = CFString::wrap_under_get_rule(kAXTrustedCheckOptionPrompt);
        let opts = CFDictionary::from_CFType_pairs(&[(
            key.as_CFType(),
            CFBoolean::true_value().as_CFType(),
        )]);
        AXIsProcessTrustedWithOptions(opts.as_CFTypeRef());
    }
    let _ = std::process::Command::new("open")
        .arg("x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility")
        .spawn();
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGPreflightScreenCaptureAccess() -> bool;
    fn CGRequestScreenCaptureAccess() -> bool;
    fn CGWindowListCopyWindowInfo(option: u32, relative_to: u32) -> CFArrayRef;
}

const ON_SCREEN_ONLY: u32 = 1 << 0;
const EXCLUDE_DESKTOP: u32 = 1 << 4;

/// The app's frontmost ordinary window: its id and frame in points. Window
/// lists come front to back, and need no Screen Recording for these fields.
fn front_window(pid: i32) -> Option<(u32, (f64, f64, f64, f64))> {
    let raw = unsafe { CGWindowListCopyWindowInfo(ON_SCREEN_ONLY | EXCLUDE_DESKTOP, 0) };
    if raw.is_null() {
        return None;
    }
    let list: CFArray<CFType> = unsafe { CFArray::wrap_under_create_rule(raw) };
    let key = CFString::from_static_string;
    let num = |d: &CFDictionary<CFString, CFType>, k: &'static str| {
        d.find(key(k))
            .and_then(|v| v.downcast::<CFNumber>())
            .and_then(|n| n.to_f64())
    };
    for item in list.iter() {
        let dict: CFDictionary<CFString, CFType> =
            unsafe { CFDictionary::wrap_under_get_rule(item.as_CFTypeRef() as _) };
        if num(&dict, "kCGWindowOwnerPID") != Some(pid as f64)
            || num(&dict, "kCGWindowLayer") != Some(0.0)
        {
            continue;
        }
        let Some(id) = num(&dict, "kCGWindowNumber") else {
            continue;
        };
        let Some(bounds) = dict
            .find(key("kCGWindowBounds"))
            .and_then(|v| v.downcast::<CFDictionary>())
        else {
            continue;
        };
        let bounds: CFDictionary<CFString, CFType> =
            unsafe { CFDictionary::wrap_under_get_rule(bounds.as_concrete_TypeRef()) };
        let (Some(x), Some(y), Some(w), Some(h)) = (
            num(&bounds, "X"),
            num(&bounds, "Y"),
            num(&bounds, "Width"),
            num(&bounds, "Height"),
        ) else {
            continue;
        };
        if w >= 40.0 && h >= 40.0 {
            return Some((id as u32, (x, y, w, h)));
        }
    }
    None
}

/// Lists the app under Screen Recording (macOS asks once) and opens the pane.
pub fn request_screen_access() {
    unsafe { CGRequestScreenCaptureAccess() };
    let _ = std::process::Command::new("open")
        .arg("x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture")
        .spawn();
}

// ---------------------------------------------------------------------------
// Esc anywhere stops the run. An event tap at the session level sees key
// presses in every app; it needs the same Accessibility access, passes every
// event on untouched, and only acts while some chat is using an app.

type CGEventRef = *mut c_void;
type CGEventTapProxy = *mut c_void;
type TapCallback = extern "C" fn(CGEventTapProxy, u32, CGEventRef, *mut c_void) -> CGEventRef;

const SESSION_TAP: u32 = 1;
const HEAD_INSERT: u32 = 0;
const TAP_DEFAULT: u32 = 0;
const KEY_DOWN: u32 = 10;
const TAP_DISABLED_BY_TIMEOUT: u32 = 0xFFFF_FFFE;
const TAP_DISABLED_BY_USER: u32 = 0xFFFF_FFFF;
const KEYCODE_FIELD: u32 = 9;
const ESCAPE: i64 = 53;
const LEFT_DOWN: u32 = 1;
const LEFT_UP: u32 = 2;
const RIGHT_DOWN: u32 = 3;
const MOUSE_MOVED: u32 = 5;
const OTHER_DOWN: u32 = 25;
const HID_TAP: u32 = 0;
const SCROLL_LINE: u32 = 1;
const CLICK_STATE_FIELD: u32 = 1;
/// kCGEventSourceUserData: where our events carry `OURS`.
const USER_DATA_FIELD: u32 = 42;
const OURS: i64 = 0x0b0e_4a52;

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGEventTapCreate(
        tap: u32,
        place: u32,
        options: u32,
        mask: u64,
        callback: TapCallback,
        info: *mut c_void,
    ) -> CFTypeRef;
    fn CGEventTapEnable(tap: CFTypeRef, enable: bool);
    fn CGEventGetIntegerValueField(event: CGEventRef, field: u32) -> i64;
    fn CGEventSetIntegerValueField(event: CGEventRef, field: u32, value: i64);
    fn CGEventCreate(source: *const c_void) -> CGEventRef;
    fn CGEventCreateKeyboardEvent(source: *const c_void, key: u16, down: bool) -> CGEventRef;
    fn CGEventKeyboardSetUnicodeString(event: CGEventRef, length: usize, chars: *const u16);
    fn CGEventSetFlags(event: CGEventRef, flags: u64);
    fn CGEventCreateMouseEvent(
        source: *const c_void,
        kind: u32,
        point: CGPoint,
        button: u32,
    ) -> CGEventRef;
    fn CGEventCreateScrollWheelEvent2(
        source: *const c_void,
        units: u32,
        wheel_count: u32,
        wheel1: i32,
        wheel2: i32,
        wheel3: i32,
    ) -> CGEventRef;
    fn CGEventSetLocation(event: CGEventRef, point: CGPoint);
    fn CGEventGetLocation(event: CGEventRef) -> CGPoint;
    fn CGEventPost(tap: u32, event: CGEventRef);
    fn CGEventPostToPid(pid: i32, event: CGEventRef);
    fn CGWarpMouseCursorPosition(point: CGPoint) -> i32;
}

static TAP: std::sync::atomic::AtomicPtr<c_void> =
    std::sync::atomic::AtomicPtr::new(std::ptr::null_mut());

extern "C" fn on_event(
    _proxy: CGEventTapProxy,
    kind: u32,
    event: CGEventRef,
    _info: *mut c_void,
) -> CGEventRef {
    if kind == TAP_DISABLED_BY_TIMEOUT || kind == TAP_DISABLED_BY_USER {
        let tap = TAP.load(std::sync::atomic::Ordering::SeqCst);
        if !tap.is_null() {
            unsafe { CGEventTapEnable(tap as CFTypeRef, true) };
        }
        return event;
    }
    if super::driving_label().is_none()
        || unsafe { CGEventGetIntegerValueField(event, USER_DATA_FIELD) } == OURS
    {
        return event;
    }
    // Everything below runs off the tap's thread, so the tap never stalls input.
    if kind == KEY_DOWN {
        if unsafe { CGEventGetIntegerValueField(event, KEYCODE_FIELD) } == ESCAPE {
            std::thread::spawn(super::stop_all);
        } else {
            // Typing in the app the agent is using: the person took over.
            std::thread::spawn(|| {
                if let Some(d) = super::driven()
                    && frontmost_pid() == Some(d.pid)
                {
                    super::interrupt_all("typed");
                }
            });
        }
    } else if matches!(kind, LEFT_DOWN | RIGHT_DOWN | OTHER_DOWN) {
        // A click inside the window the agent is using: the person took over.
        let at = unsafe { CGEventGetLocation(event) };
        if let Some(d) = super::driven() {
            let (x, y, w, h) = d.frame;
            if at.x >= x && at.x <= x + w && at.y >= y && at.y <= y + h {
                std::thread::spawn(|| super::interrupt_all("clicked"));
            }
        }
    }
    event
}

/// Starts the input watcher once, on a thread of its own: Esc stops, and a
/// click or keystroke of the person's in the driven app pauses.
pub fn watch_input() {
    // Started again on a later run if Accessibility was off the first time.
    static STARTED: AtomicBool = AtomicBool::new(false);
    if STARTED.swap(true, AtomicOrdering::SeqCst) {
        return;
    }
    {
        std::thread::spawn(|| {
            use core_foundation::mach_port::{CFMachPort, CFMachPortRef};
            use core_foundation::runloop::{CFRunLoop, kCFRunLoopCommonModes};
            let tap = unsafe {
                CGEventTapCreate(
                    SESSION_TAP,
                    HEAD_INSERT,
                    TAP_DEFAULT,
                    (1u64 << KEY_DOWN)
                        | (1u64 << LEFT_DOWN)
                        | (1u64 << RIGHT_DOWN)
                        | (1u64 << OTHER_DOWN),
                    on_event,
                    std::ptr::null_mut(),
                )
            };
            if tap.is_null() {
                eprintln!("computer use: the Esc watcher needs Accessibility access");
                STARTED.store(false, AtomicOrdering::SeqCst);
                return;
            }
            TAP.store(tap as *mut c_void, std::sync::atomic::Ordering::SeqCst);
            let port = unsafe { CFMachPort::wrap_under_create_rule(tap as CFMachPortRef) };
            let Ok(source) = port.create_runloop_source(0) else {
                return;
            };
            let run_loop = CFRunLoop::get_current();
            unsafe { run_loop.add_source(&source, kCFRunLoopCommonModes) };
            unsafe { CGEventTapEnable(tap, true) };
            CFRunLoop::run_current();
        });
    }
}
