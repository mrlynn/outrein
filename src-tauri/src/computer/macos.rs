//! The accessibility API and an Esc watcher, through plain C calls.
//!
//! Elements are never kept between calls: a read walks the tree and copies
//! what it needs into `Node`s, and a press walks back down by child index.
//! That keeps CoreFoundation objects on one thread and out of shared state.

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering as AtomicOrdering};

use core_foundation::array::{CFArray, CFArrayRef};
use core_foundation::base::{CFType, CFTypeRef, TCFType};
use core_foundation::boolean::CFBoolean;
use core_foundation::dictionary::CFDictionary;
use core_foundation::number::CFNumber;
use core_foundation::string::{CFString, CFStringRef};

use super::{AppInfo, Desktop, Node};

type AXUIElementRef = CFTypeRef;
type AXError = i32;
const AX_SUCCESS: AXError = 0;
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
        cur.perform("AXPress")
            .map_err(|e| format!("couldn't press it: {}", ax_message(e)))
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
    if kind == KEY_DOWN
        && unsafe { CGEventGetIntegerValueField(event, KEYCODE_FIELD) } == ESCAPE
        && super::driving_label().is_some()
    {
        // Off the tap's thread, so the tap never stalls the keyboard.
        std::thread::spawn(super::stop_all);
    }
    event
}

/// Starts the Esc watcher once, on a thread of its own.
pub fn watch_escape() {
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
                    1u64 << KEY_DOWN,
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
