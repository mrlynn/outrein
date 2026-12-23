//! Hearing a call on a Mac: the call app's own sound through a Core Audio
//! process tap, and the microphone next to it. Two separate streams, so who
//! is "You" and who is "Them" never has to be guessed.
//!
//! The tap calls arrived in macOS 14.4 and Outrein starts on 13, so they are
//! looked up when needed; linking them would stop the app opening at all.

use std::ffi::{CStr, c_void};
use std::ptr::NonNull;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::{Duration, Instant};

use block2::RcBlock;
use dispatch2::{DispatchQueue, DispatchRetained};
use objc2::AnyThread;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_core_audio::*;
use objc2_core_audio_types::{
    AudioBufferList, AudioStreamBasicDescription, AudioTimeStamp, kAudioFormatFlagIsFloat,
    kAudioFormatFlagIsNonInterleaved, kAudioFormatLinearPCM,
};
use objc2_core_foundation::CFDictionary;
use objc2_foundation::{NSArray, NSDictionary, NSNumber, NSString, NSUUID};

use super::sound::mono;
use super::{Heard, Program, Sound, Target, Who};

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

fn process_objects() -> Vec<AudioObjectID> {
    let mut address = address(
        kAudioHardwarePropertyProcessObjectList,
        kAudioObjectPropertyScopeGlobal,
    );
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
    process_objects()
        .into_iter()
        .map(|id| Program {
            id,
            pid: value::<i32>(
                id,
                kAudioProcessPropertyPID,
                kAudioObjectPropertyScopeGlobal,
            )
            .and_then(|p| u32::try_from(p).ok())
            .unwrap_or(0),
            bundle: text(id, kAudioProcessPropertyBundleID).unwrap_or_default(),
            hears: flag(id, kAudioProcessPropertyIsRunningInput),
            plays: flag(id, kAudioProcessPropertyIsRunningOutput),
        })
        .collect()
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

// ---- What runs while listening ----

struct Meter {
    /// Milliseconds since the start when sound last arrived with anything in it.
    began: Instant,
    any: AtomicBool,
    chunks: AtomicU32,
}

impl Meter {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            began: Instant::now(),
            any: AtomicBool::new(false),
            chunks: AtomicU32::new(0),
        })
    }

    fn only_zeros(&self) -> bool {
        !self.any.load(Ordering::Relaxed) && self.began.elapsed() > SUSPICIOUS
    }
}

/// A device being read. Stops when dropped.
struct Reader {
    device: AudioObjectID,
    proc_id: AudioDeviceIOProcID,
    meter: Arc<Meter>,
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
        let meter = Meter::new();
        let seen = meter.clone();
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
                seen.chunks.fetch_add(1, Ordering::Relaxed);
                if samples.iter().any(|s| *s != 0.0) {
                    seen.any.store(true, Ordering::Relaxed);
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
        let reader = Self {
            device,
            proc_id,
            meter,
            _queue: queue,
        };
        // macOS asks for permission here, the first time.
        // SAFETY: the id was made for this device just above.
        let status = unsafe { AudioDeviceStart(device, proc_id) };
        if status != 0 {
            return Err(status_text("could not start listening", status));
        }
        Ok(reader)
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

fn device_name(device: AudioObjectID) -> String {
    text(device, kAudioObjectPropertyName).unwrap_or_else(|| "a sound device".into())
}

/// Listening, on its own thread, until dropped.
pub struct Capture {
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Drop for Capture {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            t.thread().unpark();
            let _ = t.join();
        }
    }
}

pub fn listen(target: Target, mic: bool, send: Send) -> Result<Capture, String> {
    if let Some(p) = problem() {
        return Err(p);
    }
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    let thread = std::thread::Builder::new()
        .name("listen".into())
        .spawn(move || watch(&target, mic, &send, &flag))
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
    fn say(&mut self, note: String) {
        if self.last.as_ref() != Some(&note) {
            (self.send)(Heard::Note(note.clone()));
            self.last = Some(note);
        }
    }
}

fn watch(target: &Target, mic: bool, send: &Send, stop: &AtomicBool) {
    let mut you: Option<(AudioObjectID, Reader)> = None;
    let mut them: Option<AppSound> = None;
    let notes = || Notes {
        send: send.clone(),
        last: None,
    };
    let (mut about_mic, mut about_app) = (notes(), notes());
    let mut chosen: Option<Target> = None;
    while !stop.load(Ordering::Relaxed) {
        // The microphone first: opened second, it would drag AirPods from
        // music quality down to phone quality under a running tap.
        if mic {
            let device = default_device(kAudioHardwarePropertyDefaultInputDevice);
            if you.as_ref().map(|(id, _)| *id) != device {
                drop(you.take());
                match device {
                    None => about_mic.say("There is no microphone.".into()),
                    Some(id) => match microphone(id, send.clone()) {
                        Ok(r) => {
                            about_mic.say(format!("Microphone: {}.", device_name(id)));
                            you = Some((id, r));
                        }
                        Err(e) => about_mic.say(format!("Microphone: {e}.")),
                    },
                }
            }
            if you.as_ref().is_some_and(|(_, r)| r.meter.only_zeros()) {
                about_mic.say(
                    "The microphone gives only silence. If it isn't muted, allow this terminal in System Settings › Privacy & Security › Microphone.".into(),
                );
                you = None;
            }
        }

        let all = programs();
        if chosen.is_none() {
            chosen = target.settle(&all);
        }
        let mine = std::process::id();
        let wanted: Vec<&Program> = match &chosen {
            Some(t) if t.everything() => all.iter().filter(|p| p.pid == mine).collect(),
            Some(t) => all
                .iter()
                .filter(|p| p.pid != mine && t.matches(p))
                .collect(),
            None => Vec::new(),
        };
        let mut ids: Vec<AudioObjectID> = wanted.iter().map(|p| p.id).collect();
        ids.sort_unstable();
        let everything = chosen.as_ref().is_some_and(Target::everything);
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
                match AppSound::start(ids, everything, out, send.clone()) {
                    Ok(t) => {
                        let name = chosen.as_ref().map(Target::label).unwrap_or_default();
                        about_app.say(format!("Listening to {name}."));
                        them = Some(t);
                    }
                    Err(e) => about_app.say(format!("The call: {e}.")),
                }
            }
        }
        if ready.is_none() {
            about_app.say(target.waiting());
        }
        let playing = everything || wanted.iter().any(|p| p.plays);
        if playing && them.as_ref().is_some_and(|t| t.reader.meter.only_zeros()) {
            about_app.say(
                "The app is playing but only silence arrives. If somebody is talking, allow this terminal in System Settings › Privacy & Security › Screen & System Audio Recording.".into(),
            );
            // Made again, because a permission given now only counts for a new tap.
            them = None;
        }
        std::thread::park_timeout(LOOK_AGAIN);
    }
}
