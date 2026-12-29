//! AVSpeechSynthesizer, on the main thread.

use std::cell::RefCell;

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{class, msg_send};
use objc2_foundation::{NSArray, NSString};

use super::{Quality, Voice};

#[link(name = "AVFoundation", kind = "framework")]
unsafe extern "C" {}

/// AVSpeechSynthesisVoiceTraitIsNoveltyVoice: bells, bubbles and the like.
const NOVELTY: usize = 1;
/// AVSpeechBoundaryImmediate.
const AT_ONCE: isize = 0;
/// Rest after each line, in seconds.
const REST: f64 = 0.18;

thread_local! {
    static SPEAKER: RefCell<Option<Retained<AnyObject>>> = const { RefCell::new(None) };
}

fn quality(voice: &AnyObject) -> Quality {
    // SAFETY: a voice's plain number property.
    let q: isize = unsafe { msg_send![voice, quality] };
    match q {
        3 => Quality::Premium,
        2 => Quality::Enhanced,
        _ => Quality::Standard,
    }
}

fn all() -> Vec<Retained<AnyObject>> {
    // SAFETY: returns an array of voices.
    let voices: Retained<NSArray<AnyObject>> =
        unsafe { msg_send![class!(AVSpeechSynthesisVoice), speechVoices] };
    voices
        .iter()
        .filter(|v| {
            // SAFETY: `voiceTraits` is a number, and asked for only where it exists.
            unsafe {
                let has: bool = msg_send![&**v, respondsToSelector: objc2::sel!(voiceTraits)];
                let traits: usize = if has { msg_send![&**v, voiceTraits] } else { 0 };
                traits & NOVELTY == 0
            }
        })
        .collect()
}

pub fn voices() -> Vec<Voice> {
    all()
        .iter()
        .map(|v| {
            // SAFETY: three string properties that are never nil.
            let (id, name, language): (Retained<NSString>, Retained<NSString>, Retained<NSString>) = unsafe {
                (
                    msg_send![&**v, identifier],
                    msg_send![&**v, name],
                    msg_send![&**v, language],
                )
            };
            Voice {
                id: id.to_string(),
                name: name.to_string(),
                language: language.to_string(),
                quality: quality(v),
            }
        })
        .collect()
}

/// The voice asked for, if it is still on this Mac. Without one, macOS picks
/// its own for the person's language.
fn find(wanted: Option<&str>) -> Option<Retained<AnyObject>> {
    let id = NSString::from_str(wanted?);
    // SAFETY: takes a string, and returns nil when there is no such voice.
    unsafe { msg_send![class!(AVSpeechSynthesisVoice), voiceWithIdentifier: &*id] }
}

pub fn speak(lines: &[String], voice: Option<&str>, rate: f32) -> bool {
    stop();
    let voice = find(voice);
    // SAFETY: plain objects made here and used the documented way. The
    // speaker keeps the lines it is given.
    let speaker: Retained<AnyObject> = unsafe {
        let speaker: Retained<AnyObject> = msg_send![class!(AVSpeechSynthesizer), new];
        for line in lines {
            let text = NSString::from_str(line);
            let line: Retained<AnyObject> =
                msg_send![class!(AVSpeechUtterance), speechUtteranceWithString: &*text];
            if let Some(v) = &voice {
                let _: () = msg_send![&*line, setVoice: &**v];
            }
            let _: () = msg_send![&*line, setRate: rate];
            let _: () = msg_send![&*line, setPostUtteranceDelay: REST];
            let _: () = msg_send![&*speaker, speakUtterance: &*line];
        }
        speaker
    };
    SPEAKER.set(Some(speaker));
    true
}

pub fn speaking() -> bool {
    SPEAKER.with_borrow(|s| {
        s.as_ref().is_some_and(|s| {
            // SAFETY: a plain yes or no.
            unsafe { msg_send![&**s, isSpeaking] }
        })
    })
}

pub fn stop() {
    if let Some(s) = SPEAKER.take() {
        // SAFETY: also fine when nothing is being said.
        let _: bool = unsafe { msg_send![&*s, stopSpeakingAtBoundary: AT_ONCE] };
    }
}

#[cfg(test)]
mod tests {
    /// Every class and method above exists on this macOS, or this would throw.
    #[test]
    fn lists_the_voices_of_this_mac() {
        for v in super::voices() {
            assert!(!v.id.is_empty() && !v.name.is_empty() && !v.language.is_empty());
        }
        assert!(super::find(Some("no.such.voice")).is_none());
    }

    /// Stopped at once, so nobody running the tests hears it.
    #[test]
    fn starts_and_stops() {
        assert!(super::speak(&["Hello.".into()], None, 0.5));
        super::stop();
        assert!(!super::speaking());
    }
}
