//! Hearing a call on a Mac: the call app's own sound through a Core Audio
//! process tap, and the microphone next to it. Two separate streams, so who
//! is "You" and who is "Them" never has to be guessed.
//!
//! The tap calls arrived in macOS 14.4 and Outrein starts on 13, so they are
//! looked up when needed; linking them would stop the app opening at all.

use std::ffi::{CStr, c_void};
use std::ptr::NonNull;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use block2::RcBlock;
use dispatch2::{DispatchQueue, DispatchRetained};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Bool};
use objc2::{AnyThread, class, msg_send};
use objc2_core_audio::*;
use objc2_core_audio_types::{
    AudioBufferList, AudioStreamBasicDescription, AudioTimeStamp, kAudioFormatFlagIsFloat,
    kAudioFormatFlagIsNonInterleaved, kAudioFormatLinearPCM,
};
use objc2_core_foundation::CFDictionary;
use objc2_foundation::{NSArray, NSDictionary, NSNumber, NSString, NSUUID};

use super::sound::mono;
use super::{CallEnd, Heard, Mic, MicAccess, Microphone, Program, Sound, Target, Who};

type Send = Arc<dyn Fn(Heard) + std::marker::Send + Sync>;

/// How often apps and devices are looked at again: Zoom starts new processes
/// as a call begins, and people put headphones on halfway.
const LOOK_AGAIN: Duration = Duration::from_secs(1);
/// Only zeros for this long, while the app says it is playing, means macOS
/// is holding the sound back. It never says so.
const SUSPICIOUS: Duration = Duration::from_secs(10);

// ---- Core Audio, a little safer ----

fn status_text(what: &str, status: i32) -> String {
    let code = status.to_be_bytes();
    if code.iter().all(u8::is_ascii_graphic) {
        format!("{what} (Core Audio: {})", String::from_utf8_lossy(&code))
    } else {
        format!("{what} (Core Audio: {status})")
    }
}

fn address(selector: u32, scope: u32) -> AudioObjectPropertyAddress {
    AudioObjectPropertyAddress {
        mSelector: selector,
        mScope: scope,
        mElement: kAudioObjectPropertyElementMain,
    }
}

/// Reads one plain value: a number, an id or a format.
fn value<T: Copy + Default>(object: AudioObjectID, selector: u32, scope: u32) -> Option<T> {
    let mut address = address(selector, scope);
    let mut size = size_of::<T>() as u32;
    let mut out = T::default();
    // SAFETY: `out` has room for `size` bytes, and T is a plain C value.
    let status = unsafe {
        AudioObjectGetPropertyData(
            object,
            NonNull::from(&mut address),
            0,
            std::ptr::null(),
            NonNull::from(&mut size),
            NonNull::from(&mut out).cast(),
        )
    };
    (status == 0 && size as usize == size_of::<T>()).then_some(out)
}

fn text(object: AudioObjectID, selector: u32) -> Option<String> {
    let mut address = address(selector, kAudioObjectPropertyScopeGlobal);
    let mut size = size_of::<*mut NSString>() as u32;
    let mut out: *mut NSString = std::ptr::null_mut();
    // SAFETY: these selectors return one CFString, which is an NSString, and
    // the caller owns it.
    unsafe {
        let status = AudioObjectGetPropertyData(
            object,
            NonNull::from(&mut address),
            0,
            std::ptr::null(),
            NonNull::from(&mut size),
            NonNull::from(&mut out).cast(),
        );
        if status != 0 {
            return None;
        }
        Retained::from_raw(out).map(|s| s.to_string())
    }
}

fn objects(selector: u32) -> Vec<AudioObjectID> {
    let mut address = address(selector, kAudioObjectPropertyScopeGlobal);
    let system = kAudioObjectSystemObject as AudioObjectID;
    let mut size = 0u32;
    // SAFETY: the list is read into a buffer of the size Core Audio asked for,
    // and cut to the size it then wrote.
    unsafe {
        let status = AudioObjectGetPropertyDataSize(
            system,
            NonNull::from(&mut address),
            0,
            std::ptr::null(),
            NonNull::from(&mut size),
        );
        if status != 0 || size == 0 {
            return Vec::new();
        }
        let mut ids = vec![0 as AudioObjectID; size as usize / size_of::<AudioObjectID>()];
        let Some(room) = NonNull::new(ids.as_mut_ptr()) else {
            return Vec::new();
        };
        let status = AudioObjectGetPropertyData(
            system,
            NonNull::from(&mut address),
            0,
            std::ptr::null(),
            NonNull::from(&mut size),
            room.cast(),
        );
        if status != 0 {
            return Vec::new();
        }
        ids.truncate(size as usize / size_of::<AudioObjectID>());
        ids
    }
}

/// Every program Core Audio knows about. macOS 14 and later.
pub fn programs() -> Vec<Program> {
    let flag = |id, selector| {
        value::<u32>(id, selector, kAudioObjectPropertyScopeGlobal).unwrap_or(0) != 0
    };
    objects(kAudioHardwarePropertyProcessObjectList)
        .into_iter()
        .map(|id| {
            let pid = value::<i32>(
                id,
                kAudioProcessPropertyPID,
                kAudioObjectPropertyScopeGlobal,
            )
            .unwrap_or(0);
            Program {
                id,
                pid: u32::try_from(pid).unwrap_or(0),
                parent: parent(pid).unwrap_or(0),
                bundle: text(id, kAudioProcessPropertyBundleID).unwrap_or_default(),
                hears: flag(id, kAudioProcessPropertyIsRunningInput),
                plays: flag(id, kAudioProcessPropertyIsRunningOutput),
            }
        })
        .collect()
}

/// The process that started this one.
fn parent(pid: i32) -> Option<u32> {
    // SAFETY: a plain C struct of numbers, for which zeros are fine.
    let mut info: libc::proc_bsdinfo = unsafe { std::mem::zeroed() };
    let size = size_of::<libc::proc_bsdinfo>() as i32;
    // SAFETY: `info` has room for the `size` bytes this call may write.
    let got = unsafe {
        libc::proc_pidinfo(
            pid,
            libc::PROC_PIDTBSDINFO,
            0,
            (&raw mut info).cast::<c_void>(),
            size,
        )
    };
    (got == size).then_some(info.pbi_ppid)
}

fn default_device(selector: u32) -> Option<AudioObjectID> {
    value::<AudioObjectID>(
        kAudioObjectSystemObject as AudioObjectID,
        selector,
        kAudioObjectPropertyScopeGlobal,
    )
    .filter(|id| *id != kAudioObjectUnknown)
}

type CreateTap = unsafe extern "C-unwind" fn(*const CATapDescription, *mut AudioObjectID) -> i32;
type DestroyTap = unsafe extern "C-unwind" fn(AudioObjectID) -> i32;

fn tap_calls() -> Option<(CreateTap, DestroyTap)> {
    let find = |name: &CStr| {
        // SAFETY: a lookup by name in the libraries already loaded.
        let p = unsafe { libc::dlsym(libc::RTLD_DEFAULT, name.as_ptr()) };
        (!p.is_null()).then_some(p)
    };
    let create = find(c"AudioHardwareCreateProcessTap")?;
    let destroy = find(c"AudioHardwareDestroyProcessTap")?;
    // SAFETY: these are the signatures in <CoreAudio/AudioHardwareTapping.h>.
    unsafe {
        Some((
            std::mem::transmute::<*mut c_void, CreateTap>(create),
            std::mem::transmute::<*mut c_void, DestroyTap>(destroy),
        ))
    }
}

/// Why this Mac can't be listened on, if it can't.
pub fn problem() -> Option<String> {
    tap_calls()
        .is_none()
        .then(|| "Listening to a call needs macOS 14.4 or later.".to_string())
}

// ---- Permission for the microphone ----

#[link(name = "AVFoundation", kind = "framework")]
unsafe extern "C" {
    static AVMediaTypeAudio: &'static NSString;
}

/// What macOS says about the microphone, without asking the person.
pub fn mic_access() -> MicAccess {
    // SAFETY: a class method that takes a media type and returns a number.
    let status: isize = unsafe {
        msg_send![class!(AVCaptureDevice), authorizationStatusForMediaType: AVMediaTypeAudio]
    };
    match status {
        0 => MicAccess::NotAsked,
        3 => MicAccess::Yes,
        _ => MicAccess::No,
    }
}

/// Has macOS ask the person. `answer` is called once, on another thread, and
/// no microphone is opened by any of this.
pub fn ask_for_mic(answer: impl Fn(bool) + std::marker::Send + 'static) {
    let block = RcBlock::new(move |yes: Bool| answer(yes.as_bool()));
    // SAFETY: AVFoundation copies the block and calls it with one BOOL.
    unsafe {
        let _: () = msg_send![
            class!(AVCaptureDevice),
            requestAccessForMediaType: AVMediaTypeAudio,
            completionHandler: &*block
        ];
    }
}

// ---- What runs while listening ----

/// A device being read. Stops when dropped.
struct Reader {
    device: AudioObjectID,
    proc_id: AudioDeviceIOProcID,
    /// Something other than zeros has arrived.
    alive: Arc<AtomicBool>,
    /// After any permission question: starting waits for the answer.
    began: Instant,
    // Held until reading has stopped.
    _queue: DispatchRetained<DispatchQueue>,
}

impl Reader {
    fn start(
        device: AudioObjectID,
        format: AudioStreamBasicDescription,
        who: Who,
        send: Send,
    ) -> Result<Self, String> {
        let float = format.mFormatID == kAudioFormatLinearPCM
            && format.mFormatFlags & kAudioFormatFlagIsFloat != 0
            && format.mBitsPerChannel == 32;
        if !float || format.mSampleRate < 1.0 {
            return Err("that sound device gives a format this can't read".into());
        }
        let rate = format.mSampleRate.round() as u32;
        let split = format.mFormatFlags & kAudioFormatFlagIsNonInterleaved != 0;
        let alive = Arc::new(AtomicBool::new(false));
        let seen = alive.clone();
        let block = RcBlock::new(
            move |_now: NonNull<AudioTimeStamp>,
                  input: NonNull<AudioBufferList>,
                  _at: NonNull<AudioTimeStamp>,
                  _output: NonNull<AudioBufferList>,
                  _when: NonNull<AudioTimeStamp>| {
                // SAFETY: Core Audio keeps the list alive for this call, and
                // it has mNumberBuffers entries of mDataByteSize bytes.
                let samples = unsafe {
                    let list = input.as_ptr();
                    let count = (*list).mNumberBuffers as usize;
                    if count == 0 {
                        return;
                    }
                    let first =
                        (&raw const (*list).mBuffers).cast::<objc2_core_audio_types::AudioBuffer>();
                    // A headset is both ends: its microphone comes first in
                    // the combined device and the tap comes last.
                    let pick = if who == Who::Them && !split {
                        count - 1
                    } else {
                        0
                    };
                    let buffer = &*first.add(pick);
                    if buffer.mData.is_null() {
                        return;
                    }
                    let data = std::slice::from_raw_parts(
                        buffer.mData.cast::<f32>(),
                        buffer.mDataByteSize as usize / size_of::<f32>(),
                    );
                    mono(data, buffer.mNumberChannels as usize)
                };
                if samples.is_empty() {
                    return;
                }
                if samples.iter().any(|s| *s != 0.0) {
                    seen.store(true, Ordering::Relaxed);
                }
                send(Heard::Sound(Sound {
                    who,
                    rate,
                    samples,
                    at: Some(Instant::now()),
                }));
            },
        );
        let queue = DispatchQueue::new("com.outrein.listen", None);
        // macOS asks for permission here, the first time, and this doesn't
        // return until the question is answered.
        let mut proc_id: AudioDeviceIOProcID = None;
        // SAFETY: Core Audio copies the block; the queue outlives the reader.
        let status = unsafe {
            AudioDeviceCreateIOProcIDWithBlock(
                NonNull::from(&mut proc_id),
                device,
                Some(&queue),
                RcBlock::as_ptr(&block),
            )
        };
        if status != 0 {
            return Err(status_text("could not read that sound device", status));
        }
        let mut reader = Self {
            device,
            proc_id,
            alive,
            began: Instant::now(),
            _queue: queue,
        };
        // SAFETY: the id was made for this device just above.
        let status = unsafe { AudioDeviceStart(device, proc_id) };
        if status != 0 {
            return Err(status_text("could not start listening", status));
        }
        reader.began = Instant::now();
        Ok(reader)
    }

    fn only_zeros(&self) -> bool {
        !self.alive.load(Ordering::Relaxed) && self.began.elapsed() > SUSPICIOUS
    }
}

impl Drop for Reader {
    fn drop(&mut self) {
        // SAFETY: stops and removes what `start` made, once.
        unsafe {
            AudioDeviceStop(self.device, self.proc_id);
            AudioDeviceDestroyIOProcID(self.device, self.proc_id);
        }
    }
}

struct TapId(AudioObjectID, DestroyTap);

impl Drop for TapId {
    fn drop(&mut self) {
        // SAFETY: destroys the tap this value stands for, once.
        unsafe { (self.1)(self.0) };
    }
}

struct Combined(AudioObjectID);

impl Drop for Combined {
    fn drop(&mut self) {
        // SAFETY: destroys the device this value stands for, once.
        unsafe { AudioHardwareDestroyAggregateDevice(self.0) };
    }
}

/// The call app's sound. Fields drop in order: the reader, then the device
/// it reads, then the tap inside it.
struct AppSound {
    reader: Reader,
    _device: Combined,
    _tap: TapId,
    programs: Vec<AudioObjectID>,
    output: AudioObjectID,
}

fn object<T: objc2::Message>(value: Retained<T>) -> Retained<AnyObject> {
    // SAFETY: every Objective-C object is an AnyObject.
    unsafe { Retained::cast_unchecked(value) }
}

fn dictionary(entries: &[(&CStr, Retained<AnyObject>)]) -> Retained<NSDictionary<NSString>> {
    let keys: Vec<Retained<NSString>> = entries
        .iter()
        .map(|(k, _)| NSString::from_str(&k.to_string_lossy()))
        .collect();
    let keys: Vec<&NSString> = keys.iter().map(|k| &**k).collect();
    let values: Vec<&AnyObject> = entries.iter().map(|(_, v)| &**v).collect();
    NSDictionary::from_slices(&keys, &values)
}

impl AppSound {
    fn start(
        programs: Vec<AudioObjectID>,
        everything: bool,
        // Heard by Pip and not by the person, who may be on the same call.
        mute: bool,
        output: AudioObjectID,
        send: Send,
    ) -> Result<Self, String> {
        let (create, destroy) =
            tap_calls().ok_or("Listening to a call needs macOS 14.4 or later.")?;
        let numbers: Vec<Retained<NSNumber>> =
            programs.iter().map(|id| NSNumber::new_u32(*id)).collect();
        let list = NSArray::from_retained_slice(&numbers);
        let uuid = NSUUID::new();
        // SAFETY: plain setters on an object made here.
        let description = unsafe {
            let d = if everything {
                CATapDescription::initMonoGlobalTapButExcludeProcesses(
                    CATapDescription::alloc(),
                    &list,
                )
            } else {
                CATapDescription::initMonoMixdownOfProcesses(CATapDescription::alloc(), &list)
            };
            d.setUUID(&uuid);
            d.setName(&NSString::from_str("Outrein Listen"));
            d.setPrivate(true);
            if mute {
                d.setMuteBehavior(CATapMuteBehavior::MutedWhenTapped);
            }
            d
        };
        let mut id: AudioObjectID = kAudioObjectUnknown;
        // SAFETY: a live description and room for one id.
        let status = unsafe { create(Retained::as_ptr(&description), &mut id) };
        if status != 0 || id == kAudioObjectUnknown {
            return Err(status_text("macOS wouldn't share that app's sound", status));
        }
        let tap = TapId(id, destroy);
        let format: AudioStreamBasicDescription =
            value_format(id, kAudioTapPropertyFormat, kAudioObjectPropertyScopeGlobal)
                .ok_or("could not read the call's sound format")?;

        let output_uid =
            text(output, kAudioDevicePropertyDeviceUID).ok_or("the speakers have no name")?;
        let string = |s: &str| object(NSString::from_str(s));
        let yes = |b: bool| object(NSNumber::new_bool(b));
        let speakers = dictionary(&[(kAudioSubDeviceUIDKey, string(&output_uid))]);
        let tapped = dictionary(&[
            (kAudioSubTapUIDKey, string(&uuid.UUIDString().to_string())),
            (kAudioSubTapDriftCompensationKey, yes(true)),
        ]);
        let device_uid = NSUUID::new().UUIDString().to_string();
        let combined = dictionary(&[
            (kAudioAggregateDeviceNameKey, string("Outrein Listen")),
            (kAudioAggregateDeviceUIDKey, string(&device_uid)),
            (kAudioAggregateDeviceMainSubDeviceKey, string(&output_uid)),
            // Private: it never shows up in the person's sound settings.
            (kAudioAggregateDeviceIsPrivateKey, yes(true)),
            (kAudioAggregateDeviceIsStackedKey, yes(false)),
            (kAudioAggregateDeviceTapAutoStartKey, yes(true)),
            (
                kAudioAggregateDeviceSubDeviceListKey,
                object(NSArray::from_retained_slice(&[speakers])),
            ),
            (
                kAudioAggregateDeviceTapListKey,
                object(NSArray::from_retained_slice(&[tapped])),
            ),
        ]);
        let mut device: AudioObjectID = kAudioObjectUnknown;
        // SAFETY: NSDictionary and CFDictionary are the same object, and the
        // keys and values are the types Core Audio documents.
        let status = unsafe {
            let cf = &*Retained::as_ptr(&combined).cast::<CFDictionary>();
            AudioHardwareCreateAggregateDevice(cf, NonNull::from(&mut device))
        };
        if status != 0 || device == kAudioObjectUnknown {
            return Err(status_text("could not listen to the call", status));
        }
        let device = Combined(device);
        let reader = Reader::start(device.0, format, Who::Them, send)?;
        Ok(Self {
            reader,
            _device: device,
            _tap: tap,
            programs,
            output,
        })
    }
}

fn value_format(
    id: AudioObjectID,
    selector: u32,
    scope: u32,
) -> Option<AudioStreamBasicDescription> {
    #[derive(Clone, Copy)]
    #[repr(transparent)]
    struct Format(AudioStreamBasicDescription);
    impl Default for Format {
        fn default() -> Self {
            // SAFETY: a C struct of numbers, for which zeros are valid.
            unsafe { std::mem::zeroed() }
        }
    }
    value::<Format>(id, selector, scope).map(|f| f.0)
}

fn microphone(device: AudioObjectID, send: Send) -> Result<Reader, String> {
    let format = value_format(
        device,
        kAudioDevicePropertyStreamFormat,
        kAudioObjectPropertyScopeInput,
    )
    .ok_or("could not read the microphone's sound format")?;
    Reader::start(device, format, Who::You, send)
}

fn all_microphones() -> Vec<(AudioObjectID, String)> {
    objects(kAudioHardwarePropertyDevices)
        .into_iter()
        .filter(|id| {
            value_format(
                *id,
                kAudioDevicePropertyStreamFormat,
                kAudioObjectPropertyScopeInput,
            )
            .is_some()
        })
        .map(|id| (id, device_name(id)))
        .collect()
}

pub fn microphones() -> Vec<Microphone> {
    let usual = default_device(kAudioHardwarePropertyDefaultInputDevice);
    all_microphones()
        .into_iter()
        .map(|(id, name)| Microphone {
            name,
            usual: Some(id) == usual,
        })
        .collect()
}

/// The microphone to use: the Mac's own choice, or the one whose name was
/// asked for. Call apps often use another one than the Mac does.
fn find_microphone(wanted: Option<&str>) -> Result<AudioObjectID, String> {
    let Some(wanted) = wanted else {
        return default_device(kAudioHardwarePropertyDefaultInputDevice)
            .ok_or_else(|| "none found".into());
    };
    let all = all_microphones();
    let lower = wanted.to_lowercase();
    all.iter()
        .find(|(_, name)| name.to_lowercase().contains(&lower))
        .map(|(id, _)| *id)
        .ok_or_else(|| {
            let names: Vec<&str> = all.iter().map(|(_, n)| n.as_str()).collect();
            format!("no `{wanted}` here, only {}", names.join(", "))
        })
}

fn device_name(device: AudioObjectID) -> String {
    text(device, kAudioObjectPropertyName).unwrap_or_else(|| "a sound device".into())
}

/// Listening, on its own thread, until dropped.
pub struct Capture {
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Capture {
    /// Asks it to stop without waiting.
    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = &self.thread {
            t.thread().unpark();
        }
    }

    pub fn stopped(&self) -> bool {
        self.thread.as_ref().is_none_or(|t| t.is_finished())
    }
}

impl Drop for Capture {
    /// Waits for the devices to be let go, but not for long: while a macOS
    /// permission question is on screen, Core Audio doesn't return.
    fn drop(&mut self) {
        self.stop();
        let began = Instant::now();
        while !self.stopped() && began.elapsed() < Duration::from_secs(2) {
            std::thread::sleep(Duration::from_millis(20));
        }
        if self.stopped()
            && let Some(t) = self.thread.take()
        {
            let _ = t.join();
        }
    }
}

pub fn listen(target: Target, mic: Mic, send: Send) -> Result<Capture, String> {
    if let Some(p) = problem() {
        return Err(p);
    }
    on_thread(move |stop| watch(&target, &mic, &send, stop))
}

fn on_thread(
    work: impl FnOnce(&AtomicBool) + std::marker::Send + 'static,
) -> Result<Capture, String> {
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    let thread = std::thread::Builder::new()
        .name("listen".into())
        .spawn(move || work(&flag))
        .map_err(|e| e.to_string())?;
    Ok(Capture {
        stop,
        thread: Some(thread),
    })
}

/// Says each thing once, however often it is found again.
struct Notes {
    send: Send,
    last: Option<String>,
}

impl Notes {
    fn new(send: &Send) -> Self {
        Self {
            send: send.clone(),
            last: None,
        }
    }

    fn say(&mut self, note: String) {
        if self.last.as_ref() != Some(&note) {
            (self.send)(Heard::Note(note.clone()));
            self.last = Some(note);
        }
    }
}

/// The person's own microphone, followed when they plug in another one.
struct You {
    now: Option<(AudioObjectID, Reader)>,
    about: Notes,
}

impl You {
    fn new(send: &Send) -> Self {
        Self {
            now: None,
            about: Notes::new(send),
        }
    }

    fn look(&mut self, wanted: Option<&str>, send: &Send) {
        match find_microphone(wanted) {
            Ok(id) if self.now.as_ref().map(|(now, _)| *now) == Some(id) => {}
            Ok(id) => {
                drop(self.now.take());
                match microphone(id, send.clone()) {
                    Ok(r) => {
                        self.about.say(format!("Microphone: {}.", device_name(id)));
                        self.now = Some((id, r));
                    }
                    Err(e) => self.about.say(format!("Microphone: {e}.")),
                }
            }
            Err(e) => {
                self.now = None;
                self.about.say(format!("Microphone: {e}."));
            }
        }
        if self.now.as_ref().is_some_and(|(_, r)| r.only_zeros()) {
            send(Heard::Silent(Who::You));
            self.now = None;
        }
    }
}

/// Only the microphone, for dictation. Nothing the Mac plays is touched, so
/// macOS doesn't ask about recording other apps.
pub fn listen_to_you(send: Send) -> Result<Capture, String> {
    on_thread(move |stop| {
        let mut you = You::new(&send);
        while !stop.load(Ordering::Relaxed) {
            you.look(None, &send);
            std::thread::park_timeout(LOOK_AGAIN);
        }
    })
}

fn watch(target: &Target, mic: &Mic, send: &Send, stop: &AtomicBool) {
    let mut you = You::new(send);
    let mut them: Option<AppSound> = None;
    let mut about_app = Notes::new(send);
    let mut chosen: Option<Target> = None;
    let mut call = CallEnd::default();
    while !stop.load(Ordering::Relaxed) {
        // The microphone first: opened second, it would drag AirPods from
        // music quality down to phone quality under a running tap.
        if let Some(wanted) = mic.wanted() {
            you.look(wanted, send);
        }

        let all = programs();
        if chosen.is_none() {
            chosen = target.settle(&all);
        }
        let mine = std::process::id();
        let now = target.for_now(chosen.as_ref());
        let everything = now.everything();
        let mute = matches!(now, Target::Seat { .. });
        let wanted: Vec<&Program> = if everything {
            all.iter().filter(|p| p.pid == mine).collect()
        } else {
            all.iter()
                .filter(|p| p.pid != mine && now.matches(p))
                .collect()
        };
        let mut ids: Vec<AudioObjectID> = wanted.iter().map(|p| p.id).collect();
        ids.sort_unstable();
        let output = default_device(kAudioHardwarePropertyDefaultOutputDevice);
        let ready = (!ids.is_empty() || everything).then_some(output).flatten();
        let changed = match (&them, ready) {
            (Some(t), Some(out)) => t.programs != ids || t.output != out,
            (None, None) => false,
            _ => true,
        };
        if changed {
            drop(them.take());
            if let Some(out) = ready {
                match AppSound::start(ids, everything, mute, out, send.clone()) {
                    Ok(t) => {
                        about_app.say(format!("Listening to {}.", now.label()));
                        them = Some(t);
                    }
                    Err(e) => about_app.say(format!("The call: {e}.")),
                }
            }
        }
        if ready.is_none() {
            about_app.say(target.waiting());
        }
        if now.playing(&all) && them.as_ref().is_some_and(|t| t.reader.only_zeros()) {
            send(Heard::Silent(Who::Them));
            // Made again, because a permission given now only counts for a new tap.
            them = None;
        }
        if !everything && call.over(&wanted, Instant::now()) {
            send(Heard::Over);
        }
        std::thread::park_timeout(LOOK_AGAIN);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn knows_who_started_a_process() {
        let mut child = std::process::Command::new("/bin/sleep")
            .arg("30")
            .spawn()
            .unwrap();
        let pid = i32::try_from(child.id()).unwrap();
        assert_eq!(super::parent(pid), Some(std::process::id()));
        let _ = child.kill();
        let _ = child.wait();
    }
}
