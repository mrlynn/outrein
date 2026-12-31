//! An iPhone's microphone, its own speech recognition, and its sound.
//! Everything here but `may_listen` runs on the main thread, where the phone
//! also hands over what it heard.

use std::cell::RefCell;
use std::ptr::NonNull;
use std::time::Instant;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Bool, ProtocolObject};
use objc2::{AnyThread, class, msg_send};
use objc2_avf_audio::{
    AVAudioEngine, AVAudioEngineConfigurationChangeNotification, AVAudioPCMBuffer, AVAudioPlayer,
    AVAudioSession, AVAudioSessionCategoryOptions, AVAudioSessionCategoryPlayback,
    AVAudioSessionCategoryRecord, AVAudioSessionInterruptionNotification,
    AVAudioSessionModeDefault, AVAudioSessionModeSpokenAudio, AVAudioSessionSetActiveOptions,
    AVAudioTime, AVSpeechBoundary, AVSpeechSynthesisVoice, AVSpeechSynthesisVoiceQuality,
    AVSpeechSynthesizer, AVSpeechUtterance,
};
use objc2_foundation::{
    NSArray, NSData, NSError, NSNotification, NSNotificationCenter, NSObjectProtocol,
    NSOperationQueue, NSString,
};
use objc2_speech::{
    SFSpeechAudioBufferRecognitionRequest, SFSpeechRecognitionResult, SFSpeechRecognitionTask,
    SFSpeechRecognitionTaskHint, SFSpeechRecognizer, SFSpeechRecognizerAuthorizationStatus,
};
use tauri::AppHandle;
use tokio::sync::oneshot;

use super::{Heard, Page, tell};

pub const CAN: bool = true;

/// The screens offer the phone's settings for these.
const NO_MIC: &str =
    "settings:Outrein may not use the microphone. You can change that in this phone’s settings.";
const NO_SPEECH: &str =
    "settings:Outrein may not write down speech. You can change that in this phone’s settings.";
const NOT_HERE: &str = "This phone can’t write down speech by itself yet. Turn on Dictation in its settings, under General and Keyboard, and give it a few minutes on Wi-Fi.";
const NO_SOUND: &str = "No microphone is free right now. Try again in a moment.";
const STOPPED: &str = "The phone stopped listening. What you said is kept.";

const NOTHING: &str = "I didn’t hear anything. Tap the microphone to try again.";

/// Words it would otherwise spell its own way. The same for everyone.
const WORDS: [&str; 10] = [
    "Outrein",
    "Pip",
    "Ollama",
    "Qwen",
    "Gemma",
    "GitHub",
    "TypeScript",
    "pull request",
    "repo",
    "Markdown",
];

struct Ear {
    engine: Retained<AVAudioEngine>,
    request: Retained<SFSpeechAudioBufferRecognitionRequest>,
    task: Option<Retained<SFSpeechRecognitionTask>>,
    /// Lives as long as its task.
    _recognizer: Retained<SFSpeechRecognizer>,
    watching: Vec<Retained<ProtocolObject<dyn NSObjectProtocol>>>,
    page: Page,
    last: Instant,
    /// The person is done, and waits for the last words.
    done: Option<oneshot::Sender<()>>,
    finishing: bool,
}

thread_local! {
    static EAR: RefCell<Option<Ear>> = const { RefCell::new(None) };
    static SPEAKER: RefCell<Option<Retained<AVSpeechSynthesizer>>> = const { RefCell::new(None) };
    static PLAYER: RefCell<Option<Retained<AVAudioPlayer>>> = const { RefCell::new(None) };
}

/// Asks for the microphone and for writing down speech, once each.
pub async fn may_listen() -> Result<(), String> {
    let mic = {
        let (tx, rx) = oneshot::channel();
        let tx = RefCell::new(Some(tx));
        let answer = RcBlock::new(move |yes: Bool| {
            if let Some(tx) = tx.borrow_mut().take() {
                let _ = tx.send(yes.as_bool());
            }
        });
        // SAFETY: the phone keeps the block until it has called it, once.
        #[allow(deprecated, reason = "its successor needs iOS 17")]
        unsafe {
            AVAudioSession::sharedInstance().requestRecordPermission(&answer);
        }
        rx
    };
    if !mic.await.unwrap_or(false) {
        return Err(NO_MIC.into());
    }
    let speech = {
        let (tx, rx) = oneshot::channel();
        let tx = RefCell::new(Some(tx));
        let answer = RcBlock::new(move |is: SFSpeechRecognizerAuthorizationStatus| {
            if let Some(tx) = tx.borrow_mut().take() {
                let _ = tx.send(is == SFSpeechRecognizerAuthorizationStatus::Authorized);
            }
        });
        // SAFETY: as above.
        unsafe { SFSpeechRecognizer::requestAuthorization(&answer) };
        rx
    };
    match speech.await.unwrap_or(false) {
        true => Ok(()),
        false => Err(NO_SPEECH.into()),
    }
}

/// Keeps the screen on, since nobody touches it while they talk.
fn stay_lit(on: bool) {
    // SAFETY: the app's one UIApplication, on the main thread.
    unsafe {
        let app: Option<Retained<AnyObject>> = msg_send![class!(UIApplication), sharedApplication];
        if let Some(app) = app {
            let _: () = msg_send![&*app, setIdleTimerDisabled: on];
        }
    }
}

/// How loud a piece of sound is, from 0 for a quiet room to 1 for a clear voice.
fn level(sound: &AVAudioPCMBuffer) -> f32 {
    // SAFETY: the first channel holds `frameLength` samples, a stride of 1
    // apart in the microphone's own format.
    let samples = unsafe {
        let channels = sound.floatChannelData();
        let count = sound.frameLength() as usize;
        if channels.is_null() || count == 0 {
            return 0.0;
        }
        std::slice::from_raw_parts((*channels).as_ptr(), count)
    };
    let mean = samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32;
    let db = 10.0 * mean.max(1e-10).log10();
    ((db + 50.0) / 35.0).clamp(0.0, 1.0)
}

pub fn listen(app: AppHandle) -> Result<(), String> {
    close();
    let fail = |why: &str| {
        close();
        Err(why.to_string())
    };
    // SAFETY: plain objects used the documented way, on the main thread.
    unsafe {
        let recognizer = SFSpeechRecognizer::init(SFSpeechRecognizer::alloc());
        let Some(recognizer) = recognizer.filter(|r| r.supportsOnDeviceRecognition()) else {
            return Err(NOT_HERE.into());
        };
        let session = AVAudioSession::sharedInstance();
        let (Some(record), Some(mode)) = (AVAudioSessionCategoryRecord, AVAudioSessionModeDefault)
        else {
            return Err(NO_SOUND.into());
        };
        let options = AVAudioSessionCategoryOptions::AllowBluetoothHFP;
        if session
            .setCategory_mode_options_error(record, mode, options)
            .and_then(|()| session.setActive_error(true))
            .is_err()
        {
            return fail(NO_SOUND);
        }
        let engine = AVAudioEngine::new();
        let mic = engine.inputNode();
        let format = mic.outputFormatForBus(0);
        // Without a microphone, listening to it would end the app.
        if format.sampleRate() <= 0.0 || format.channelCount() == 0 {
            return fail(NO_SOUND);
        }
        let request = SFSpeechAudioBufferRecognitionRequest::new();
        request.setRequiresOnDeviceRecognition(true);
        request.setShouldReportPartialResults(true);
        request.setAddsPunctuation(true);
        request.setTaskHint(SFSpeechRecognitionTaskHint::Dictation);
        let words: Vec<_> = WORDS.iter().map(|w| NSString::from_str(w)).collect();
        request.setContextualStrings(&NSArray::from_retained_slice(&words));

        let (to, takes) = (app.clone(), request.clone());
        let tap = RcBlock::new(
            move |sound: NonNull<AVAudioPCMBuffer>, _: NonNull<AVAudioTime>| {
                let sound = sound.as_ref();
                takes.appendAudioPCMBuffer(sound);
                tell(
                    &to,
                    Heard::Level {
                        level: level(sound),
                    },
                );
            },
        );
        mic.installTapOnBus_bufferSize_format_block(0, 2048, None, RcBlock::as_ptr(&tap));
        engine.prepare();
        if engine.startAndReturnError().is_err() {
            mic.removeTapOnBus(0);
            return fail(NO_SOUND);
        }
        EAR.set(Some(Ear {
            engine: engine.clone(),
            request: request.clone(),
            task: None,
            _recognizer: recognizer.clone(),
            watching: watch(&app, &engine),
            page: Page::default(),
            last: Instant::now(),
            done: None,
            finishing: false,
        }));
        let to = app.clone();
        let mine = request.clone();
        let result = RcBlock::new(
            move |result: *mut SFSpeechRecognitionResult, error: *mut NSError| {
                heard(&to, &mine, result.as_ref(), !error.is_null());
            },
        );
        let task = recognizer.recognitionTaskWithRequest_resultHandler(&request, &result);
        EAR.with_borrow_mut(|ear| {
            if let Some(ear) = ear {
                ear.task = Some(task);
            }
        });
        stay_lit(true);
    }
    Ok(())
}

/// A call, an alarm or another app took the microphone, or it was unplugged.
fn watch(
    app: &AppHandle,
    engine: &AVAudioEngine,
) -> Vec<Retained<ProtocolObject<dyn NSObjectProtocol>>> {
    let on = |app: AppHandle, always: bool| {
        RcBlock::new(move |_: NonNull<NSNotification>| {
            // Told while this file is busy with it, it is already ending.
            let over = EAR.with(|ear| {
                let ear = ear.try_borrow().ok();
                ear.as_deref()
                    .and_then(Option::as_ref)
                    .filter(|e| !e.finishing)
                    // SAFETY: a plain yes or no.
                    .is_some_and(|e| always || !unsafe { e.engine.isRunning() })
            });
            if over {
                tell(&app, Heard::Over { why: None });
            }
        })
    };
    // Headphones that come and go may leave it running.
    let (changed, taken) = (on(app.clone(), false), on(app.clone(), true));
    // SAFETY: both names exist on every iOS this runs on. The blocks run on
    // the main queue, and `close` takes them away.
    unsafe {
        let center = NSNotificationCenter::defaultCenter();
        let main = NSOperationQueue::mainQueue();
        let mut all = vec![center.addObserverForName_object_queue_usingBlock(
            Some(AVAudioEngineConfigurationChangeNotification),
            Some(engine),
            Some(&main),
            &changed,
        )];
        if let Some(name) = AVAudioSessionInterruptionNotification {
            all.push(center.addObserverForName_object_queue_usingBlock(
                Some(name),
                None,
                Some(&main),
                &taken,
            ));
        }
        all
    }
}

fn heard(
    app: &AppHandle,
    request: &SFSpeechAudioBufferRecognitionRequest,
    result: Option<&SFSpeechRecognitionResult>,
    failed: bool,
) {
    let news = EAR.with_borrow_mut(|ear| {
        // One that was closed may still have something to say.
        let ear = ear
            .as_mut()
            .filter(|e| std::ptr::eq(&*e.request, request))?;
        let mut over = failed;
        let mut news = None;
        if let Some(result) = result {
            // SAFETY: plain properties of a result that is still here.
            let (text, last) = unsafe {
                (
                    result.bestTranscription().formattedString().to_string(),
                    result.isFinal(),
                )
            };
            ear.page.hear(&text, ear.last.elapsed());
            ear.last = Instant::now();
            over |= last;
            let text = ear.page.all();
            news = (!text.is_empty()).then_some(Heard::Words { text });
        }
        if over {
            match ear.done.take() {
                Some(done) => drop(done.send(())),
                // It gave up by itself, for instance after a long silence.
                None if !ear.finishing => {
                    let why = match ear.page.all().is_empty() {
                        true => Some(NOTHING.to_string()),
                        false => failed.then(|| STOPPED.to_string()),
                    };
                    news = Some(Heard::Over { why });
                }
                None => {}
            }
        }
        news
    });
    if let Some(news) = news {
        tell(app, news);
    }
}

fn silence(ear: &Ear) {
    // SAFETY: also fine when the engine has stopped already.
    unsafe {
        ear.engine.stop();
        ear.engine.inputNode().removeTapOnBus(0);
        ear.request.endAudio();
    }
}

/// Closes the microphone. What comes back says when the last words are in.
pub fn finish() -> Option<oneshot::Receiver<()>> {
    EAR.with_borrow_mut(|ear| {
        let ear = ear.as_mut().filter(|e| !e.finishing)?;
        ear.finishing = true;
        let (tx, rx) = oneshot::channel();
        ear.done = Some(tx);
        silence(ear);
        Some(rx)
    })
}

/// Ends it, and gives back what was said.
pub fn close() -> String {
    let Some(ear) = EAR.take() else {
        return String::new();
    };
    if !ear.finishing {
        silence(&ear);
    }
    // SAFETY: observers this file added, and a task of ours.
    unsafe {
        let center = NSNotificationCenter::defaultCenter();
        for w in &ear.watching {
            center.removeObserver(w.as_ref());
        }
        if let Some(task) = &ear.task {
            task.cancel();
        }
    }
    rest();
    ear.page.all()
}

/// Lets other apps go on with their sound, and the screen go dark.
pub fn rest() {
    stay_lit(false);
    // SAFETY: refused while something still plays, which is fine.
    let _ = unsafe {
        AVAudioSession::sharedInstance().setActive_withOptions_error(
            false,
            AVAudioSessionSetActiveOptions::NotifyOthersOnDeactivation,
        )
    };
}

/// Heard also with the ring switch on silent, since somebody asked for it.
fn aloud() -> Result<(), String> {
    hush();
    // SAFETY: plain calls on the app's one session.
    let ready = unsafe {
        let session = AVAudioSession::sharedInstance();
        match (
            AVAudioSessionCategoryPlayback,
            AVAudioSessionModeSpokenAudio,
        ) {
            (Some(play), Some(mode)) => session
                .setCategory_mode_options_error(
                    play,
                    mode,
                    AVAudioSessionCategoryOptions::DuckOthers,
                )
                .and_then(|()| session.setActive_error(true))
                .is_ok(),
            _ => false,
        }
    };
    if !ready {
        return Err("The phone’s sound is in use. Try again in a moment.".into());
    }
    stay_lit(true);
    Ok(())
}

pub fn play(wav: &[u8]) -> Result<(), String> {
    aloud()?;
    let data = NSData::with_bytes(wav);
    // SAFETY: the player keeps the data.
    let began = unsafe {
        let player = AVAudioPlayer::initWithData_error(AVAudioPlayer::alloc(), &data);
        player.ok().filter(|p| p.play())
    };
    let player = began.ok_or("This phone couldn’t play that.")?;
    PLAYER.set(Some(player));
    Ok(())
}

/// The best voice for a language: one the person downloaded before the usual
/// one, and their own country's before another.
fn voice(language: &str) -> Option<Retained<AVSpeechSynthesisVoice>> {
    let base = |l: &str| {
        l.split(['-', '_'])
            .next()
            .unwrap_or_default()
            .to_lowercase()
    };
    // SAFETY: plain properties of the voices on this phone.
    unsafe {
        let better = AVSpeechSynthesisVoice::speechVoices()
            .iter()
            .filter(|v| v.quality().0 > AVSpeechSynthesisVoiceQuality::Default.0)
            .filter(|v| base(&v.language().to_string()) == base(language))
            .max_by_key(|v| {
                let near = v.language().to_string().eq_ignore_ascii_case(language);
                (v.quality().0, near)
            });
        better.or_else(|| {
            AVSpeechSynthesisVoice::voiceWithLanguage(Some(&NSString::from_str(language)))
        })
    }
}

pub fn speak(text: &str, language: &str) -> Result<(), String> {
    aloud()?;
    // SAFETY: the speaker keeps the words it is given.
    let speaker = unsafe {
        let words = AVSpeechUtterance::speechUtteranceWithString(&NSString::from_str(text));
        if let Some(voice) = voice(language) {
            words.setVoice(Some(&voice));
        }
        let speaker = AVSpeechSynthesizer::new();
        speaker.speakUtterance(&words);
        speaker
    };
    SPEAKER.set(Some(speaker));
    Ok(())
}

pub fn speaking() -> bool {
    // SAFETY: plain yes or no.
    PLAYER.with_borrow(|p| p.as_ref().is_some_and(|p| unsafe { p.isPlaying() }))
        || SPEAKER.with_borrow(|s| s.as_ref().is_some_and(|s| unsafe { s.isSpeaking() }))
}

pub fn hush() {
    // SAFETY: also fine when they have ended already.
    unsafe {
        if let Some(p) = PLAYER.take() {
            p.stop();
        }
        if let Some(s) = SPEAKER.take() {
            s.stopSpeakingAtBoundary(AVSpeechBoundary::Immediate);
        }
    }
}
