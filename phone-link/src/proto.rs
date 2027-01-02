//! The messages. Add fields with `#[serde(default)]`, so an older app on the
//! other end still understands the rest, and raise [`VERSION`] when it can't.

use serde::{Deserialize, Serialize};

/// The two apps talk only when this is the same on both.
pub const VERSION: u32 = 1;

/// What a Mac can do beyond the first [`VERSION`]. A phone only asks for what
/// the Mac's level holds, since an older Mac hangs up on words it doesn't know.
///
/// 1: [`Request::Keep`]
/// 2: [`Request::Choices`], and [`With`]
/// 3: [`Request::Bring`], and `files` in [`Request::Say`]
/// 4: [`Request::Sound`], and `voices` in [`Choices`]
/// 5: [`Request::Roost`] and [`Request::Ready`], and `roost` in [`Home`]
/// 6: [`Request::Command`], and `ask` in [`Command`]
/// 7: [`Request::Plan`], [`Request::Start`] and [`Request::Halt`]
pub const LEVEL: u32 = 7;

/// The most bytes in one [`Request::Bring`], before base64.
pub const PIECE: usize = 256 * 1024;

/// The largest file a phone may bring.
pub const LARGEST: usize = 32 * 1024 * 1024;

/// The most characters in one [`Request::Sound`].
pub const BREATH: usize = 600;

/// Chats a phone may keep at once.
pub const KEPT: usize = 12;

/// Why something couldn't be said when Pip is still writing in that chat. The
/// phone keeps it and says it next.
pub const BUSY: &str = "busy";

/// Cards of one stage of Roost a phone is sent. The Mac keeps the rest.
pub const CARDS: usize = 60;

/// Entries of a chat a phone is sent. The Mac keeps the rest.
pub const ENTRIES: usize = 80;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "do", rename_all = "camelCase")]
pub enum ToMac {
    /// A phone the Mac knows.
    Hello { version: u32 },
    /// A phone that was just shown an invitation.
    Pair {
        version: u32,
        name: String,
        secret: String,
    },
    /// Answered with [`ToPhone::Done`] of the same number.
    Please { re: u32, what: Request },
}

/// Everything a phone may ask for.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "ask", rename_all = "camelCase")]
pub enum Request {
    /// Follow this chat, or none.
    Open { chat: Option<String> },
    /// Send these chats once, to read when the Mac is out of reach. Answered
    /// with a [`ToPhone::Kept`] for each that is still there.
    Keep { chats: Vec<String> },
    /// Say something. `chat` may be a new id. `id` is the phone's own for the
    /// message, so one that is sent twice is only said once.
    Say {
        chat: String,
        id: String,
        text: String,
        /// Who answers from here on. Absent, it stays as it is, or is up to
        /// the Mac in a new chat.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        with: Option<With>,
        /// What goes with it, by the ids it was brought under.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        files: Vec<String>,
    },
    /// A piece of a photo or file, in order. The first is at 0, and starts it
    /// over. The Mac keeps it for as long as this link lasts, or until it was
    /// said.
    Bring {
        file: String,
        name: String,
        at: usize,
        /// Base64.
        data: String,
    },
    /// Who can answer. Answered with [`ToPhone::Choices`].
    Choices,
    /// These words in one of the Mac's voices, to play on the phone. Answered
    /// with a [`ToPhone::Sound`] of the same id. One of [`Choices::voices`].
    Sound {
        id: String,
        text: String,
        voice: String,
    },
    /// Yes, this once, or no.
    Answer { id: String, yes: bool },
    /// Yes to these files of a review, by path, and no to its others.
    Apply { id: String, files: Vec<String> },
    /// Stop a running job.
    Stop { job: String },
    /// Follow Roost's board, or stop that. Answered with a [`ToPhone::Roost`]
    /// now and whenever it changes.
    Roost { on: bool },
    /// Yes, this once, or no, to the command that Claude Code or Codex asks
    /// about. `id` is its [`Command::ask`].
    Command { id: String, yes: bool },
    /// What starting this assistant on a card would do. Answered with a
    /// [`ToPhone::Plan`]. It starts nothing.
    Plan {
        card: String,
        tool: String,
        job: String,
    },
    /// Yes to the plan with this id, which the Mac wrote and the phone showed.
    /// The phone has no way to say what an assistant is told.
    Start { plan: String },
    /// Stop what Roost started on this card.
    Halt { card: String },
    /// Move a card of Roost from Ideas to Ready, or back. It starts nothing.
    Ready { card: String, ready: bool },
    /// Is the Mac still there?
    Ping,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "is", rename_all = "camelCase")]
pub enum ToPhone {
    /// The code was right. Both screens show the words, and the person says on
    /// the Mac whether they are the same.
    Words {
        words: String,
    },
    /// The phone is known now, or was already.
    Welcome {
        mac: String,
        /// Where to look for it next time.
        #[serde(default)]
        at: Vec<String>,
        /// Relays that reach it from another network. None when the person
        /// hasn't turned that on.
        #[serde(default)]
        relays: Vec<String>,
        /// The Mac's [`LEVEL`].
        #[serde(default)]
        level: u32,
    },
    /// The Mac hangs up after this.
    Refused {
        why: Refusal,
    },
    Home(Home),
    Chat(ChatUpdate),
    /// All of a chat, to keep on the phone.
    Kept(ChatUpdate),
    Choices(Choices),
    /// All of Roost's board, as far as a phone shows it.
    Roost(Roost),
    /// What a start would do.
    Plan(Plan),
    /// A WAV file in base64.
    Sound {
        id: String,
        data: String,
    },
    Done {
        re: u32,
        error: Option<String>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Refusal {
    /// Not paired, or removed.
    Stranger,
    /// The code is wrong, used or too old.
    BadCode,
    /// The person said no on the Mac.
    Declined,
    /// One of the two apps needs an update.
    Version,
}

/// Who answers in a chat.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct With {
    /// An [`Assistant`]'s id, or none for Pip.
    pub assistant: Option<String>,
    /// A [`Model`]'s key, or none for the assistant's own or the one there is.
    pub model: Option<String>,
}

/// Everyone who can answer without costing money.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Choices {
    pub assistants: Vec<Assistant>,
    pub models: Vec<Model>,
    /// The name of the model a new chat gets when nobody picks one.
    pub usual: String,
    /// Natural voices the Mac can read aloud with, the best first.
    #[serde(default)]
    pub voices: Vec<Voice>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Voice {
    pub id: String,
    pub name: String,
    /// Such as `en-US`.
    pub language: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Assistant {
    pub id: String,
    pub name: String,
    /// What it is for, in a few words.
    pub about: String,
    /// Its bird, or else its emoji.
    pub look: Option<String>,
    pub icon: Option<String>,
    /// The name of the model it brings.
    pub model: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Model {
    pub key: String,
    pub name: String,
    /// The server that has it: "Built-in", "Ollama".
    pub on: String,
}

/// The first screen.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Home {
    pub asks: Vec<Ask>,
    pub jobs: Vec<Job>,
    pub chats: Vec<ChatLine>,
    /// What other assistants are up to. Absent from a Mac below level 5.
    #[serde(default)]
    pub roost: Option<Glance>,
}

/// Roost in one line. What waits in Outrein itself is in [`Home::asks`].
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Glance {
    /// The names of the assistants that wait for the person, one for each wait.
    pub waiting: Vec<String>,
    /// The same for those at work.
    pub working: Vec<String>,
    /// Pull requests that need the person.
    pub pulls: usize,
}

/// Roost's board. What may be answered, started or stopped says so, and the Mac
/// says it only to a phone that the person lets do that.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Roost {
    /// `off`, `asking`, `silent` when it didn't answer, or `on`.
    pub github: String,
    /// How many cards each stage has on the Mac.
    pub counts: Counts,
    /// Cards of hidden projects that need the person. They aren't in `cards`.
    pub hidden: usize,
    /// At most [`CARDS`] of each stage, those that need the person first.
    pub cards: Vec<Card>,
    /// Who may be started. Empty when the phone may not start anybody.
    #[serde(default)]
    pub starters: Vec<Starter>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Counts {
    pub ideas: usize,
    pub ready: usize,
    pub working: usize,
    pub checking: usize,
    pub done: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Stage {
    Ideas,
    Ready,
    Working,
    Checking,
    Done,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Card {
    pub id: String,
    pub stage: Stage,
    pub title: String,
    /// What the person wrote on a card of their own.
    pub note: String,
    /// Its project and number: "Garden · Issue 12".
    pub place: String,
    pub link: Option<String>,
    /// The person may move it between Ideas and Ready.
    pub movable: bool,
    pub who: Vec<Bird>,
    /// Why it can't go on without the person.
    pub needs: Option<Needs>,
    /// What goes on right now.
    pub doing: Vec<Doing>,
    pub pulls: Vec<PullRequest>,
    /// The last thing known to have happened.
    pub last: Option<Last>,
    /// What could be started on it, while the phone may.
    #[serde(default)]
    pub could: Vec<Could>,
    /// Who can be stopped on it: Roost started them.
    #[serde(default)]
    pub halt: Option<String>,
}

/// An assistant on a card.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Bird {
    pub name: String,
    /// Another app's name. Empty for Outrein's own.
    pub app: Option<String>,
    pub look: Option<String>,
    pub icon: Option<String>,
}

/// An assistant that Roost can start.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Starter {
    /// `claude-code` or `codex`.
    pub id: String,
    pub name: String,
}

/// Something that could be started on a card.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Could {
    /// `build`, `test`, `review` or `fix`.
    pub job: String,
    /// The [`Starter::id`] of who the person chose for it, or the first.
    pub tool: String,
}

/// What a start would do, all of it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Plan {
    pub id: String,
    pub card: String,
    pub tool: String,
    pub job: String,
    /// Every word the assistant is told.
    pub text: String,
    pub folder: String,
    pub branch: String,
    /// What a new branch starts from. None when it goes on in the copy from
    /// before.
    pub base: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Needs {
    pub text: String,
    /// Unix milliseconds, like the other times.
    pub since: Option<i64>,
    /// The command it is about. All of it.
    pub command: Option<Command>,
    /// The chat to answer it in, when it is Outrein's own.
    pub chat: Option<String>,
    /// Where it was asked on the web.
    pub link: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Command {
    pub text: String,
    pub folder: String,
    /// What the assistant says it is for.
    pub reason: String,
    /// It would run outside the sandbox its assistant is locked in.
    pub outside: bool,
    /// The question to answer. None when the phone may not answer it.
    #[serde(default)]
    pub ask: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Doing {
    /// "Claude Code is building".
    pub text: String,
    /// "Editing search.rs".
    pub step: String,
    /// When that step, or else the work, began.
    pub at: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PullRequest {
    pub number: i64,
    pub link: String,
    pub text: String,
    /// None when nobody did that yet.
    pub test: Option<Proof>,
    pub review: Option<Proof>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Proof {
    Good,
    Bad,
    /// It is about an older commit.
    Old,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Last {
    pub text: String,
    pub at: i64,
}

/// Something that waits for the person.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Ask {
    pub id: String,
    pub chat_id: String,
    pub title: String,
    /// What Pip said about it, or why it has to ask.
    pub why: String,
    /// All of what would happen, never shortened.
    pub detail: String,
    /// The folder it would happen in.
    pub place: String,
    /// What the two answers are called.
    pub yes: String,
    pub no: String,
    /// It can only be answered on the Mac.
    pub mac_only: bool,
    /// What would change in which files, all of it. Empty when it's no edit.
    #[serde(default)]
    pub files: Vec<FileChange>,
    /// The files can be said yes to one by one, with [`Request::Apply`].
    #[serde(default)]
    pub pick: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileChange {
    pub path: String,
    pub what: Change,
    pub added: u32,
    pub removed: u32,
    /// Its hunks, as a unified diff writes them.
    pub diff: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Change {
    New,
    Changed,
    Deleted,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Job {
    pub id: String,
    pub title: String,
    pub status: String,
    /// From 0 to 1, when it can be counted.
    pub done: Option<f64>,
    pub chat_id: Option<String>,
    pub can_stop: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatLine {
    pub id: String,
    pub title: String,
    /// Unix milliseconds.
    pub at: i64,
    pub busy: bool,
}

/// A chat, or what changed in it since the last one of these on this link.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatUpdate {
    pub id: String,
    pub title: String,
    /// The model's name, and where it runs: "Qwen3.5 9B on your Mac mini".
    pub made_by: String,
    /// Who answers, or none for Pip.
    #[serde(default)]
    pub assistant: Option<Assistant>,
    pub busy: bool,
    /// What Pip is doing right now, in a few words.
    pub status: String,
    /// Every entry's id, in order. Absent when that hasn't changed.
    pub order: Option<Vec<String>>,
    /// The entries that are new or different.
    pub entries: Vec<Entry>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "from", rename_all = "camelCase")]
pub enum Entry {
    Person {
        id: String,
        text: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        files: Vec<File>,
    },
    Pip {
        id: String,
        text: String,
        writing: bool,
    },
    Work {
        id: String,
        steps: Vec<Step>,
    },
    /// A line from Outrein itself, such as why a reply stopped.
    Note {
        id: String,
        text: String,
    },
}

/// What went with a message.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct File {
    /// Empty for a picture, which has no name on the Mac.
    pub name: String,
    pub picture: bool,
    /// A small JPEG in base64, for the latest pictures in a chat.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub small: Option<String>,
}

impl Entry {
    pub fn id(&self) -> &str {
        match self {
            Entry::Person { id, .. }
            | Entry::Pip { id, .. }
            | Entry::Work { id, .. }
            | Entry::Note { id, .. } => id,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Step {
    pub id: String,
    pub text: String,
    pub state: StepState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum StepState {
    Done,
    Failed,
    Running,
    Waiting,
}
