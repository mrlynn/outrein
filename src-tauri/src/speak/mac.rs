//! AVSpeechSynthesizer for the Mac's own voices and AVAudioPlayer for the
//! natural one, both on the main thread.

use std::cell::RefCell;

use objc2::rc::{Allocated, Retained};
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
    static PLAYER: RefCell<Option<Retained<AnyObject>>> = const { RefCell::new(None) };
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
            let volume: f32 = if super::ducked() { 0.18 } else { 1.0 };
            let _: () = msg_send![&*line, setVolume: volume];
            let _: () = msg_send![&*line, setPostUtteranceDelay: REST];
            let _: () = msg_send![&*speaker, speakUtterance: &*line];
        }
        speaker
    };
    SPEAKER.set(Some(speaker));
    true
}

/// A player for a sound file in memory, or None when it isn't one.
fn player(wav: &[u8]) -> Option<Retained<AnyObject>> {
    // SAFETY: NSData copies the bytes, the player keeps the data, and a null
    // error pointer means the reason isn't wanted.
    unsafe {
        let data: Retained<AnyObject> = msg_send![
            class!(NSData),
            dataWithBytes: wav.as_ptr().cast::<std::ffi::c_void>(),
            length: wav.len()
        ];
        let new: Allocated<AnyObject> = msg_send![class!(AVAudioPlayer), alloc];
        msg_send![new, initWithData: &*data, error: std::ptr::null_mut::<*mut AnyObject>()]
    }
}

/// The Mac's own voice, written to a WAV so a fixed line can start at once.
pub fn render(text: &str, voice: Option<&str>, rate: f32) -> Result<Vec<u8>, String> {
    let dir = std::env::temp_dir();
    let stem = format!("outrein-canned-{}", std::process::id());
    let aiff = dir.join(format!("{stem}.aiff"));
    let wav = dir.join(format!("{stem}.wav"));
    let mut say = std::process::Command::new("say");
    if let Some(id) = voice
        && let Some(name) = voices().into_iter().find(|v| v.id == id).map(|v| v.name)
    {
        say.arg("-v").arg(name);
    }
    // macOS calls 0.5 normal; `say` counts words a minute, about 175 then.
    let words = (rate.clamp(0.3, 0.7) * 350.0).round() as i32;
    say.args(["-r", &words.to_string(), "-o"])
        .arg(&aiff)
        .arg(text);
    let said = say.status().map_err(|e| e.to_string())?;
    if !said.success() {
        return Err("The Mac's voice couldn't make that line.".into());
    }
    let converted = std::process::Command::new("afconvert")
        .args(["-f", "WAVE", "-d", "LEI16"])
        .arg(&aiff)
        .arg(&wav)
        .status()
        .map_err(|e| e.to_string())?;
    let _ = std::fs::remove_file(&aiff);
    if !converted.success() {
        return Err("The Mac couldn't turn that line into sound.".into());
    }
    let bytes = std::fs::read(&wav).map_err(|e| e.to_string())?;
    let _ = std::fs::remove_file(&wav);
    if bytes.starts_with(b"RIFF") {
        Ok(bytes)
    } else {
        Err("The Mac's voice made no sound file.".into())
    }
}

pub fn play(wav: &[u8]) -> bool {
    stop();
    let Some(player) = player(wav) else {
        return false;
    };
    let volume: f32 = if super::ducked() { 0.18 } else { 1.0 };
    // SAFETY: starts playing and says whether it did.
    let began: bool = unsafe {
        let _: () = msg_send![&*player, setVolume: volume];
        msg_send![&*player, play]
    };
    PLAYER.set(Some(player));
    began
}

/// Lower the playing voice, or put it back. 0.18 is quiet enough to hear the room.
pub fn duck(on: bool) {
    let volume: f32 = if on { 0.18 } else { 1.0 };
    PLAYER.with_borrow(|p| {
        if let Some(p) = p {
            // SAFETY: a plain volume, 0 to 1.
            let _: () = unsafe { msg_send![&**p, setVolume: volume] };
        }
    });
}

/// Either voice is making a sound.
pub fn speaking() -> bool {
    let playing = PLAYER.with_borrow(|p| {
        p.as_ref().is_some_and(|p| {
            // SAFETY: a plain yes or no.
            unsafe { msg_send![&**p, isPlaying] }
        })
    });
    playing
        || SPEAKER.with_borrow(|s| {
            s.as_ref().is_some_and(|s| {
                // SAFETY: a plain yes or no.
                unsafe { msg_send![&**s, isSpeaking] }
            })
        })
}

pub fn stop() {
    if let Some(p) = PLAYER.take() {
        // SAFETY: also fine when it has already ended.
        let _: () = unsafe { msg_send![&*p, stop] };
    }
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

    /// A tenth of a second of silence. Whether it plays depends on the Mac
    /// having a sound output, which one that runs tests may not.
    #[test]
    fn plays_a_sound_file_and_refuses_anything_else() {
        let mut wav = b"RIFF\xa4\x0c\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0".to_vec();
        wav.extend(16_000u32.to_le_bytes());
        wav.extend(32_000u32.to_le_bytes());
        wav.extend(b"\x02\0\x10\0data\x80\x0c\0\0");
        wav.resize(wav.len() + 3200, 0);
        assert!(super::player(&wav).is_some());
        assert!(super::player(b"no sound").is_none());
        super::play(&wav);
        super::stop();
        assert!(!super::speaking());
    }
}
