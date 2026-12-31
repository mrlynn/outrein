//! The microphone with macOS voice processing, so Talk with Pip can keep
//! listening while he speaks. The existing Core Audio tap in `macos.rs` hears
//! the raw device and would write Pip's own voice down; this path is a
//! different capture, used only for a conversation that asked for cut-in.
//!
//! Capture only: the engine is started with a tap and no connection to the
//! speakers, so the processed microphone is never played back.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{class, msg_send};

use super::sound::mono;
use super::{Heard, Sound, Who};

#[link(name = "AVFoundation", kind = "framework")]
unsafe extern "C" {}

type Send = Arc<dyn Fn(Heard) + std::marker::Send + Sync>;

/// Listening, until dropped.
pub struct Capture {
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Capture {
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
    fn drop(&mut self) {
        self.stop();
        let began = std::time::Instant::now();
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

/// Whether this Mac can open the microphone with voice processing.
pub fn available() -> bool {
    engine_with_voice_processing().is_some()
}

/// The person's microphone, echo cancelled. Fails when voice processing
/// cannot start, so the caller can fall back to the ordinary capture.
pub fn listen_to_you(send: Send) -> Result<Capture, String> {
    if !available() {
        return Err("Voice processing isn't available on this Mac.".into());
    }
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    let thread = std::thread::Builder::new()
        .name("talk-echo".into())
        .spawn(move || run(send, &flag))
        .map_err(|e| e.to_string())?;
    Ok(Capture {
        stop,
        thread: Some(thread),
    })
}

fn run(send: Send, stop: &AtomicBool) {
    let Some((engine, input)) = engine_with_voice_processing() else {
        send(Heard::Note(
            "Voice processing isn't available on this Mac.".into(),
        ));
        return;
    };
    let heard = send.clone();
    let block = RcBlock::new(move |buf: *mut AnyObject, _when: *mut AnyObject| {
        if buf.is_null() {
            return;
        }
        // SAFETY: the tap keeps the buffer alive for this call.
        let samples = unsafe { tap_mono(buf) };
        if samples.is_empty() {
            return;
        }
        let rate = unsafe { tap_rate(buf) };
        heard(Heard::Sound(Sound {
            who: Who::You,
            rate,
            samples,
            at: Some(std::time::Instant::now()),
        }));
    });
    // SAFETY: the engine, the tap and the block stay alive until stop.
    unsafe {
        let _: () = msg_send![
            &*input,
            installTapOnBus: 0usize,
            bufferSize: 1024u32,
            format: std::ptr::null::<AnyObject>(),
            block: &*block
        ];
        let started: bool =
            msg_send![&*engine, startAndReturnError: std::ptr::null_mut::<*mut AnyObject>()];
        if !started {
            let _: () = msg_send![&*input, removeTapOnBus: 0usize];
            send(Heard::Note(
                "The microphone with echo cancellation didn't start.".into(),
            ));
            return;
        }
    }
    while !stop.load(Ordering::Relaxed) {
        std::thread::park_timeout(Duration::from_millis(200));
    }
    unsafe {
        let _: () = msg_send![&*engine, stop];
        let _: () = msg_send![&*input, removeTapOnBus: 0usize];
    }
}

fn engine_with_voice_processing() -> Option<(Retained<AnyObject>, Retained<AnyObject>)> {
    unsafe {
        let engine: Retained<AnyObject> = msg_send![class!(AVAudioEngine), new];
        let input: Retained<AnyObject> = msg_send![&*engine, inputNode];
        let mut err: *mut AnyObject = std::ptr::null_mut();
        let ok: bool = msg_send![&*input, setVoiceProcessingEnabled: true, error: &mut err];
        if !ok {
            return None;
        }
        let on: bool = msg_send![&*input, isVoiceProcessingEnabled];
        on.then_some((engine, input))
    }
}

/// Channel 0 of a processed buffer: after voice processing that is the
/// cancelled microphone. Other channels are reference or unused.
unsafe fn tap_mono(buf: *mut AnyObject) -> Vec<f32> {
    let frames: u32 = unsafe { msg_send![buf, frameLength] };
    if frames == 0 {
        return Vec::new();
    }
    let format: *mut AnyObject = unsafe { msg_send![buf, format] };
    if format.is_null() {
        return Vec::new();
    }
    let channels: u32 = unsafe { msg_send![format, channelCount] };
    let data: *mut *mut f32 = unsafe { msg_send![buf, floatChannelData] };
    if data.is_null() {
        return Vec::new();
    }
    let n = frames as usize;
    if channels <= 1 {
        let ch = unsafe { *data };
        if ch.is_null() {
            return Vec::new();
        }
        return unsafe { std::slice::from_raw_parts(ch, n) }.to_vec();
    }
    // Deinterleaved: take the processed microphone, not an average of the
    // echo reference that voice processing may also expose.
    let ch = unsafe { *data };
    if ch.is_null() {
        return Vec::new();
    }
    let first = unsafe { std::slice::from_raw_parts(ch, n) };
    if channels == 2 {
        // A plain stereo mic without a usable first channel still needs both.
        let second = unsafe { *data.add(1) };
        if !second.is_null() {
            let other = unsafe { std::slice::from_raw_parts(second, n) };
            let mut interleaved = Vec::with_capacity(n * 2);
            for i in 0..n {
                interleaved.push(first[i]);
                interleaved.push(other[i]);
            }
            return mono(&interleaved, 2);
        }
    }
    first.to_vec()
}

unsafe fn tap_rate(buf: *mut AnyObject) -> u32 {
    let format: *mut AnyObject = unsafe { msg_send![buf, format] };
    if format.is_null() {
        return 48_000;
    }
    let rate: f64 = unsafe { msg_send![format, sampleRate] };
    rate.round().max(1.0) as u32
}

#[cfg(test)]
mod tests {
    #[test]
    fn reports_whether_voice_processing_can_start() {
        // Either answer is fine: a Mac without a usable input still has to
        // compile and return, and Talk then falls back.
        let _ = super::available();
    }

    #[test]
    fn starts_and_stops_when_voice_processing_is_there() {
        if !super::available() {
            return;
        }
        let capture = super::listen_to_you(std::sync::Arc::new(|_| {})).expect("echo capture");
        std::thread::sleep(std::time::Duration::from_millis(150));
        capture.stop();
        drop(capture);
    }
}
