//! Headless runner: `outrein <command>` runs a prompt, probes, a Lab
//! experiment or a card re-run without opening a window, and prints JSON.
//!
//! It lives in the app's own binary rather than a second one, so the copy
//! inside `Outrein.app` is always the same version as the database it
//! opens, and nothing extra has to be bundled or signed. `main` hands over
//! here only when the first argument is one of [`COMMANDS`]; a plain launch
//! still opens the window.
//!
//! Output contract (schema 1, see `docs/headless.md`):
//! - Default: one JSON object on stdout, `{"type":"result", ...}`.
//! - `--jsonl`: one `{"type":"event", ...}` line per event while running,
//!   then the same result object as the last line.
//! - Exit codes: 0 ok, 1 error, 2 bad arguments, 3 a `--min-pass-rate` or
//!   `--fail-on-difference` gate failed.

use std::ffi::OsString;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use clap::{Args, Parser, Subcommand, ValueEnum};
use serde::Serialize;
use serde_json::{Value, json};
use tauri::ipc::{Channel, InvokeResponseBody};

use crate::agent::{self, AskPolicy, EditsPolicy, Unattended};
use crate::error::{AppError, AppResult};
use crate::place::asked;
use crate::runtime::{start_mcp, stop_mcp};
use crate::{AppState, cards, db, lab, probes, profiles};

/// The output contract version. Bump it when a field changes meaning or goes away.
pub const SCHEMA: u32 = 1;

/// First arguments that start the headless runner instead of the window.
const COMMANDS: &[&str] = &[
    "run",
    "goal",
    "probes",
    "lab",
    "card",
    "list",
    "transcript",
    "skills",
    "plugins",
    "sleep",
    "wiki",
    "ratchet",
    "fitness",
    "prove",
    "kits",
    "route",
    "listen",
    "companion",
    "note",
    "answer",
    "import",
    "recipe",
    "backup",
    "install-cli",
    "uninstall-cli",
    "art",
    "help",
    "--help",
    "-h",
    "--version",
    "-V",
];

const EXIT_ERROR: i32 = 1;
const EXIT_GATE: i32 = 3;

/// Returns `Some(exit code)` when the arguments ask for the headless runner.
pub fn main_from_args() -> Option<i32> {
    let args: Vec<OsString> = std::env::args_os().collect();
    if !wants_cli(&args) {
        return None;
    }
    Some(run_cli(args))
}

/// True when the first argument after any global flags is a runner command.
fn wants_cli(args: &[OsString]) -> bool {
    let mut rest = args.iter().skip(1).map(|a| a.to_str().unwrap_or(""));
    while let Some(arg) = rest.next() {
        match arg {
            "--jsonl" | "--pretty" => continue,
            "--data-dir" => {
                rest.next();
                continue;
            }
            _ if arg.starts_with("--data-dir=") => continue,
            _ => return COMMANDS.contains(&arg),
        }
    }
    false
}

#[derive(Parser, Debug)]
#[command(
    name = "outrein",
    version,
    about = "Run Outrein without a window and print JSON.",
    long_about = "Run Outrein without a window and print JSON.\n\nUses the same database as the app, so runs, probe sessions, Lab experiments and cards show up there too. Nobody is present to answer approvals, so tool calls set to Ask follow --ask (deny by default) and staged edits follow --edits (reject by default). Command rules from Settings still apply first."
)]
struct Cli {
    /// Print one JSON event per line while running, then the result line.
    #[arg(long, global = true)]
    jsonl: bool,
    /// Indent the result JSON. Ignored with --jsonl.
    #[arg(long, global = true)]
    pretty: bool,
    /// Use this data folder instead of the app's own.
    #[arg(long, global = true, env = "OUTREIN_DATA_DIR", value_name = "DIR")]
    data_dir: Option<PathBuf>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand, Debug)]
enum RatchetCmd {
    /// The honing session: say what it should improve, answer five
    /// questions, and get a draft charter. Asks on the terminal unless
    /// --answers gives a JSON file {"rough": "...", "answers": ["...", ×5]}.
    Charter {
        project: String,
        /// The model for suggestions and the draft (default: the project's).
        #[arg(short, long)]
        model: Option<String>,
        /// The goal in your words, instead of being asked for it.
        #[arg(long)]
        rough: Option<String>,
        #[arg(long, value_name = "FILE")]
        answers: Option<PathBuf>,
        /// Approve the draft at once if nothing blocks it.
        #[arg(long)]
        approve: bool,
    },
    /// Print the charter (Markdown) and its state.
    Show { project: String },
    /// List the commands found in the project's folder (tests, type check,
    /// lint, build) that could measure it.
    Detect { project: String },
    /// Measure Now: run the charter's commands on main in a separate copy
    /// and keep the result as the baseline.
    Measure { project: String },
    /// Ask the charter's worker model for tests and perf ideas. They join
    /// the backlog as proposed; approve each before it runs.
    Ideas { project: String },
    /// Approve the current draft.
    Approve { project: String },
    /// Forget the charter and its interview.
    Reset { project: String },
    /// Print the backlog. --collect first gathers ideas from tool-call
    /// repairs, bench misses and stuck goals, checked against the charter.
    Backlog {
        project: String,
        #[arg(long)]
        collect: bool,
    },
    /// Add your own idea on top of the backlog.
    Add {
        project: String,
        title: String,
        /// tune, fix, tool or bench.
        #[arg(long, default_value = "tune")]
        lane: String,
        #[arg(long, default_value = "")]
        why: String,
        /// A command that fails now and should pass after.
        #[arg(long, default_value = "")]
        check: String,
        /// A file it expects to change. Repeatable.
        #[arg(long = "file")]
        files: Vec<String>,
    },
    /// Run self-improvement cycles: each takes the top approved tune item,
    /// proposes a settings change and measures it on the bench against your
    /// current settings. Kept changes wait for `ratchet apply`.
    Run {
        project: String,
        /// The most cycles this run.
        #[arg(long, default_value_t = 3)]
        cycles: u32,
        /// Wall-clock hours (default: the charter's hours per night).
        #[arg(long)]
        hours: Option<f32>,
        /// Fitness tiers 1 up to this one; tier 3 runs only with held-out tasks.
        #[arg(long, default_value_t = 3, value_parser = clap::value_parser!(u8).range(1..=3))]
        tier: u8,
        /// Bench runs of each task per side in tiers 2 and 3.
        #[arg(long, default_value_t = 3)]
        repeat: u32,
        /// The bench folder or checkout (default: the project's folder).
        #[arg(long, value_name = "DIR")]
        bench: Option<PathBuf>,
    },
    /// Stop a running loop: it ends its bench run and records the cycle.
    Stop,
    /// What is running, what waits for review, and recent cycles.
    Status { project: String },
    /// Print the log of the latest cycle, or of the one named: what it is
    /// doing now and every step so far.
    Log {
        project: String,
        #[arg(long, value_name = "CYCLE")]
        cycle: Option<String>,
    },
    /// What the loop did lately: cycles, applied, waiting, stuck, and the
    /// bench baseline at the start and end.
    Digest {
        project: String,
        #[arg(long, default_value_t = 7)]
        days: u32,
    },
    /// Run on the charter's nights (after Sleep when it is scheduled too).
    Nightly {
        project: String,
        /// on or off.
        state: String,
    },
    /// Write a kept change into your settings.
    Apply { cycle: String },
    /// Turn down a kept change.
    Discard { cycle: String },
    /// Act on a backlog item: approve, park, drop, reopen, top, up, down or delete.
    Item {
        id: String,
        action: String,
        /// Why, for park and drop.
        #[arg(long)]
        note: Option<String>,
    },
}

/// Compare two builds of the app on the bench.
#[derive(Args, Debug)]
struct FitnessCmd {
    /// The build to beat.
    #[arg(long, value_name = "BIN")]
    baseline: PathBuf,
    /// The build to judge.
    #[arg(long, value_name = "BIN")]
    candidate: PathBuf,
    /// Models to run, as keys or names. Repeat for more than one.
    #[arg(short, long = "model", required = true)]
    model: Vec<String>,
    /// Run tiers 1 up to this one: 1 smoke, 2 all tasks × repeat,
    /// 3 adds the held-out set.
    #[arg(long, default_value_t = 2, value_parser = clap::value_parser!(u8).range(1..=3))]
    tier: u8,
    /// Runs of each task per side in tiers 2 and 3.
    #[arg(long, default_value_t = 3)]
    repeat: u32,
    /// The held-out tasks folder (default: OUTREIN_BENCH_HELD_OUT).
    #[arg(long, value_name = "DIR")]
    held_out: Option<PathBuf>,
    /// The bench folder, or a checkout that has bench/ (default: here).
    #[arg(long, value_name = "DIR")]
    bench: Option<PathBuf>,
    /// What to judge on: pass, seconds or tokens.
    #[arg(long, default_value = "pass")]
    metric: String,
    /// Run both sides again even if their results are cached.
    #[arg(long)]
    no_cache: bool,
}

/// Before-and-after proof of the adaptive harness.
#[derive(Args, Debug)]
struct ProveCmd {
    /// Models to run, as keys or names. Comma-separated or repeated.
    /// Default: installed chat models that fit in memory, at most four.
    #[arg(
        short = 'm',
        long = "models",
        visible_alias = "model",
        value_delimiter = ','
    )]
    models: Vec<String>,
    /// Runs of each task on each arm. Default 3, so a gap can be judged against noise.
    #[arg(long, default_value_t = crate::prove::DEFAULT_REPEATS)]
    repeats: u32,
    /// `quick` (a short probe set and the smoke bench), `full`, or `help`
    /// (questions about Outrein itself).
    #[arg(long, default_value = "quick")]
    suite: String,
    /// Where to write report.md, evidence.json and progress.json.
    #[arg(long, value_name = "DIR")]
    out: Option<PathBuf>,
    /// Start over even if this folder already has a matching progress file.
    #[arg(long)]
    fresh: bool,
    /// Skip the bench tasks. The tiny-model test uses this.
    #[arg(long, hide = true)]
    no_bench: bool,
    /// Save the finished comparison as an experiment card.
    #[arg(long)]
    save_card: bool,
}

/// Which model Auto would pick.
#[derive(Args, Debug)]
struct RouteCmd {
    /// The message.
    #[arg(required_unless_present = "notes")]
    message: Option<String>,
    /// The message comes with a picture.
    #[arg(long)]
    image: bool,
    /// Attach a file, for its length and kind. Repeatable.
    #[arg(long = "file", value_name = "PATH")]
    files: Vec<PathBuf>,
    /// The kind of work, as a job kit's id. Default: judged from the message.
    #[arg(long)]
    kit: Option<String>,
    /// How much to mind a poor answer against waiting (default: as in the app).
    #[arg(long, value_enum)]
    care: Option<crate::auto::Care>,
    /// Pick as if this were the next message of a chat.
    #[arg(long, value_name = "CHAT")]
    chat: Option<String>,
    /// Without tools.
    #[arg(long)]
    no_tools: bool,
    /// Instead, print how Auto compares with the models you chose yourself.
    #[arg(long, conflicts_with_all = ["message", "image", "files", "kit", "care", "chat", "no_tools"])]
    notes: bool,
}

#[derive(Subcommand, Debug)]
enum KitsCmd {
    /// List the kits and their jobs.
    List,
    /// Print one job as a model sees it, with its checks.
    Show {
        kit: String,
        job: String,
        /// Which try's names and numbers to fill in.
        #[arg(long, default_value_t = 1)]
        attempt: u32,
    },
    /// Check the kits themselves: every good answer passes and every wrong
    /// one is caught. Needs no model. Exit 3 when one is not.
    Check,
    /// Run kits against models, one model at a time. Results are saved after
    /// every try, and running it again with the same --out carries on.
    Run(KitsRunCmd),
}

#[derive(Args, Debug)]
struct KitsRunCmd {
    /// Models to run, as keys or names. Comma-separated or repeated.
    /// "auto" lets Pip pick one for each job.
    #[arg(
        short = 'm',
        long = "models",
        visible_alias = "model",
        value_delimiter = ',',
        required = true
    )]
    models: Vec<String>,
    /// Kits to run (default: all five). Comma-separated or repeated.
    /// "starter" is the gate for recommended models, and runs on its own.
    #[arg(short = 'k', long = "kit", value_delimiter = ',')]
    kits: Vec<String>,
    /// Only these jobs. Comma-separated or repeated.
    #[arg(short = 'j', long = "job", value_delimiter = ',')]
    jobs: Vec<String>,
    /// Tries per job. A kit where the first round passes a quarter or less
    /// stops there.
    #[arg(long, default_value_t = crate::kitrun::DEFAULT_REPEATS, value_parser = clap::value_parser!(u32).range(1..=10))]
    repeats: u32,
    /// Where to write results.json and results.md (default: ./outrein-kits).
    #[arg(long, value_name = "DIR")]
    out: Option<PathBuf>,
    /// Start over instead of carrying on from the results in --out.
    #[arg(long)]
    fresh: bool,
    /// The bench folder or checkout for the Engineering kit (default: here,
    /// else the copy in the app).
    #[arg(long, value_name = "DIR")]
    bench: Option<PathBuf>,
    /// Stop when standard input closes. The app starts its tests this way, so
    /// one never outlives it.
    #[arg(long, hide = true)]
    attended: bool,
}

#[derive(Subcommand, Debug)]
enum WikiCmd {
    /// Turn a project's wiki on, laying out its folder.
    On { project: String },
    /// Turn a project's wiki off. Its pages are kept.
    Off { project: String },
    /// List the wiki's pages, sources and latest log entries.
    Show { project: String },
    /// Print one page, such as index.md or pages/overview.md.
    Read { project: String, page: String },
    /// Add files (text or PDF) to the wiki's sources for the model to ingest.
    Add {
        project: String,
        #[arg(required = true)]
        files: Vec<PathBuf>,
    },
}

#[derive(Subcommand, Debug)]
enum SkillsCmd {
    /// List every skill and installed pack.
    List {
        /// Also list the chat folder's own skills.
        #[arg(long, value_name = "DIR")]
        workspace: Option<PathBuf>,
    },
    /// Install a skill pack: owner/repo, or a github.com link to a folder.
    /// Skills install as slash commands; `skills mode NAME auto` lets the
    /// model pick one by itself.
    Add {
        source: String,
        /// Install only these skills (comma-separated). Default: all.
        #[arg(long, value_delimiter = ',')]
        only: Vec<String>,
        /// List what the pack holds without installing it.
        #[arg(long)]
        dry_run: bool,
    },
    /// Install a pack's newest commit, keeping the skills installed before
    /// and adding new ones.
    Update { id: String },
    /// Remove an installed pack.
    Remove { id: String },
    /// `auto`: the model may pick the skill. `manual`: only /name loads it.
    Mode {
        name: String,
        #[arg(value_parser = ["auto", "manual"])]
        mode: String,
    },
}

#[derive(Subcommand, Debug)]
enum PluginsCmd {
    /// List installed plugins, with their skills and MCP servers.
    List,
    /// Install a plugin: a folder on this Mac (loaded in place), owner/repo,
    /// a github.com link to a folder, or plugin@marketplace. Skills and commands come along;
    /// MCP servers run only when named with --servers.
    Add {
        source: String,
        /// MCP servers to turn on (comma-separated), or `all`. Default: none.
        #[arg(long, value_delimiter = ',')]
        servers: Vec<String>,
        /// Leave the plugin's skills and commands off.
        #[arg(long)]
        no_skills: bool,
        /// Leave the plugin's helper agents off.
        #[arg(long)]
        no_agents: bool,
        /// Run the plugin's hooks. Default: off.
        #[arg(long)]
        hooks: bool,
        /// List what the plugin holds without installing it.
        #[arg(long)]
        dry_run: bool,
        /// A plugin setting, KEY=VALUE. Repeat for more.
        #[arg(long = "set", value_name = "KEY=VALUE")]
        set: Vec<String>,
        /// Turn it on only in this project (name or id). Repeat for more.
        /// Default: everywhere.
        #[arg(long = "project", value_name = "PROJECT")]
        projects: Vec<String>,
    },
    /// Show a plugin's settings, or change them with KEY=VALUE. Secret
    /// values go to the Keychain and are never printed.
    Configure {
        id: String,
        #[arg(value_name = "KEY=VALUE")]
        values: Vec<String>,
    },
    /// Look for newer versions of GitHub and marketplace plugins. Installs nothing.
    Check,
    /// Install the newest version, keeping servers whose command didn't change.
    Update { id: String },
    /// Switch a plugin on.
    Enable { id: String },
    /// Switch a plugin off: its servers stop and its skills unload.
    Disable { id: String },
    /// Turn one MCP server on (approving what it runs now) or off.
    Server {
        id: String,
        server: String,
        #[arg(value_parser = ["on", "off"])]
        state: String,
    },
    /// Set where a plugin is on: everywhere, only in the --project ones, or
    /// everywhere except them.
    Scope {
        id: String,
        #[arg(value_parser = ["everywhere", "only", "except"])]
        mode: String,
        /// A project, by name or id. Repeat for more.
        #[arg(long = "project", value_name = "PROJECT")]
        projects: Vec<String>,
    },
    /// What plugins add to each request: tools and estimated tokens, per
    /// plugin, with a warning past about 40 tools or 15% of the window.
    /// Starts the plugins' servers to count their tools.
    Cost {
        /// Count for chats in this project (name or id). Default: chats in no project.
        #[arg(long)]
        project: Option<String>,
        /// The model whose context window to measure against.
        #[arg(long)]
        model: Option<String>,
    },
    /// List plugin panels that are on (in a project, with --project), or
    /// write one panel's page, with its own files folded in, with --html.
    Panels {
        #[arg(long)]
        project: Option<String>,
        /// PLUGIN/PANEL: print that panel's page instead of the list.
        #[arg(long, value_name = "PLUGIN/PANEL")]
        html: Option<String>,
    },
    /// Plugins a folder's .claude/settings.json asks for (enabledPlugins).
    /// Lists them; installs and turns on nothing.
    Suggest {
        folder: PathBuf,
        /// Say whether each is on in this project (name or id).
        #[arg(long)]
        project: Option<String>,
    },
    /// Add, list, refresh, browse or remove plugin marketplaces.
    #[command(subcommand)]
    Marketplace(MarketCmd),
    /// Turn a plugin's hooks on (approving what they run now) or off.
    Hooks {
        id: String,
        #[arg(value_parser = ["on", "off"])]
        state: String,
    },
    /// Turn a plugin's helper agents on or off.
    Agents {
        id: String,
        #[arg(value_parser = ["on", "off"])]
        state: String,
    },
    /// Remove a plugin and, unless --keep-data, its data folder.
    Remove {
        id: String,
        #[arg(long)]
        keep_data: bool,
    },
    /// Check a plugin folder: what it holds and any problems. Exit 3 on problems.
    Validate { folder: PathBuf },
    /// Start one MCP server of a plugin folder, list its tools and stop it.
    /// Nothing is installed. Exit 3 if it doesn't start.
    Try {
        folder: PathBuf,
        server: String,
        /// A plugin setting, KEY=VALUE. Repeat for more.
        #[arg(long = "set", value_name = "KEY=VALUE")]
        set: Vec<String>,
    },
}

#[derive(Subcommand, Debug)]
enum MarketCmd {
    /// Add a marketplace: owner/repo, a github.com link, a folder, or an
    /// https link to a marketplace.json.
    Add { source: String },
    /// List added marketplaces.
    List,
    /// Read a marketplace again (all of them when no name is given).
    Refresh { name: Option<String> },
    /// List the plugins a marketplace offers.
    Browse { name: String },
    /// Remove a marketplace. Plugins installed from it stay.
    Remove { name: String },
}

/// `KEY=VALUE` pairs into plugin settings.
fn plugin_settings(pairs: &[String]) -> AppResult<std::collections::BTreeMap<String, Value>> {
    pairs
        .iter()
        .map(|p| {
            p.split_once('=')
                .map(|(k, v)| (k.trim().to_string(), Value::String(v.to_string())))
                .ok_or_else(|| AppError::Other(format!("`{p}` should be KEY=VALUE")))
        })
        .collect()
}

#[derive(Subcommand, Debug)]
enum Command {
    /// Send one prompt through the agent loop, with tools.
    Run(RunCmd),
    /// Work toward a goal, turn after turn, until a check command passes.
    /// In a git repository the work lands on its own branch in a new worktree.
    Goal(GoalCmd),
    /// Run probes against one to four models.
    Probes(ProbesCmd),
    /// Run a Lab A/B experiment from a spec, or re-run a saved one.
    Lab(LabCmd),
    /// Re-run, export or import experiment cards.
    #[command(subcommand)]
    Card(CardCmd),
    /// List what the app knows about.
    List {
        #[arg(value_enum)]
        what: ListWhat,
    },
    /// Install, list, update or remove skill packs from GitHub.
    #[command(subcommand)]
    Skills(SkillsCmd),
    /// Install, list, switch on and off, update or remove plugins: skills,
    /// slash commands and MCP servers in one folder (Claude Code or Agent
    /// Plugins layout).
    #[command(subcommand)]
    Plugins(PluginsCmd),
    /// Sleep mode: run a night over recent chats, filing project facts and
    /// holding memory changes for Morning review. --dry-run writes nothing.
    Sleep(SleepCmd),
    /// Ratchet: hone and approve the charter, then keep its backlog.
    #[command(subcommand)]
    Ratchet(RatchetCmd),
    /// Compare a candidate build with a baseline on the bench, tier by
    /// tier, and say whether to keep it. Exit 3 when it is not kept.
    Fitness(FitnessCmd),
    /// Compare Baseline and Adaptive on the same probes and bench tasks.
    Prove(ProveCmd),
    /// List, check or run job kits: real jobs for one kind of user, with
    /// checks that decide pass or fail. See docs/kits.md.
    #[command(subcommand)]
    Kits(KitsCmd),
    /// Say which model Auto would pick for a message, and why, without running
    /// anything. See docs/auto.md.
    Route(RouteCmd),
    /// Turn a call into text as it happens, on this Mac: Zoom, Meet in a
    /// browser, and others. Nothing is saved unless you ask.
    Listen(ListenCmd),
    /// Let another app on this Mac ask a local model questions and have it speak.
    /// Reads and writes one JSON message per line until its input closes. See
    /// docs/companion.md.
    Companion,
    /// Leave a note for Roost from another tool's hook, read from stdin. The
    /// plugins Outrein adds to Claude Code and Codex run this. Prints nothing. See docs/roost.md.
    Note {
        /// The tool: claude-code or codex.
        from: String,
        /// The tool's process, so that Roost can find its window.
        #[arg(long)]
        pid: Option<String>,
    },
    /// Wait for your answer in Roost to what another tool asks, read from a
    /// hook's stdin. The plugin Outrein adds to Claude Code for this runs it.
    /// Prints the answer for the tool, or nothing. See docs/roost.md.
    Answer {
        /// The tool: claude-code.
        from: String,
    },
    /// Import chats from a ChatGPT or Claude export. --dry-run writes nothing.
    Import(ImportCmd),
    /// Export or import a recipe as one `.outrein-recipe` file.
    #[command(subcommand)]
    Recipe(RecipeCmd),
    /// Save everything Outrein keeps to one file, check such a file, or
    /// restore it. Models and saved keys stay out.
    #[command(subcommand)]
    Backup(BackupCmd),
    /// Put `outrein` on PATH as a link to this app. Prints plain status.
    InstallCli {
        /// Install to ~/.local/bin without administrator rights.
        #[arg(long)]
        user: bool,
    },
    /// Remove the `outrein` link if it points at an Outrein binary.
    UninstallCli,
    /// Start, show or feed a project's wiki.
    #[command(subcommand)]
    Wiki(WikiCmd),
    /// Print the logo, a plate or a vignette as terminal art. Not JSON.
    /// Colour follows NO_COLOR; OUTREIN_ASCII=1 keeps it to plain ASCII.
    Art(ArtCmd),
    /// Export a chat as Markdown. Use `list chats` for ids.
    Transcript {
        /// The chat's id, as `run` and `list chats` print it.
        conversation: String,
        /// Leave tool calls and results out.
        #[arg(long)]
        no_tools: bool,
        /// Longest tool result kept, in characters (0 keeps them whole).
        #[arg(long, default_value_t = crate::transcript::DEFAULT_MAX_RESULT_CHARS)]
        max_result: usize,
        /// Write the Markdown to this file instead of printing it in the result.
        #[arg(long, short = 'o', value_name = "FILE")]
        out: Option<String>,
    },
}

#[derive(Args, Debug)]
struct ArtCmd {
    /// What to print. Without it, every piece in turn.
    #[arg(value_enum)]
    piece: Option<crate::art::Piece>,
    /// Plain ASCII only, with no block glyphs.
    #[arg(long)]
    ascii: bool,
    /// Columns to fit, instead of the terminal's width.
    #[arg(long, value_name = "COLUMNS")]
    width: Option<usize>,
}

#[derive(Args, Debug)]
struct ListenCmd {
    /// The app the call is in: zoom, meet, chrome, safari, teams and others,
    /// a bundle id, or "everything". Without it, the app using the microphone.
    #[arg(long)]
    app: Option<String>,
    /// Play a sentence and check that it can be heard, to settle permissions
    /// before a real call.
    #[arg(long, conflicts_with_all = ["app", "list", "file", "you_file"])]
    check: bool,
    /// Print the programs that are using sound, and stop.
    #[arg(long)]
    list: bool,
    /// The microphone to use, by part of its name. Without it, the Mac's
    /// own choice, which may not be the one your call app uses.
    #[arg(long, value_name = "NAME", conflicts_with = "no_mic")]
    mic: Option<String>,
    /// Leave the microphone alone; only write down the others.
    #[arg(long)]
    no_mic: bool,
    /// Stop after this many minutes. Ctrl-C stops any time.
    #[arg(long, value_name = "N")]
    minutes: Option<f64>,
    /// Save the transcript as Markdown.
    #[arg(long, short = 'o', value_name = "FILE")]
    out: Option<PathBuf>,
    /// Keep the sound too, as them.wav and you.wav in this folder.
    #[arg(long, value_name = "DIR")]
    keep_audio: Option<PathBuf>,
    /// Transcribe a WAV recording of the others instead of listening.
    #[arg(long, value_name = "WAV", conflicts_with = "app")]
    file: Option<PathBuf>,
    /// Transcribe a WAV recording of your own side.
    #[arg(long, value_name = "WAV", conflicts_with = "app")]
    you_file: Option<PathBuf>,
}

#[derive(Subcommand, Debug)]
enum BackupCmd {
    /// Write a backup and check it. What the window keeps for itself, such as
    /// the appearance, is only in a backup made in the app.
    Save { path: PathBuf },
    /// Read a whole backup, compare it with its own list and open its database.
    Check { path: PathBuf },
    /// Restore a backup. The data in use is set aside, not deleted: bring it
    /// back in Settings › General. Quit the app first.
    Restore { path: PathBuf },
}

#[derive(Args, Debug)]
struct ImportCmd {
    /// A ChatGPT or Claude export: the zip, the extracted folder, or conversations.json.
    path: PathBuf,
    /// Read the export and print the summary; write nothing.
    #[arg(long)]
    dry_run: bool,
}

#[derive(Subcommand, Debug)]
enum RecipeCmd {
    /// Write a recipe to one `.outrein-recipe` file.
    Export { id: String, path: PathBuf },
    /// Read a `.outrein-recipe` file and add it to your recipes. --dry-run writes nothing.
    Import {
        path: PathBuf,
        /// Read the file and print the preview; write nothing.
        #[arg(long)]
        dry_run: bool,
        /// Replace a recipe you already own with the same id.
        #[arg(long)]
        replace: bool,
        /// Keep the recipe already here and add this one with a new id.
        #[arg(long)]
        keep_both: bool,
    },
    /// Pack gallery recipe folders and rewrite gallery/index.json.
    GalleryBuild {
        /// Gallery folder. Defaults to ./gallery.
        #[arg(long)]
        dir: Option<PathBuf>,
    },
    /// Fail if a gallery entry is invalid or index.json is stale.
    GalleryCheck {
        /// Gallery folder. Defaults to ./gallery.
        #[arg(long)]
        dir: Option<PathBuf>,
    },
}

#[derive(Args, Debug)]
struct SleepCmd {
    /// Only report what a night would change; write nothing. Without it a
    /// real night runs: wiki pages are written for projects whose wiki is
    /// on, and memory changes wait in the app's Morning review.
    #[arg(long)]
    dry_run: bool,
    /// backend::model key that digests and consolidates.
    #[arg(long, short = 'm')]
    model: String,
    /// A second model for the verify step. Defaults to --model.
    #[arg(long, value_name = "MODEL")]
    verify_model: Option<String>,
    /// A smaller, faster model that digests chats. Defaults to --model.
    #[arg(long, value_name = "MODEL")]
    digest_model: Option<String>,
    /// Ollama embedding model for folding repeats and matching known facts,
    /// or "off". A real night defaults to the Sleep setting or an installed
    /// nomic-embed-text; a dry run uses none unless given.
    #[arg(long, value_name = "MODEL")]
    embed_model: Option<String>,
    /// Dry run only: read just what is new since the last real night.
    #[arg(long)]
    incremental: bool,
    /// Skip the verify step (faster, but unsupported claims stay in).
    #[arg(long)]
    no_verify: bool,
    /// Read chats updated at or after this time (RFC 3339 or YYYY-MM-DD).
    #[arg(long, conflicts_with = "days")]
    since: Option<String>,
    /// Read chats from the last N days.
    #[arg(long, default_value_t = 7)]
    days: u32,
    /// Only chats in this project (id or name). Repeat for more.
    #[arg(long = "project", value_name = "PROJECT")]
    projects: Vec<String>,
    /// Read at most this many chats, newest first.
    #[arg(long)]
    max_chats: Option<usize>,
    /// Stop after this many minutes; the result says stoppedEarly.
    #[arg(long)]
    max_minutes: Option<u64>,
    /// Leave out chats with no folder and no project.
    #[arg(long)]
    no_scratch: bool,
    /// Context window in tokens. Default: the model's automatic window.
    #[arg(long)]
    window: Option<u32>,
    /// Read chats, memories and projects from this JSON file instead of the
    /// database (the bench fixture format).
    #[arg(long, value_name = "FILE")]
    from: Option<String>,
    /// Keep every model reply in the report, for tuning prompts.
    #[arg(long)]
    raw: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
enum Toggle {
    On,
    Off,
}

impl Toggle {
    fn on(self) -> bool {
        self == Toggle::On
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
enum AskArg {
    /// Refuse tool calls that would need approval. The model is told and can try another way.
    Deny,
    /// Run them as if approved. Deny settings and deny rules still refuse.
    Allow,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
enum EditsArg {
    /// Discard edits staged for review. The workspace is left as it was.
    Reject,
    /// Apply every staged edit to the workspace.
    Apply,
}

#[derive(Args, Debug)]
struct RunCmd {
    /// The prompt. Omit it, or pass -, to read it from stdin.
    prompt: Option<String>,
    /// backend::model key, as `list models` shows it. Defaults to the profile's model.
    #[arg(long, short)]
    model: Option<String>,
    /// Workspace folder the tools work in. Without one, the chat's scratch
    /// folder under the app's data directory.
    #[arg(long, short)]
    workspace: Option<PathBuf>,
    /// Another folder the tools may use, saved on the chat. Repeat for more.
    /// Nobody is asked in a headless run, so other folders stay closed.
    #[arg(long = "add-dir", value_name = "DIR")]
    add_dirs: Vec<PathBuf>,
    /// Profile id or name.
    #[arg(long)]
    profile: Option<String>,
    /// Continue this chat instead of starting a new one.
    #[arg(long, value_name = "ID")]
    conversation: Option<String>,
    /// Start the chat in this project (id or name): its instructions, files
    /// and, when it is on, its wiki.
    #[arg(long, value_name = "PROJECT")]
    project: Option<String>,
    /// Plan first, then act. The plan is approved as proposed.
    #[arg(long, value_enum)]
    plan: Option<Toggle>,
    /// Stage file edits for review instead of writing them straight away.
    #[arg(long, value_enum)]
    review: Option<Toggle>,
    /// Offer the delegate tool (subagents) whatever Settings say.
    #[arg(long, value_enum)]
    subagents: Option<Toggle>,
    /// Offer the skills catalog and load_skill whatever Settings say.
    /// Slash commands in the prompt work either way.
    #[arg(long, value_enum)]
    skills: Option<Toggle>,
    /// `off` hides the web_search tool. `on` offers it, but only when a
    /// provider is set up in Settings (it is an Ask tool, so pair with --ask allow).
    #[arg(long, value_enum)]
    web_search: Option<Toggle>,
    /// `off` leaves out About you, memories and the remember tool. On by
    /// default, following Settings › Memory.
    #[arg(long, value_enum)]
    memory: Option<Toggle>,
    /// `off` leaves out the git tools, the git note and the git guardrails'
    /// redirects. On by default in git folders, following Settings.
    #[arg(long, value_enum)]
    git: Option<Toggle>,
    /// `off` hides image_generate and image_edit; `on` offers them when an
    /// image backend is set up in Settings (they are Ask tools).
    #[arg(long, value_enum)]
    image_gen: Option<Toggle>,
    /// Have a vision model check generated images and ask for a redo, whatever Settings say.
    #[arg(long, value_enum)]
    image_review: Option<Toggle>,
    /// Tool steps the turn may take before it stops without an answer
    /// (5 to 500, or 0 for no limit). Defaults to the Settings value, or 50
    /// when Settings say no limit.
    #[arg(long, value_name = "N")]
    max_steps: Option<u32>,
    /// `on` lets a stuck turn carry on once with a bigger installed model that
    /// fits in memory, whatever Settings say; `off` never does.
    #[arg(long, value_enum)]
    handoff: Option<Toggle>,
    /// What a tool call set to Ask becomes.
    #[arg(long, value_enum, default_value = "deny")]
    ask: AskArg,
    /// What happens to edits staged for review.
    #[arg(long, value_enum, default_value = "reject")]
    edits: EditsArg,
    /// With `--review on --edits apply`: commit the applied files with this message.
    #[arg(long, value_name = "MESSAGE")]
    commit: Option<String>,
    /// Exit 3 unless the run finishes and its configured profile check passes.
    #[arg(long)]
    require_verified: bool,
    /// Acceptance command for this run, even without edits. Receives OUTREIN_ANSWER_FILE; implies --require-verified.
    #[arg(long, value_name = "COMMAND")]
    check: Option<String>,
    /// Repair attempts after an acceptance failure (0 to 10).
    #[arg(long, default_value_t = 2, value_parser = clap::value_parser!(u32).range(0..=10))]
    check_retries: u32,
    /// Chat without tools.
    #[arg(long)]
    no_tools: bool,
    /// Do not start MCP servers.
    #[arg(long)]
    no_mcp: bool,
    /// Stop the run after this many seconds.
    #[arg(long, value_name = "SECS")]
    timeout: Option<u64>,
    /// Attach an image (PNG, JPEG, GIF or WebP). Repeatable. The model must support vision.
    #[arg(long = "image", short = 'i', value_name = "PATH")]
    images: Vec<PathBuf>,
    /// Attach a PDF, text or code file; the model reads its text. Repeatable.
    #[arg(long = "file", short = 'f', value_name = "PATH")]
    files: Vec<PathBuf>,
}

#[derive(Args, Debug)]
struct GoalCmd {
    /// The goal. Omit it, or pass -, to read it from stdin. Not needed with --resume.
    objective: Option<String>,
    /// A command that exits 0 once the goal is met, such as "cargo test".
    #[arg(long, value_name = "COMMAND")]
    check: Option<String>,
    /// Run once in the new worktree before the first turn, such as "npm ci".
    #[arg(long, value_name = "COMMAND")]
    setup: Option<String>,
    /// backend::model key. Defaults to the profile's model.
    #[arg(long, short)]
    model: Option<String>,
    /// Project folder. A git repository gets a new worktree and branch.
    #[arg(long, short)]
    workspace: Option<PathBuf>,
    /// Profile id or name.
    #[arg(long)]
    profile: Option<String>,
    #[arg(long, default_value_t = crate::goal::DEFAULT_MAX_TURNS)]
    max_turns: u32,
    #[arg(long, default_value_t = crate::goal::DEFAULT_MAX_MINUTES)]
    max_minutes: u32,
    /// Stop once the turns have used this many prompt and reply tokens.
    #[arg(long)]
    max_tokens: Option<u64>,
    /// Turns in a row without progress before the goal counts as stuck.
    #[arg(long, default_value_t = crate::goal::DEFAULT_STUCK_TURNS)]
    stuck_turns: u32,
    /// Seconds the check (and setup) command may run.
    #[arg(long, default_value_t = crate::goal::DEFAULT_CHECK_TIMEOUT_SECS)]
    check_timeout: u64,
    /// Plan with read-only tools first. Headless goals approve the plan as proposed.
    #[arg(long, value_enum, default_value = "on")]
    plan: Toggle,
    /// Once the check passes, take one more turn to review the change.
    #[arg(long, value_enum, default_value = "on")]
    self_review: Toggle,
    /// What other tool calls set to Ask become. File edits in the worktree,
    /// cargo, npm and git add/commit run either way; pushes never do.
    #[arg(long, value_enum, default_value = "deny")]
    ask: AskArg,
    /// Work in the folder itself instead of a new worktree. Nothing is committed.
    #[arg(long)]
    in_place: bool,
    /// Continue a goal that stopped, by id, with a fresh budget of --max-turns.
    #[arg(long, value_name = "ID")]
    resume: Option<String>,
    /// Do not start MCP servers.
    #[arg(long)]
    no_mcp: bool,
}

#[derive(Args, Debug)]
struct ProbesCmd {
    /// backend::model key. Repeat for up to four models.
    #[arg(long = "model", short = 'm', required = true)]
    models: Vec<String>,
    /// Probe id. Repeatable.
    #[arg(long = "probe", short = 'p')]
    probes: Vec<String>,
    /// Every probe in this pack, by name. Repeatable.
    #[arg(long = "pack")]
    packs: Vec<String>,
    /// Every enabled probe.
    #[arg(long)]
    all: bool,
    /// Save the session as an experiment card.
    #[arg(long)]
    save_card: bool,
    /// Exit 3 when fewer than this share of results pass, from 0 to 1.
    #[arg(long, value_name = "RATE")]
    min_pass_rate: Option<f64>,
}

#[derive(Args, Debug)]
#[group(required = true, multiple = false)]
struct LabSource {
    /// Lab spec JSON file, or - for stdin. Same shape the Lab tab sends.
    #[arg(long, value_name = "FILE")]
    spec: Option<String>,
    /// Re-run a saved experiment by id. Its old trials are replaced.
    #[arg(long, value_name = "ID")]
    rerun: Option<String>,
}

#[derive(Args, Debug)]
struct LabCmd {
    #[command(flatten)]
    source: LabSource,
    /// Save the experiment as an experiment card.
    #[arg(long)]
    save_card: bool,
}

#[derive(Subcommand, Debug)]
enum CardCmd {
    /// Run a card's recipe again and compare the fresh scores with the saved ones.
    Rerun {
        id: String,
        /// Exit 3 when any result flips between pass and fail.
        #[arg(long)]
        fail_on_difference: bool,
    },
    /// Print a card as its portable JSON.
    Export { id: String },
    /// Save a card from a JSON file, or - for stdin.
    Import { file: String },
}

#[derive(Clone, Copy, Debug, ValueEnum)]
enum ListWhat {
    Models,
    Probes,
    Packs,
    Profiles,
    Cards,
    Labs,
    Sessions,
    Rules,
    Chats,
    Goals,
    Projects,
}

/// How results and events are printed.
#[derive(Clone, Copy)]
struct Out {
    jsonl: bool,
    pretty: bool,
    command: &'static str,
}

impl Out {
    /// A channel the core code can send events to. With `--jsonl` each event
    /// becomes one line; otherwise events are dropped.
    fn channel<T: tauri::ipc::IpcResponse>(self) -> Channel<T> {
        let command = self.command;
        let jsonl = self.jsonl;
        Channel::new(move |body| {
            if jsonl && let InvokeResponseBody::Json(raw) = body {
                print_line(&event_line(command, &raw));
            }
            Ok(())
        })
    }

    fn finish(self, outcome: AppResult<Outcome>) -> i32 {
        let (line, code) = result_line(self.command, outcome);
        let text = if self.pretty && !self.jsonl {
            serde_json::to_string_pretty(&line)
        } else {
            serde_json::to_string(&line)
        }
        .unwrap_or_else(|_| "{\"type\":\"result\",\"ok\":false}".into());
        print_line(&text);
        code
    }
}

/// What a command produced, and whether its gate passed.
struct Outcome {
    result: Value,
    gate: Option<Gate>,
}

impl Outcome {
    fn plain(result: impl Serialize) -> AppResult<Self> {
        Ok(Self {
            result: to_value(result)?,
            gate: None,
        })
    }
}

#[derive(Debug, Clone, Serialize, PartialEq)]
struct Gate {
    passed: bool,
    reason: String,
}

fn to_value(v: impl Serialize) -> AppResult<Value> {
    serde_json::to_value(v).map_err(|e| AppError::Other(format!("could not write JSON: {e}")))
}

fn event_line(command: &str, raw_event: &str) -> String {
    // The event is already compact JSON, so it is spliced in rather than parsed again.
    format!(
        "{{\"type\":\"event\",\"schema\":{SCHEMA},\"command\":{},\"event\":{raw_event}}}",
        Value::from(command)
    )
}

fn result_line(command: &str, outcome: AppResult<Outcome>) -> (Value, i32) {
    match outcome {
        Ok(Outcome { result, gate }) => {
            let code = match &gate {
                Some(g) if !g.passed => EXIT_GATE,
                _ => 0,
            };
            let mut line = json!({
                "type": "result",
                "schema": SCHEMA,
                "command": command,
                "ok": true,
                "result": result,
            });
            if let Some(g) = gate {
                line["gate"] = json!(g);
            }
            (line, code)
        }
        Err(err) => (
            json!({
                "type": "result",
                "schema": SCHEMA,
                "command": command,
                "ok": false,
                "error": err.to_string(),
            }),
            EXIT_ERROR,
        ),
    }
}

/// True for `outrein help`, `--help` or `-h` with nothing after it but
/// global flags, so the banner tops the main help and not each command's.
fn is_top_level_help(args: &[OsString]) -> bool {
    let rest: Vec<&str> = args
        .iter()
        .skip(1)
        .map(|a| a.to_str().unwrap_or(""))
        .filter(|a| !matches!(*a, "--jsonl" | "--pretty"))
        .collect();
    matches!(rest.as_slice(), ["help"] | ["--help"] | ["-h"])
}

/// The logo above the main help, when stdout is a terminal.
fn print_help_banner() {
    use std::io::IsTerminal;
    if !std::io::stdout().is_terminal() {
        return;
    }
    let style = crate::art::Style::detect(true, crate::art::Fd::Stdout);
    print_line(&crate::art::render(crate::art::Piece::Logo, &style));
}

/// `outrein art`: prints to stdout, coloured only on a terminal.
fn run_art(cmd: &ArtCmd) -> i32 {
    use crate::art::{Fd, Piece, Style, render};
    use std::io::IsTerminal;
    let mut style = Style::detect(std::io::stdout().is_terminal(), Fd::Stdout);
    if cmd.ascii {
        style.unicode = false;
    }
    if let Some(width) = cmd.width {
        style.width = width;
    }
    let pieces: Vec<Piece> = match cmd.piece {
        Some(piece) => vec![piece],
        None => Piece::ALL
            .into_iter()
            .filter(|p| *p != Piece::Logo)
            .collect(),
    };
    let text: Vec<String> = pieces.iter().map(|p| render(*p, &style)).collect();
    let mut out = std::io::stdout().lock();
    let _ = write!(out, "{}", text.join("\n"));
    let _ = out.flush();
    0
}

fn print_line(text: &str) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{text}");
    let _ = out.flush();
}

fn print_cli_report(report: crate::cli_install::CliReport) -> i32 {
    for line in &report.lines {
        print_line(line);
    }
    if report.ok { 0 } else { EXIT_ERROR }
}

fn gallery_dir(dir: Option<&std::path::Path>) -> PathBuf {
    dir.map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("gallery"))
}

fn finish_gallery(result: AppResult<crate::recipe_gallery::GalleryIndex>) -> i32 {
    match result {
        Ok(index) => {
            print_line(&format!(
                "Gallery is valid: {} recipe{}.",
                index.recipes.len(),
                if index.recipes.len() == 1 { "" } else { "s" }
            ));
            0
        }
        Err(err) => {
            eprintln!("{err}");
            EXIT_ERROR
        }
    }
}

fn run_cli(args: Vec<OsString>) -> i32 {
    let args_for_help = args.clone();
    let cli = match Cli::try_parse_from(args) {
        Ok(cli) => cli,
        Err(err) => {
            // --help and --version land here too and exit 0.
            if err.kind() == clap::error::ErrorKind::DisplayHelp
                && is_top_level_help(&args_for_help)
            {
                print_help_banner();
            }
            let _ = err.print();
            return err.exit_code();
        }
    };
    if let Command::Art(cmd) = &cli.command {
        return run_art(cmd);
    }
    if let Command::InstallCli { user } = &cli.command {
        return print_cli_report(crate::cli_install::headless_install(*user));
    }
    if matches!(cli.command, Command::UninstallCli) {
        return print_cli_report(crate::cli_install::headless_uninstall());
    }
    if let Command::Recipe(RecipeCmd::GalleryBuild { dir }) = &cli.command {
        return finish_gallery(crate::recipe_gallery::build(&gallery_dir(dir.as_deref())));
    }
    if let Command::Recipe(RecipeCmd::GalleryCheck { dir }) = &cli.command {
        return finish_gallery(crate::recipe_gallery::check(&gallery_dir(dir.as_deref())));
    }
    let command = match &cli.command {
        Command::Run(_) => "run",
        Command::Goal(_) => "goal",
        Command::Probes(_) => "probes",
        Command::Lab(_) => "lab",
        Command::Card(_) => "card",
        Command::List { .. } => "list",
        Command::Transcript { .. } => "transcript",
        Command::Skills(_) => "skills",
        Command::Plugins(_) => "plugins",
        Command::Sleep(_) => "sleep",
        Command::Wiki(_) => "wiki",
        Command::Ratchet(_) => "ratchet",
        Command::Fitness(_) => "fitness",
        Command::Prove(_) => "prove",
        Command::Kits(_) => "kits",
        Command::Route(_) => "route",
        Command::Listen(_) => "listen",
        Command::Companion => "companion",
        Command::Note { .. } | Command::Answer { .. } => "note",
        Command::Import(_) => "import",
        Command::Recipe(_) => "recipe",
        Command::Backup(_) => "backup",
        Command::InstallCli { .. } => "install-cli",
        Command::UninstallCli => "uninstall-cli",
        Command::Art(_) => "art",
    };
    let out = Out {
        jsonl: cli.jsonl,
        pretty: cli.pretty,
        command,
    };
    let dir = match cli
        .data_dir
        .clone()
        // The variable from before the rename from OpenHarness.
        .or_else(|| std::env::var_os("OPENHARNESS_DATA_DIR").map(PathBuf::from))
        .or_else(default_data_dir)
    {
        Some(dir) => dir,
        None => {
            return out.finish(Err(AppError::Other(
                "could not find the app data folder; pass --data-dir".into(),
            )));
        }
    };
    // A hook waits for this, so it doesn't open the data.
    if let Command::Note { from, pid } = &cli.command {
        // A hook must not fail, so a number that isn't one is let go.
        let pid = pid.as_deref().and_then(|p| p.parse().ok());
        crate::roost::notes::take(&dir, from, pid, std::io::stdin());
        return 0;
    }
    if let Command::Answer { from } = &cli.command {
        if from == crate::roost::notes::CLAUDE {
            crate::roost::answer::wait(&dir, std::io::stdin(), std::io::stdout());
        }
        return 0;
    }
    // The fitness harness runs a tune-lane candidate with its settings in a
    // file; only settings the tune lane may change are taken from it.
    let overlaid = crate::ratchet::install_overlay_from_env();
    if overlaid > 0 {
        eprintln!(
            "outrein: {overlaid} settings from {}",
            crate::fitness::OVERLAY_ENV
        );
    }
    // Code cycles build and test in worktrees; one shared target folder
    // keeps each from compiling everything again. Set before any thread
    // starts, so the Goal's own commands (cargo test) share it too.
    if matches!(cli.command, Command::Ratchet(RatchetCmd::Run { .. }))
        && std::env::var_os("CARGO_TARGET_DIR").is_none()
    {
        let target = crate::ratchet::target_dir(&dir);
        // SAFETY: single-threaded here; the runtime is built below.
        unsafe { std::env::set_var("CARGO_TARGET_DIR", &target) };
    }
    if matches!(cli.command, Command::Companion) {
        // SAFETY: single-threaded here; the runtime is built below.
        unsafe { std::env::set_var(crate::llamaengine::SIDE_ENGINE, crate::companion::SIDE) };
    }
    crate::activity::in_terminal(&dir);
    let state = match AppState::open(dir) {
        Ok(state) => state,
        Err(err) => {
            return out.finish(Err(AppError::Other(format!(
                "could not open the app data: {err}"
            ))));
        }
    };
    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(err) => return out.finish(Err(AppError::Other(err.to_string()))),
    };
    let outcome = runtime.block_on(dispatch(&state, cli.command, out));
    let code = out.finish(outcome);
    runtime.block_on(stop_mcp(&state));
    code
}

/// The folder Tauri's `app_data_dir()` resolves to for this app.
fn default_data_dir() -> Option<PathBuf> {
    crate::runtime::default_data_dir()
}

fn read_files(paths: &[PathBuf]) -> AppResult<Vec<crate::attach::Attachment>> {
    let files = paths
        .iter()
        .map(|path| {
            let bytes = std::fs::read(path)
                .map_err(|e| AppError::Other(format!("couldn't read {}: {e}", path.display())))?;
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| path.display().to_string());
            crate::attach::read(&name, &bytes)
        })
        .collect::<AppResult<Vec<_>>>()?;
    crate::attach::check(&files)?;
    Ok(files)
}

async fn run_route(state: &AppState, cmd: RouteCmd) -> AppResult<Outcome> {
    if cmd.notes {
        return Outcome::plain(crate::auto::notes(&state.db.lock().unwrap())?);
    }
    let files = read_files(&cmd.files)?;
    let ask = crate::auto::Ask {
        conversation: cmd.chat.as_deref(),
        content: cmd.message.as_deref().unwrap_or_default(),
        images: usize::from(cmd.image),
        files: &files,
        tools: !cmd.no_tools,
        kit: cmd.kit.as_deref(),
    };
    Outcome::plain(crate::auto::pick(state, &ask, cmd.care).await?)
}

async fn dispatch(state: &AppState, command: Command, out: Out) -> AppResult<Outcome> {
    match command {
        // Boxed, so the biggest command's future doesn't sit inline here.
        Command::Run(cmd) => asked(Box::pin(run_prompt(state, cmd, out))).await,
        Command::Goal(cmd) => Box::pin(run_goal(state, cmd, out)).await,
        Command::Probes(cmd) => asked(Box::pin(run_probes(state, cmd, out))).await,
        Command::Lab(cmd) => asked(Box::pin(run_lab(state, cmd, out))).await,
        Command::Card(cmd) => asked(Box::pin(run_card(state, cmd, out))).await,
        Command::List { what } => list(state, what).await,
        Command::Skills(cmd) => Box::pin(run_skills(state, cmd)).await,
        Command::Plugins(cmd) => Box::pin(run_plugins(state, cmd)).await,
        Command::Sleep(cmd) => Box::pin(run_sleep(state, cmd, out)).await,
        Command::Wiki(cmd) => run_wiki(state, cmd),
        Command::Ratchet(cmd) => Box::pin(run_ratchet(state, cmd)).await,
        Command::Fitness(cmd) => asked(Box::pin(run_fitness(state, cmd))).await,
        Command::Prove(cmd) => asked(Box::pin(run_prove(state, cmd, out))).await,
        Command::Kits(cmd) => asked(Box::pin(run_kits(state, cmd, out))).await,
        Command::Route(cmd) => Box::pin(run_route(state, cmd)).await,
        Command::Listen(cmd) => Box::pin(run_listen(state, cmd, out)).await,
        Command::Companion => Box::pin(run_companion(state)).await,
        // Handled in run_cli before the data opens.
        Command::Note { .. } | Command::Answer { .. } => {
            Err(AppError::Other("note needs no app data".into()))
        }
        Command::Import(cmd) => run_import(state, cmd),
        Command::Recipe(cmd) => run_recipe(state, cmd),
        Command::Backup(cmd) => run_backup(state, cmd).await,
        // Handled in run_cli before the data opens; nothing to do here.
        Command::InstallCli { .. } | Command::UninstallCli => {
            Err(AppError::Other("install-cli needs no app data".into()))
        }
        Command::Art(_) => Err(AppError::Other("art needs no app data".into())),
        Command::Transcript {
            conversation,
            no_tools,
            max_result,
            out,
        } => {
            let opts = crate::transcript::TranscriptOptions {
                include_tools: !no_tools,
                max_result_chars: max_result,
            };
            let t = crate::build_transcript(state, &conversation, &opts)?;
            match out {
                Some(path) => {
                    std::fs::write(&path, &t.markdown)
                        .map_err(|e| AppError::Other(format!("could not write {path}: {e}")))?;
                    Outcome::plain(json!({ "path": path, "bytes": t.markdown.len() }))
                }
                None => Outcome::plain(t),
            }
        }
    }
}

fn read_text(arg: &str) -> AppResult<String> {
    if arg == "-" {
        let mut text = String::new();
        std::io::stdin()
            .read_to_string(&mut text)
            .map_err(|e| AppError::Other(format!("could not read stdin: {e}")))?;
        Ok(text)
    } else {
        std::fs::read_to_string(arg)
            .map_err(|e| AppError::Other(format!("could not read {arg}: {e}")))
    }
}

fn find_profile(conn: &rusqlite::Connection, wanted: &str) -> AppResult<profiles::Profile> {
    profiles::list(conn)?
        .into_iter()
        .find(|p| p.id == wanted || p.name.eq_ignore_ascii_case(wanted))
        .ok_or_else(|| AppError::Other(format!("no profile with id or name `{wanted}`")))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ToolCallSummary {
    name: String,
    ok: bool,
    /// Set to Ask, and refused because of `--ask deny`.
    refused: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct RunResult {
    /// Execution ending and check evidence are distinct from transport-level `ok`.
    completion: crate::completion::Completion,
    conversation_id: String,
    model: String,
    /// The last assistant reply of the turn.
    answer: String,
    tool_calls: Vec<ToolCallSummary>,
    /// The saved harness timeline for this run, as Runs shows it.
    trace_id: Option<String>,
    tokens_per_second: Option<f64>,
    timed_out: bool,
    /// Model steps and tokens over the whole turn, from its trace.
    usage: crate::trace::Usage,
    /// Wall-clock seconds from the first model call to the end of the turn.
    seconds: f64,
    /// Set when the turn stopped without a final answer, after this many tool steps.
    #[serde(skip_serializing_if = "Option::is_none")]
    step_limit: Option<usize>,
    /// True when that stop was the loop guard, not the step limit.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    looping: bool,
    /// True when a bigger model was offered, even if the turn did not switch.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    handoff_offered: bool,
    /// What the guard saw: repeat, similar, circle, failing, malformed or runaway.
    #[serde(skip_serializing_if = "Option::is_none")]
    stuck: Option<String>,
    /// Set when the turn got stuck and a bigger model carried on. `model` is
    /// then the bigger one, and the rest of this result is about its turn,
    /// except `usage`, `seconds` and `toolCalls`, which cover both.
    #[serde(skip_serializing_if = "Option::is_none")]
    handoff: Option<HandoffResult>,
}

#[derive(Clone, Serialize)]
struct HandoffResult {
    from: String,
    to: String,
    reason: String,
    /// The stuck turn's own timeline in Runs.
    #[serde(rename = "traceId", skip_serializing_if = "Option::is_none")]
    trace_id: Option<String>,
}

async fn run_prompt(state: &AppState, cmd: RunCmd, out: Out) -> AppResult<Outcome> {
    let prompt = match cmd.prompt.as_deref() {
        None | Some("-") => read_text("-")?,
        Some(text) => text.to_string(),
    };
    if cmd
        .check
        .as_ref()
        .is_some_and(|command| command.trim().is_empty())
    {
        return Err(AppError::Other(
            "--check must name a nonempty acceptance command".into(),
        ));
    }
    if prompt.trim().is_empty() {
        return Err(AppError::Other("the prompt is empty".into()));
    }
    let workspace = match &cmd.workspace {
        Some(path) => {
            let full = std::fs::canonicalize(path)
                .map_err(|e| AppError::Other(format!("workspace {}: {e}", path.display())))?;
            if !full.is_dir() {
                return Err(AppError::Other(format!(
                    "workspace {} is not a folder",
                    full.display()
                )));
            }
            Some(full.to_string_lossy().into_owned())
        }
        None => None,
    };
    let images = cmd
        .images
        .iter()
        .map(|path| crate::vision::load_file(path))
        .collect::<AppResult<Vec<_>>>()?;
    if images.len() > crate::vision::MAX_IMAGES {
        return Err(AppError::Other(format!(
            "pass at most {} images",
            crate::vision::MAX_IMAGES
        )));
    }
    let attachments = read_files(&cmd.files)?;
    let (conversation_id, model, before) = {
        let conn = state.db.lock().unwrap();
        let profile = cmd
            .profile
            .as_deref()
            .map(|p| find_profile(&conn, p))
            .transpose()?;
        let model = cmd
            .model
            .clone()
            .or_else(|| profile.as_ref().and_then(|p| p.model.clone()))
            .ok_or_else(|| AppError::Other("pass --model, or a --profile that names one".into()))?;
        let id = match &cmd.conversation {
            Some(id) => {
                if let Some(ws) = &workspace {
                    db::set_workspace(&conn, id, Some(ws))?;
                }
                id.clone()
            }
            None => db::create_conversation(&conn, Some(model.clone()), workspace.clone())?.id,
        };
        if let Some(name) = &cmd.project {
            let project = find_project(&conn, name)?;
            crate::projects::set_chat_project(&conn, &id, Some(&project.id))?;
        }
        if let Some(p) = &profile {
            profiles::set_for_conversation(&conn, &id, Some(&p.id))?;
        }
        let places = crate::folders::Places::current(&state.data_dir);
        for dir in &cmd.add_dirs {
            let checked = crate::folders::checked(&dir.to_string_lossy(), &places)?;
            if !checked.is_dir() {
                return Err(AppError::Other(format!(
                    "--add-dir {} is not a folder",
                    dir.display()
                )));
            }
            crate::folders::add_chat(&conn, &id, &checked)?;
        }
        if let Some(plan) = cmd.plan {
            db::set_plan_first(&conn, &id, Some(plan.on()))?;
        }
        if let Some(review) = cmd.review {
            db::set_review_edits(&conn, &id, Some(review.on()))?;
        }
        let before = db::list_messages(&conn, &id)?.len();
        (id, model, before)
    };
    if !cmd.no_mcp && !cmd.no_tools {
        start_mcp(state).await;
    }
    let policy = Unattended {
        ask: match cmd.ask {
            AskArg::Allow => AskPolicy::Allow,
            AskArg::Deny => AskPolicy::Deny,
        },
        edits: match cmd.edits {
            EditsArg::Apply => EditsPolicy::Apply,
            EditsArg::Reject => EditsPolicy::Reject,
        },
    };
    let completion = Arc::new(std::sync::Mutex::new(None::<crate::completion::Completion>));
    let tps = Arc::new(std::sync::Mutex::new(None::<f64>));
    let limit = Arc::new(std::sync::Mutex::new(None::<usize>));
    let stuck = Arc::new(std::sync::Mutex::new(None::<String>));
    let handed = Arc::new(std::sync::Mutex::new(None::<HandoffResult>));
    let channel: Channel<agent::ChatEvent> = {
        let completion = completion.clone();
        let tps = tps.clone();
        let limit = limit.clone();
        let stuck = stuck.clone();
        let handed = handed.clone();
        let jsonl = out.jsonl;
        let command = out.command;
        Channel::new(move |body| {
            if let InvokeResponseBody::Json(raw) = &body {
                if let Ok(event) = serde_json::from_str::<Value>(raw)
                    && event["event"] == "finished"
                    && let Ok(value) = serde_json::from_value(event["data"]["completion"].clone())
                {
                    *completion.lock().unwrap() = Some(value);
                }
                if let Some(rate) = finished_rate(raw) {
                    *tps.lock().unwrap() = rate;
                }
                if let Some(steps) = step_limit_hit(raw) {
                    *limit.lock().unwrap() = Some(steps);
                }
                if let Some(kind) = stuck_kind(raw) {
                    *stuck.lock().unwrap() = Some(kind);
                }
                if let Some(next) = handoff_in(raw) {
                    // The bigger model starts over, so how the stuck turn
                    // ended no longer describes this run.
                    *limit.lock().unwrap() = None;
                    *stuck.lock().unwrap() = None;
                    *handed.lock().unwrap() = Some(next);
                }
                if jsonl {
                    print_line(&event_line(command, raw));
                }
            }
            Ok(())
        })
    };
    let args = agent::RunArgs {
        conversation_id: conversation_id.clone(),
        model: model.clone(),
        content: prompt,
        use_tools: !cmd.no_tools,
        images,
        attachments,
    };
    let subagents = cmd.subagents.map(Toggle::on);
    let skills = cmd.skills.map(Toggle::on);
    let web_search = cmd.web_search.map(Toggle::on);
    let memory = cmd.memory.map(Toggle::on);
    let git = cmd.git.map(Toggle::on);
    let image_gen = cmd.image_gen.map(Toggle::on);
    let image_review = cmd.image_review.map(Toggle::on);
    let commit = cmd.commit.clone();
    let max_steps = cmd.max_steps;
    let handoff = match cmd.handoff {
        Some(on) => on.on(),
        None => crate::handoff::load(&state.db.lock().unwrap())?.unattended,
    };
    // Each layer is boxed: a layer holds its inner future in both match arms,
    // so unboxed the size doubles per layer and a debug build overflows the
    // stack before the run starts.
    let run = async {
        let inner = Box::pin(async {
            match subagents {
                Some(on) => {
                    agent::with_subagents(
                        on,
                        agent::run_with_handoff(state, args, policy, handoff, &channel),
                    )
                    .await
                }
                None => agent::run_with_handoff(state, args, policy, handoff, &channel).await,
            }
        });
        let inner = Box::pin(async {
            match skills {
                Some(on) => agent::with_skills(on, inner).await,
                None => inner.await,
            }
        });
        let inner = Box::pin(async {
            match web_search {
                Some(on) => agent::with_web_search(on, inner).await,
                None => inner.await,
            }
        });
        let inner = Box::pin(async {
            match memory {
                Some(on) => agent::with_memory(on, inner).await,
                None => inner.await,
            }
        });
        let inner = Box::pin(async {
            match git {
                Some(on) => agent::with_git(on, inner).await,
                None => inner.await,
            }
        });
        let inner = Box::pin(async {
            match image_gen {
                Some(on) => agent::with_image_gen(on, inner).await,
                None => inner.await,
            }
        });
        let inner = Box::pin(async {
            match image_review {
                Some(on) => crate::imagereview::with_review(on, inner).await,
                None => inner.await,
            }
        });
        let inner = Box::pin(async {
            match max_steps {
                Some(n) => crate::steplimit::with_max_steps(n, inner).await,
                None => inner.await,
            }
        });
        match commit {
            Some(message) => agent::with_commit(message, inner).await,
            None => inner.await,
        }
    };
    let run = async {
        match &cmd.check {
            Some(command) => {
                crate::verify::with_task_check(
                    crate::verify::TaskCheck {
                        command: command.clone(),
                        retries: cmd.check_retries,
                    },
                    run,
                )
                .await
            }
            None => run.await,
        }
    };
    let started = std::time::Instant::now();
    let mut timed_out = false;
    match cmd.timeout {
        None => run.await?,
        Some(secs) => {
            tokio::pin!(run);
            tokio::select! {
                result = &mut run => result?,
                _ = tokio::time::sleep(Duration::from_secs(secs)) => {
                    timed_out = true;
                    if let Some(flag) = state.running.lock().unwrap().get(&conversation_id) {
                        flag.store(true, Ordering::SeqCst);
                    }
                    run.await?;
                }
            }
        }
    }
    let seconds = started.elapsed().as_secs_f64();
    let (messages, trace_id, usage) = {
        let conn = state.db.lock().unwrap();
        let messages = db::list_messages(&conn, &conversation_id)?;
        let trace = crate::trace::latest_for_conversation(&conn, &conversation_id)?;
        let mut usage = trace
            .as_ref()
            .map(|t| crate::trace::usage(&t.steps))
            .unwrap_or_default();
        if let (Some(handed), Some(latest)) = (handed.lock().unwrap().as_mut(), &trace)
            && let Some(first) = crate::trace::before(&conn, &conversation_id, &latest.id)?
        {
            usage.add(crate::trace::usage(&first.steps));
            handed.trace_id = Some(first.id);
        }
        (messages, trace.map(|t| t.id), usage)
    };
    let turn = messages.get(before..).unwrap_or_default();
    let answer = turn
        .iter()
        .rev()
        .find(|m| m.role == "assistant" && !m.content.trim().is_empty())
        .map(|m| m.content.clone())
        .unwrap_or_default();
    let tool_calls = turn
        .iter()
        .filter(|m| m.role == "tool")
        .map(|m| ToolCallSummary {
            name: m.tool_name.clone().unwrap_or_default(),
            ok: m.tool_ok.unwrap_or(false),
            refused: m.content.starts_with(agent::HEADLESS_REFUSAL),
        })
        .collect();
    let tokens_per_second = *tps.lock().unwrap();
    let mut completion = completion.lock().unwrap().take().unwrap_or_default();
    if timed_out {
        completion.execution = crate::completion::Execution::Cancelled;
        completion.reason = Some("The run deadline was reached.".into());
    }
    let gate = (cmd.require_verified || cmd.check.is_some()).then(|| Gate {
        passed: completion.execution == crate::completion::Execution::Finished
            && completion.verification.status == crate::completion::VerificationStatus::Passed,
        reason: completion.notice(),
    });
    let stuck = stuck.lock().unwrap().take();
    let handed = handed.lock().unwrap().take();
    let switched = handed.as_ref().is_some_and(|next| {
        db::conversation_title_model(&state.db.lock().unwrap(), &conversation_id)
            .ok()
            .flatten()
            .is_some_and(|(_, current)| current == next.to || current.ends_with(&next.to))
    });
    let mut outcome = Outcome::plain(RunResult {
        completion,
        conversation_id,
        model: if switched {
            handed.as_ref().map_or(model.clone(), |h| h.to.clone())
        } else {
            model
        },
        answer,
        tool_calls,
        trace_id,
        tokens_per_second,
        timed_out,
        usage,
        seconds: (seconds * 10.0).round() / 10.0,
        step_limit: *limit.lock().unwrap(),
        looping: stuck.is_some(),
        stuck,
        handoff_offered: handed.is_some(),
        handoff: if switched { handed } else { None },
    })?;
    outcome.gate = gate;
    Ok(outcome)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct GoalResult {
    goal: crate::goal::Goal,
    /// `git diff --stat` from where the goal started, when it has a branch.
    #[serde(skip_serializing_if = "Option::is_none")]
    diff_stat: Option<String>,
}

async fn run_goal(state: &AppState, cmd: GoalCmd, out: Out) -> AppResult<Outcome> {
    crate::art::eprint_if_tty(crate::art::Piece::Path);
    let (goal_id, model) = {
        let conn = state.db.lock().unwrap();
        let profile = cmd
            .profile
            .as_deref()
            .map(|p| find_profile(&conn, p))
            .transpose()?;
        let model = cmd
            .model
            .clone()
            .or_else(|| profile.as_ref().and_then(|p| p.model.clone()))
            .ok_or_else(|| AppError::Other("pass --model, or a --profile that names one".into()))?;
        match &cmd.resume {
            Some(id) => (crate::goal::get(&conn, id)?.id, model),
            None => {
                let objective = match cmd.objective.as_deref() {
                    None | Some("-") => read_text("-")?,
                    Some(text) => text.to_string(),
                };
                let check = cmd.check.clone().ok_or_else(|| {
                    AppError::Other(
                        "pass --check with a command that exits 0 once the goal is met".into(),
                    )
                })?;
                let workspace = cmd.workspace.as_ref().ok_or_else(|| {
                    AppError::Other("pass --workspace with the project folder".into())
                })?;
                let full = std::fs::canonicalize(workspace).map_err(|e| {
                    AppError::Other(format!("workspace {}: {e}", workspace.display()))
                })?;
                let conv = db::create_conversation(
                    &conn,
                    Some(model.clone()),
                    Some(full.to_string_lossy().into_owned()),
                )?;
                if let Some(p) = &profile {
                    profiles::set_for_conversation(&conn, &conv.id, Some(&p.id))?;
                }
                db::rename_conversation(
                    &conn,
                    &conv.id,
                    &crate::title_from(&format!("Goal: {}", crate::goal::short_title(&objective))),
                )?;
                drop(conn);
                let spec = crate::goal::GoalSpec {
                    objective,
                    check_command: check,
                    setup_command: cmd.setup.clone(),
                    max_turns: cmd.max_turns,
                    max_minutes: cmd.max_minutes,
                    max_tokens: cmd.max_tokens,
                    stuck_turns: cmd.stuck_turns,
                    check_timeout_secs: cmd.check_timeout,
                    plan_first: cmd.plan.on(),
                    self_review: cmd.self_review.on(),
                    allow_ask: cmd.ask == AskArg::Allow,
                    worktree: !cmd.in_place,
                    folder: None,
                    protected: Vec::new(),
                    keep_passing: false,
                };
                (crate::goal::create(state, &conv.id, spec)?.id, model)
            }
        }
    };
    if !cmd.no_mcp {
        start_mcp(state).await;
    }
    let jsonl = out.jsonl;
    let command = out.command;
    let emit: crate::goal::Emit = Arc::new(move |value: Value| {
        if jsonl {
            print_line(&event_line(command, &value.to_string()));
        }
    });
    let more = cmd.resume.is_some().then_some(cmd.max_turns);
    let (chat, title) = {
        let goal = crate::goal::get(&state.db.lock().unwrap(), &goal_id)?;
        (
            goal.conversation_id,
            crate::goal::short_title(&goal.spec.objective),
        )
    };
    let stop = chat.clone();
    let _listed = crate::activity::begin(crate::activity::Kind::Goal, title)
        .chat(&chat)
        .model(&model)
        .stop_with(move || {
            crate::goal::request_stop(&stop);
        });
    let goal = crate::goal::run(
        state,
        &goal_id,
        crate::goal::RunOptions {
            model,
            plan_by_person: false,
            more_turns: more,
        },
        emit,
    )
    .await?;
    let diff_stat = crate::goal::diff(&goal).ok().map(|d| d.stat);
    let passed = goal.status == crate::goal::GoalStatus::Passed;
    let reason = goal.reason.clone().unwrap_or_default();
    Ok(Outcome {
        result: to_value(GoalResult { goal, diff_stat })?,
        gate: Some(Gate { passed, reason }),
    })
}

/// Reads the step count from a `stepLimit` chat event, if `raw` is one.
fn step_limit_hit(raw: &str) -> Option<usize> {
    if !raw.contains("\"stepLimit\"") {
        return None;
    }
    let value: Value = serde_json::from_str(raw).ok()?;
    (value["event"] == "stepLimit")
        .then(|| value["data"]["steps"].as_u64())
        .flatten()
        .map(|n| n as usize)
}

/// Reads why the guard stopped the turn from a `stepLimit` chat event.
/// The bigger model a stuck turn is about to hand over to.
fn handoff_in(raw: &str) -> Option<HandoffResult> {
    if !raw.contains("\"handoff\"") {
        return None;
    }
    let value: Value = serde_json::from_str(raw).ok()?;
    if value["event"] != "handoff" {
        return None;
    }
    let text = |key: &str| value["data"]["handoff"][key].as_str().map(str::to_string);
    Some(HandoffResult {
        from: text("from")?,
        to: text("to")?,
        reason: text("reason")?,
        trace_id: None,
    })
}

fn stuck_kind(raw: &str) -> Option<String> {
    step_limit_hit(raw)?;
    let value: Value = serde_json::from_str(raw).ok()?;
    value["data"]["stuck"]["kind"].as_str().map(str::to_string)
}

/// Reads `tokensPerSecond` from a `finished` chat event, if `raw` is one.
fn finished_rate(raw: &str) -> Option<Option<f64>> {
    if !raw.contains("\"finished\"") {
        return None;
    }
    let value: Value = serde_json::from_str(raw).ok()?;
    (value["event"] == "finished").then(|| value["data"]["tokensPerSecond"].as_f64())
}

/// Picks probe ids from `--probe`, `--pack` and `--all`, keeping the order the
/// probes are installed in and dropping repeats.
fn pick_probes(
    origins: &[probes::ProbeOrigin],
    ids: &[String],
    packs: &[String],
    all: bool,
) -> AppResult<Vec<String>> {
    if !all && ids.is_empty() && packs.is_empty() {
        return Err(AppError::Other(
            "pick probes with --probe, --pack or --all".into(),
        ));
    }
    for id in ids {
        if !origins.iter().any(|o| &o.probe.id == id) {
            return Err(AppError::Other(format!("no enabled probe with id `{id}`")));
        }
    }
    for pack in packs {
        if !origins
            .iter()
            .any(|o| o.pack_name.eq_ignore_ascii_case(pack))
        {
            return Err(AppError::Other(format!("no enabled pack named `{pack}`")));
        }
    }
    let picked = origins
        .iter()
        .filter(|o| {
            all || ids.contains(&o.probe.id)
                || packs.iter().any(|p| o.pack_name.eq_ignore_ascii_case(p))
        })
        .map(|o| o.probe.id.clone())
        .fold(Vec::<String>::new(), |mut acc, id| {
            if !acc.contains(&id) {
                acc.push(id);
            }
            acc
        });
    Ok(picked)
}

fn pass_rate_gate(results: &[(bool, f64)], min: f64) -> Gate {
    let total = results.len();
    let passed = results.iter().filter(|(ok, _)| *ok).count();
    let rate = if total == 0 {
        0.0
    } else {
        passed as f64 / total as f64
    };
    Gate {
        passed: rate >= min,
        reason: format!(
            "{passed} of {total} passed ({:.0}%), minimum {:.0}%",
            rate * 100.0,
            min * 100.0
        ),
    }
}

/// A flag that Control-C sets, for work that stops cleanly.
fn stop_on_ctrl_c() -> Arc<std::sync::atomic::AtomicBool> {
    let cancel = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let flag = cancel.clone();
    tokio::spawn(async move {
        if tokio::signal::ctrl_c().await.is_ok() {
            flag.store(true, Ordering::SeqCst);
        }
    });
    cancel
}

async fn run_probes(state: &AppState, cmd: ProbesCmd, out: Out) -> AppResult<Outcome> {
    if let Some(min) = cmd.min_pass_rate
        && !(0.0..=1.0).contains(&min)
    {
        return Err(AppError::Other(
            "--min-pass-rate is a share from 0 to 1".into(),
        ));
    }
    let origins = crate::probe_origins(state)?;
    let ids = pick_probes(&origins, &cmd.probes, &cmd.packs, cmd.all)?;
    let cancel = stop_on_ctrl_c();
    let Some(session) =
        crate::execute_probes(state, ids, cmd.models, &out.channel(), cancel).await?
    else {
        return Outcome::plain(json!({ "session": null, "card": null, "cancelled": true }));
    };
    let card = if cmd.save_card {
        let card = cards::from_probe_session(&session);
        cards::insert_card(&state.db.lock().unwrap(), &card)?;
        Some(card)
    } else {
        None
    };
    let gate = cmd.min_pass_rate.map(|min| {
        let scores: Vec<_> = session
            .results
            .iter()
            .map(|r| (r.passed, r.score))
            .collect();
        pass_rate_gate(&scores, min)
    });
    Ok(Outcome {
        result: json!({ "session": session, "card": card, "cancelled": false }),
        gate,
    })
}

async fn run_lab(state: &AppState, cmd: LabCmd, out: Out) -> AppResult<Outcome> {
    let experiment = match (&cmd.source.spec, &cmd.source.rerun) {
        (Some(file), _) => {
            let spec: lab::LabSpec = serde_json::from_str(&read_text(file)?)
                .map_err(|e| AppError::Other(format!("could not read the Lab spec: {e}")))?;
            crate::execute_lab(state, spec, &out.channel(), stop_on_ctrl_c()).await?
        }
        (None, Some(id)) => {
            crate::rerun_lab_with(state, id.clone(), &out.channel(), stop_on_ctrl_c()).await?
        }
        (None, None) => return Err(AppError::Other("pass --spec or --rerun".into())),
    };
    let Some(experiment) = experiment else {
        return Outcome::plain(json!({ "experiment": null, "card": null, "cancelled": true }));
    };
    let card = if cmd.save_card {
        let card = cards::from_experiment(&experiment);
        cards::insert_card(&state.db.lock().unwrap(), &card)?;
        Some(card)
    } else {
        None
    };
    Outcome::plain(json!({ "experiment": experiment, "card": card, "cancelled": false }))
}

async fn run_card(state: &AppState, cmd: CardCmd, out: Out) -> AppResult<Outcome> {
    match cmd {
        CardCmd::Rerun {
            id,
            fail_on_difference,
        } => {
            // Set by Stop in Running now. Control-C still ends the command at once.
            let cancel = Arc::new(std::sync::atomic::AtomicBool::new(false));
            let Some(report) =
                crate::rerun_card_with(state, &id, &out.channel(), &out.channel(), cancel).await?
            else {
                return Outcome::plain(json!({ "cancelled": true }));
            };
            let gate = fail_on_difference.then(|| difference_gate(&report.comparison));
            Ok(Outcome {
                result: to_value(&report)?,
                gate,
            })
        }
        CardCmd::Export { id } => {
            let card = cards::get_card(&state.db.lock().unwrap(), &id)?;
            let text = cards::export_json(&card).map_err(AppError::Other)?;
            let value: Value = serde_json::from_str(&text)
                .map_err(|e| AppError::Other(format!("could not read the card back: {e}")))?;
            Outcome::plain(value)
        }
        CardCmd::Import { file } => {
            let mut card = cards::parse_card(&read_text(&file)?).map_err(AppError::Other)?;
            card.id = uuid::Uuid::new_v4().to_string();
            cards::insert_card(&state.db.lock().unwrap(), &card)?;
            Outcome::plain(card)
        }
    }
}

fn difference_gate(comparison: &cards::Comparison) -> Gate {
    let flipped: Vec<String> = comparison
        .rows
        .iter()
        .filter(|row| row.relation == "different")
        .map(|row| format!("{} on {}", row.label, row.model))
        .collect();
    if flipped.is_empty() {
        Gate {
            passed: true,
            reason: "every result kept its pass or fail".into(),
        }
    } else {
        Gate {
            passed: false,
            reason: format!("{} flipped: {}", flipped.len(), flipped.join("; ")),
        }
    }
}

async fn run_sleep(state: &AppState, cmd: SleepCmd, out: Out) -> AppResult<Outcome> {
    // A plate on stderr while the night runs, as the app's Sleep screen shows one.
    crate::art::eprint_if_tty(crate::art::Piece::Dreaming);
    if !cmd.dry_run {
        if cmd.from.is_some()
            || cmd.raw
            || cmd.no_verify
            || cmd.window.is_some()
            || cmd.max_chats.is_some()
            || cmd.incremental
        {
            return Err(AppError::Other(
                "--from, --raw, --no-verify, --window, --max-chats and --incremental only work with --dry-run"
                    .into(),
            ));
        }
        let project_ids = {
            let conn = state.db.lock().unwrap();
            cmd.projects
                .iter()
                .map(|p| find_project(&conn, p).map(|p| p.id))
                .collect::<AppResult<Vec<_>>>()?
        };
        let start = crate::night::StartOptions {
            model: Some(cmd.model),
            max_minutes: cmd.max_minutes,
            projects: project_ids,
            force: true,
            allow_battery: true,
            trigger: Some("headless".into()),
            since: cmd.since.clone(),
            verify_model: cmd.verify_model.clone(),
            digest_model: cmd.digest_model.clone(),
            embed_model: cmd.embed_model.clone(),
        };
        let jsonl = out.jsonl;
        let command = out.command;
        let emit = move |s: &crate::night::Status| {
            if jsonl {
                print_line(&event_line(
                    command,
                    &serde_json::to_string(s).unwrap_or_default(),
                ));
            }
        };
        let listed = Arc::new(
            crate::activity::begin(crate::activity::Kind::Sleep, "Sleep").stop_with(|| {
                crate::night::wake();
            }),
        );
        let emit = {
            let listed = listed.clone();
            move |s: &crate::night::Status| {
                listed.detail(s.detail.clone().unwrap_or_default());
                if let (Some(n), Some(of)) = (s.n, s.of) {
                    listed.progress(n as u64, of as u64);
                }
                emit(s);
            }
        };
        let night = crate::night::run(state, start, &emit).await?;
        let detail = crate::night::night_detail(&state.db.lock().unwrap(), &night.id)?;
        return Outcome::plain(detail);
    }
    let since = crate::sleep::since_from(cmd.since.as_deref(), cmd.days);
    let opts = crate::sleep::Options {
        model: cmd.model,
        verify_model: cmd.verify_model,
        since: Some(since),
        projects: cmd.projects,
        max_chats: cmd.max_chats,
        max_minutes: cmd.max_minutes,
        include_scratch: !cmd.no_scratch,
        verify: !cmd.no_verify,
        window: cmd.window,
        raw: cmd.raw,
        digest_model: cmd.digest_model,
        embed_model: cmd.embed_model.filter(|m| !m.eq_ignore_ascii_case("off")),
        incremental: cmd.incremental,
        ..Default::default()
    };
    let inputs = match &cmd.from {
        Some(file) => {
            let mut inputs: crate::sleep::Inputs = serde_json::from_str(&read_text(file)?)
                .map_err(|e| AppError::Other(format!("{file} is not sleep input JSON: {e}")))?;
            if let Some(n) = opts.max_chats {
                inputs.chats.truncate(n);
            }
            inputs
        }
        None => {
            let conn = state.db.lock().unwrap();
            crate::sleep::gather(&conn, &state.data_dir, &opts)?
        }
    };
    let jsonl = out.jsonl;
    let command = out.command;
    let progress = move |v: Value| {
        if jsonl {
            print_line(&event_line(command, &v.to_string()));
        }
    };
    let report = crate::sleep::dry_run(state, inputs, &opts, &progress).await?;
    if cmd.from.is_none() {
        crate::sleep::save_last(&state.db.lock().unwrap(), &report)?;
    }
    Outcome::plain(report)
}

/// A project by id, or by name (case ignored).
fn find_project(conn: &rusqlite::Connection, name: &str) -> AppResult<crate::projects::Project> {
    let all = crate::projects::list(conn)?;
    all.iter()
        .find(|p| p.id == name)
        .or_else(|| {
            all.iter()
                .find(|p| p.name.eq_ignore_ascii_case(name.trim()))
        })
        .cloned()
        .ok_or_else(|| AppError::Other(format!("no project `{name}`; `list projects` shows them")))
}

/// Asks one question on the terminal. An empty line takes the first
/// suggestion; a number picks that suggestion.
fn ask_line(question: &str, hint: &str, suggestions: &[String]) -> AppResult<String> {
    use std::io::Write;
    let mut err = std::io::stderr();
    let _ = writeln!(err, "\n{question}");
    if !hint.is_empty() {
        let _ = writeln!(err, "  {hint}");
    }
    for (i, s) in suggestions.iter().enumerate() {
        let _ = writeln!(err, "  {}. {s}", i + 1);
    }
    let _ = write!(err, "> ");
    let _ = err.flush();
    let mut line = String::new();
    std::io::stdin()
        .read_line(&mut line)
        .map_err(|e| AppError::Other(format!("could not read the answer: {e}")))?;
    let line = line.trim();
    if line.is_empty() {
        return Ok(suggestions.first().cloned().unwrap_or_default());
    }
    if let Ok(n) = line.parse::<usize>()
        && n >= 1
        && n <= suggestions.len()
    {
        return Ok(suggestions[n - 1].clone());
    }
    Ok(line.to_string())
}

fn ratchet_view(r: &crate::charter::Ratchet) -> Value {
    json!({
        "state": r.state,
        "version": r.version,
        "runnable": crate::charter::runnable(r),
        "flags": r.flags,
        "draftedBy": r.drafted_by,
        "charter": r.charter,
        "markdown": r.charter.as_ref().map(|c| crate::charter::render(c, r)),
    })
}

async fn run_ratchet(state: &AppState, cmd: RatchetCmd) -> AppResult<Outcome> {
    use crate::charter;
    let project_id = |name: &str| find_project(&state.db.lock().unwrap(), name).map(|p| p.id);
    match cmd {
        RatchetCmd::Charter {
            project,
            model,
            rough,
            answers,
            approve,
        } => {
            let id = project_id(&project)?;
            let scripted: Option<Value> = match &answers {
                Some(path) => Some(
                    serde_json::from_str(&read_text(&path.to_string_lossy())?)
                        .map_err(|e| AppError::Other(format!("--answers is not JSON: {e}")))?,
                ),
                None => None,
            };
            let rough = match rough.or_else(|| {
                scripted
                    .as_ref()
                    .and_then(|v| v["rough"].as_str().map(str::to_string))
            }) {
                Some(r) => r,
                None => ask_line(
                    "What should Outrein keep improving? Say it roughly.",
                    "",
                    &[],
                )?,
            };
            eprintln!("Thinking of suggestions…");
            let mut r = asked(charter::begin(state, &id, &rough, model.clone())).await?;
            for (i, q) in charter::QUESTIONS.iter().enumerate() {
                let text = match scripted.as_ref().and_then(|v| v["answers"][i].as_str()) {
                    Some(a) => a.to_string(),
                    None => ask_line(q.text, q.hint, &r.interview.suggestions[i])?,
                };
                r = charter::answer_saved(state, &id, i, &text)?;
            }
            eprintln!("Drafting the charter…");
            let models: Vec<String> = crate::models_with_runtime(state)
                .await
                .map(|l| l.models.into_iter().map(|m| m.key).collect())
                .unwrap_or_default();
            let mut r = asked(charter::draft_saved(state, &id, model, &models)).await?;
            if approve {
                r = charter::approve_saved(state, &id)?;
            }
            if let Some(c) = &r.charter {
                eprintln!("\n{}", charter::render(c, &r));
            }
            for f in &r.flags {
                eprintln!("{}: {}", f.level, f.text);
            }
            Outcome::plain(ratchet_view(&r))
        }
        RatchetCmd::Show { project } => {
            let id = project_id(&project)?;
            let r = charter::load(state, &id)?.ok_or_else(|| {
                AppError::Other("no charter yet; `ratchet charter PROJECT` starts one".into())
            })?;
            Outcome::plain(ratchet_view(&r))
        }
        RatchetCmd::Approve { project } => {
            let id = project_id(&project)?;
            Outcome::plain(ratchet_view(&charter::approve_saved(state, &id)?))
        }
        RatchetCmd::Backlog { project, collect } => {
            let id = project_id(&project)?;
            let conn = state.db.lock().unwrap();
            if collect {
                Outcome::plain(crate::ratchet_backlog::collect_saved(&conn, &id)?)
            } else {
                Outcome::plain(crate::ratchet_backlog::show(&conn, &id)?)
            }
        }
        RatchetCmd::Add {
            project,
            title,
            lane,
            why,
            check,
            files,
        } => {
            let id = project_id(&project)?;
            let input = crate::ratchet_backlog::Input {
                title,
                lane,
                why,
                check,
                files,
                ..Default::default()
            };
            Outcome::plain(crate::ratchet_backlog::add_saved(
                &state.db.lock().unwrap(),
                &id,
                input,
            )?)
        }
        RatchetCmd::Item { id, action, note } => {
            let conn = state.db.lock().unwrap();
            if action == "delete" {
                crate::ratchet_backlog::remove(&conn, &id)?;
                Outcome::plain(json!({ "deleted": id }))
            } else {
                Outcome::plain(crate::ratchet_backlog::act_saved(
                    &conn, &id, &action, note,
                )?)
            }
        }
        RatchetCmd::Run {
            project,
            cycles,
            hours,
            tier,
            repeat,
            bench,
        } => {
            let id = project_id(&project)?;
            let opts = crate::ratchet::RunOptions {
                max_cycles: cycles.max(1),
                hours,
                tier,
                repeat: repeat.max(1),
                bin: None,
                bench,
            };
            let dir = state.data_dir.clone();
            let _listed = crate::activity::begin(crate::activity::Kind::Ratchet, "Ratchet")
                .project(&id)
                .stop_with(move || {
                    let _ = crate::ratchet::request_stop(&dir);
                });
            Outcome::plain(crate::ratchet::run(state, &id, opts).await?)
        }
        RatchetCmd::Stop => {
            crate::ratchet::request_stop(&state.data_dir)?;
            Outcome::plain(json!({ "stopRequested": true }))
        }
        RatchetCmd::Status { project } => {
            let id = project_id(&project)?;
            Outcome::plain(crate::ratchet::status(state, &id)?)
        }
        RatchetCmd::Log { project, cycle } => {
            let id = project_id(&project)?;
            let all = crate::ratchet::cycles(&state.db.lock().unwrap(), &id)?;
            let c = all
                .into_iter()
                .find(|c| cycle.as_ref().is_none_or(|want| *want == c.id))
                .ok_or_else(|| AppError::Other("No such cycle in that project.".into()))?;
            let lines = crate::ratchet_log::read(&state.data_dir, &c.id);
            Outcome::plain(json!({
                "cycle": c.id,
                "itemTitle": c.item_title,
                "status": c.status,
                "log": lines,
            }))
        }
        RatchetCmd::Digest { project, days } => {
            let id = project_id(&project)?;
            Outcome::plain(crate::ratchet::digest(
                &state.db.lock().unwrap(),
                &state.data_dir,
                &id,
                days,
            )?)
        }
        RatchetCmd::Nightly { project, state: on } => {
            let id = project_id(&project)?;
            let on = match on.as_str() {
                "on" => true,
                "off" => false,
                other => {
                    return Err(AppError::Other(format!("Say on or off, not {other}.")));
                }
            };
            let conn = state.db.lock().unwrap();
            crate::ratchet::set_nightly(&conn, &id, on)?;
            let plan = crate::charter::get(&conn, &id)?
                .and_then(|r| r.charter)
                .map(|c| crate::ratchet::night_plan(&conn, &id, &c))
                .transpose()?;
            Outcome::plain(json!({ "project": id, "nightly": on, "plan": plan }))
        }
        RatchetCmd::Apply { cycle } => Outcome::plain(crate::ratchet::apply_saved(state, &cycle)?),
        RatchetCmd::Discard { cycle } => {
            Outcome::plain(crate::ratchet::discard_saved(state, &cycle)?)
        }
        RatchetCmd::Detect { project } => {
            let id = project_id(&project)?;
            Outcome::plain(crate::ratchet_project::detect_saved(state, &id)?)
        }
        RatchetCmd::Measure { project } => {
            let id = project_id(&project)?;
            Outcome::plain(crate::ratchet_project::measure_saved(state, &id)?)
        }
        RatchetCmd::Ideas { project } => {
            let id = project_id(&project)?;
            Outcome::plain(crate::ratchet::suggest_ideas(state, &id).await?)
        }
        RatchetCmd::Reset { project } => {
            let id = project_id(&project)?;
            charter::remove(&state.db.lock().unwrap(), &id)?;
            Outcome::plain(json!({ "reset": id }))
        }
    }
}

/// One kit job through `run`, in a chat the caller made and will delete.
/// Extras are off, as in the bench, so a try depends on the model and the
/// agent loop. Returns the same result `outrein run` prints.
pub(crate) async fn run_job(
    state: &AppState,
    conversation: &str,
    model: &str,
    prompt: &str,
    image: Option<&std::path::Path>,
    max_steps: u32,
    timeout: u64,
) -> AppResult<Value> {
    let steps = max_steps.to_string();
    let secs = timeout.to_string();
    let mut args: Vec<OsString> = [
        "outrein",
        "run",
        "--conversation",
        conversation,
        "--model",
        model,
        "--ask",
        "allow",
        "--no-mcp",
        "--max-steps",
        &steps,
        "--timeout",
        &secs,
    ]
    .iter()
    .map(OsString::from)
    .collect();
    for extra in [
        "--memory",
        "--skills",
        "--subagents",
        "--web-search",
        "--image-gen",
        "--git",
        "--plan",
        "--review",
        "--handoff",
    ] {
        args.extend([extra.into(), "off".into()]);
    }
    if let Some(path) = image {
        args.extend(["--image".into(), path.into()]);
    }
    args.extend(["--".into(), prompt.into()]);
    let Command::Run(cmd) = Cli::try_parse_from(args)
        .map_err(|e| AppError::Other(e.to_string()))?
        .command
    else {
        return Err(AppError::Other("the job did not parse as a run".into()));
    };
    let out = Out {
        jsonl: false,
        pretty: false,
        command: "kits",
    };
    Ok(Box::pin(run_prompt(state, cmd, out)).await?.result)
}

async fn run_kits(state: &AppState, cmd: KitsCmd, out: Out) -> AppResult<Outcome> {
    let all = crate::kits::all().map_err(AppError::Other)?;
    match cmd {
        KitsCmd::List => Outcome::plain(json!(
            all.iter()
                .map(|kit| json!({
                    "id": kit.id,
                    "title": kit.title,
                    "version": kit.version,
                    "summary": kit.summary,
                    "interests": kit.interests,
                    "jobs": kit.jobs.iter().map(|job| json!({
                        "id": job.id,
                        "title": job.title,
                        "skill": job.skill,
                        "needsVision": job.image.is_some(),
                        "needsNode": job.bench.is_some(),
                    })).collect::<Vec<_>>(),
                }))
                .collect::<Vec<_>>()
        )),
        KitsCmd::Show { kit, job, attempt } => {
            let found = crate::kits::find(&kit)
                .map_err(AppError::Other)?
                .and_then(|k| k.jobs.iter().find(|j| j.id == job))
                .ok_or_else(|| {
                    AppError::Other(format!("no job {job:?} in a kit called {kit:?}"))
                })?;
            let ready = found.prepare(attempt);
            Outcome::plain(json!({
                "title": found.title,
                "skill": found.skill,
                "bench": found.bench,
                "prompt": ready.prompt,
                "files": ready.files,
                "image": found.image,
                "checks": ready.checks.iter().map(|c| &c.name).collect::<Vec<_>>(),
            }))
        }
        KitsCmd::Check => {
            let gate = crate::kits::starter().map_err(AppError::Other)?;
            let jobs: Vec<_> = all
                .iter()
                .chain([gate])
                .flat_map(|kit| kit.jobs.iter().map(move |job| (kit, job)))
                .collect();
            let found =
                crate::kits::faults_of(&jobs.iter().map(|(_, job)| *job).collect::<Vec<_>>());
            let faults: Vec<Value> = jobs
                .iter()
                .zip(found)
                .flat_map(|((kit, job), faults)| {
                    faults
                        .into_iter()
                        .map(move |fault| json!({ "kit": kit.id, "job": job.id, "fault": fault }))
                })
                .collect();
            Ok(Outcome {
                gate: Some(Gate {
                    passed: faults.is_empty(),
                    reason: format!("{} faults", faults.len()),
                }),
                result: json!({ "faults": faults }),
            })
        }
        KitsCmd::Run(cmd) => {
            let out_dir = cmd.out.unwrap_or_else(|| {
                std::env::current_dir()
                    .unwrap_or_else(|_| PathBuf::from("."))
                    .join("outrein-kits")
            });
            let cancel = Arc::new(std::sync::atomic::AtomicBool::new(false));
            let flag = cancel.clone();
            tokio::spawn(async move {
                if tokio::signal::ctrl_c().await.is_ok() {
                    eprintln!("outrein: stopping");
                    flag.store(true, Ordering::SeqCst);
                }
            });
            if cmd.attended {
                let flag = cancel.clone();
                // Its own thread: a read of standard input can't be cancelled,
                // and the runtime would wait for it on the way out.
                std::thread::spawn(move || {
                    let _ = std::io::copy(&mut std::io::stdin(), &mut std::io::sink());
                    flag.store(true, Ordering::SeqCst);
                });
            }
            let spec = crate::kitrun::Spec {
                models: cmd.models,
                kits: cmd.kits,
                jobs: cmd.jobs,
                repeats: cmd.repeats,
                out: out_dir.clone(),
                resume: !cmd.fresh,
                bench: cmd.bench,
            };
            let report = crate::kitrun::run(state, spec, cancel, move |event| {
                if out.jsonl
                    && let Ok(raw) = serde_json::to_string(&event)
                {
                    print_line(&event_line(out.command, &raw));
                }
            })
            .await?;
            Outcome::plain(json!({
                "report": out_dir.join("results.md"),
                "results": out_dir.join("results.json"),
                "cancelled": report.cancelled,
                "scores": report.scores,
                "versus": report.versus,
                "skipped": report.skipped,
            }))
        }
    }
}

async fn run_prove(state: &AppState, cmd: ProveCmd, out: Out) -> AppResult<Outcome> {
    if cmd.suite.eq_ignore_ascii_case("help") {
        let out_dir = cmd.out.clone().unwrap_or_else(|| {
            std::env::current_dir()
                .unwrap_or_else(|_| PathBuf::from("."))
                .join("outrein-prove-help")
        });
        let report = crate::help::prove_help(state, &cmd.models, &out_dir).await?;
        return Outcome::plain(json!({
            "out": out_dir,
            "report": out_dir.join("report.md"),
            "evidence": out_dir.join("evidence.json"),
            "questions": report.questions,
            "retrievalPassed": report.retrieval_passed,
            "modelNote": report.model_note,
        }));
    }
    let suite = crate::prove::Suite::parse(&cmd.suite).ok_or_else(|| {
        AppError::Other(format!(
            "unknown suite {:?}; use quick, full or help",
            cmd.suite
        ))
    })?;
    let out_dir = cmd.out.clone().unwrap_or_else(|| {
        std::env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("."))
            .join("outrein-prove")
    });
    let cancel = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let flag = cancel.clone();
    tokio::spawn(async move {
        if tokio::signal::ctrl_c().await.is_ok() {
            flag.store(true, Ordering::SeqCst);
        }
    });
    let spec = crate::prove::ProveSpec {
        models: cmd.models,
        repeats: cmd.repeats,
        suite,
        out: out_dir.clone(),
        resume: !cmd.fresh,
        skip_bench: cmd.no_bench,
    };
    let jsonl = out.jsonl;
    let command = out.command;
    let report = crate::prove::run(state, spec, cancel, move |event| {
        if jsonl && let Ok(raw) = serde_json::to_string(&event) {
            print_line(&event_line(command, &raw));
        }
    })
    .await?;
    let card = if cmd.save_card {
        let card = crate::prove::card_from_report(&report);
        cards::insert_card(&state.db.lock().unwrap(), &card)?;
        Some(card)
    } else {
        None
    };
    Outcome::plain(json!({
        "out": out_dir,
        "report": out_dir.join("report.md"),
        "evidence": out_dir.join("evidence.json"),
        "cancelled": report.cancelled,
        "models": report.models.iter().map(|model| json!({
            "model": model.model,
            "verdict": model.verdict,
        })).collect::<Vec<_>>(),
        "card": card,
    }))
}

async fn run_fitness(state: &AppState, cmd: FitnessCmd) -> AppResult<Outcome> {
    use crate::fitness;
    let metric = fitness::Metric::parse(&cmd.metric).ok_or_else(|| {
        AppError::Other(format!(
            "unknown metric {:?}; use pass, seconds or tokens",
            cmd.metric
        ))
    })?;
    for bin in [&cmd.baseline, &cmd.candidate] {
        if !bin.is_file() {
            return Err(AppError::Other(format!("no build at {}", bin.display())));
        }
    }
    let held_out = cmd.held_out.clone().or_else(|| {
        std::env::var_os("OUTREIN_BENCH_HELD_OUT")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    });
    if cmd.tier == 3 && held_out.is_none() {
        return Err(AppError::Other(
            "tier 3 needs held-out tasks; pass --held-out DIR".into(),
        ));
    }
    // The named folder, else here, else the bench bundled with the app.
    let root = match cmd.bench.clone() {
        Some(dir) => Some(dir),
        None => std::env::current_dir().ok(),
    };
    let bench = fitness::Bench::find(root.as_deref(), held_out)?;
    let builds = model_builds(state, &cmd.model).await;
    let tiers: Vec<fitness::Tier> = (1..=cmd.tier)
        .map(|level| fitness::tier(level, cmd.repeat))
        .collect();
    let req = fitness::Request {
        bench: &bench,
        baseline: &cmd.baseline,
        candidate: &cmd.candidate,
        models: &cmd.model,
        builds: &builds,
        tiers: &tiers,
        metric,
        use_cache: !cmd.no_cache,
        baseline_overlay: None,
        candidate_overlay: None,
        stop: None,
        progress: None,
    };
    let listed = crate::activity::begin(crate::activity::Kind::Fitness, "Comparing two builds");
    let req = fitness::Request {
        progress: Some(&|p| {
            if let fitness::Progress::Start {
                model,
                n,
                total,
                task,
                ..
            } = p
            {
                listed.on_model(model);
                listed.detail(task);
                listed.progress(u64::from(n.saturating_sub(1)), u64::from(total));
            }
        }),
        ..req
    };
    // The bench runs for minutes; keep the runtime's other workers free.
    let results = tokio::task::block_in_place(|| fitness::run_tiers(&state.db, &req))?;
    let last = results
        .last()
        .ok_or_else(|| AppError::Other("no tier ran".into()))?;
    let verdict = last.comparison.verdict.clone();
    // Stopping early (tier 1 rejected, or tier 2 not kept) means no keep.
    let finished = last.tier.level == cmd.tier;
    let passed = verdict.keep && finished;
    let reason = format!("tier {}: {}", last.tier.level, verdict.text);
    Ok(Outcome {
        result: json!({ "tiers": to_value(&results)?, "verdict": verdict }),
        gate: Some(Gate { passed, reason }),
    })
}

/// Size and date of each named model, so a re-pulled model isn't served
/// another build's cached results. Unknown models get an empty string.
async fn model_builds(
    state: &AppState,
    models: &[String],
) -> std::collections::BTreeMap<String, String> {
    let list = crate::models_with_runtime(state).await.ok();
    models
        .iter()
        .map(|m| {
            let build = list
                .as_ref()
                .and_then(|l| l.models.iter().find(|e| &e.key == m || &e.name == m))
                .map(|e| format!("{}@{}", e.size, e.modified_at.clone().unwrap_or_default()))
                .unwrap_or_default();
            (m.clone(), build)
        })
        .collect()
}

fn run_wiki(state: &AppState, cmd: WikiCmd) -> AppResult<Outcome> {
    use crate::wiki;
    let conn = state.db.lock().unwrap();
    let data = &state.data_dir;
    match cmd {
        WikiCmd::On { project } => {
            let p = find_project(&conn, &project)?;
            wiki::set_enabled(&conn, data, &p.id, true)?;
            Outcome::plain(wiki::info(&conn, data, &p.id)?)
        }
        WikiCmd::Off { project } => {
            let p = find_project(&conn, &project)?;
            wiki::set_enabled(&conn, data, &p.id, false)?;
            Outcome::plain(wiki::info(&conn, data, &p.id)?)
        }
        WikiCmd::Show { project } => {
            let p = find_project(&conn, &project)?;
            Outcome::plain(wiki::info(&conn, data, &p.id)?)
        }
        WikiCmd::Read { project, page } => {
            let p = find_project(&conn, &project)?;
            let dir = wiki::dir(data, &p.id)?;
            Outcome::plain(wiki::read_page(&dir, &page).map_err(AppError::Other)?)
        }
        WikiCmd::Add { project, files } => {
            let p = find_project(&conn, &project)?;
            let dir = wiki::dir(data, &p.id)?;
            let mut added = Vec::new();
            for f in files {
                let bytes = std::fs::read(&f)
                    .map_err(|e| AppError::Other(format!("could not read {}: {e}", f.display())))?;
                let name = f
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| "source".into());
                let file = crate::attach::read(&name, &bytes)?;
                added.push(wiki::add_source(&dir, &file.name, &file.text)?);
            }
            Outcome::plain(added)
        }
    }
}

async fn run_skills(state: &AppState, cmd: SkillsCmd) -> AppResult<Outcome> {
    use crate::skillpacks;
    let existing = || crate::skills::discover(&state.db.lock().unwrap(), &state.data_dir, None);
    match cmd {
        SkillsCmd::List { workspace } => Outcome::plain(crate::skills::settings(
            &state.db.lock().unwrap(),
            &state.data_dir,
            workspace.as_deref(),
        )?),
        SkillsCmd::Add {
            source,
            only,
            dry_run,
        } => {
            let preview =
                skillpacks::preview(&state.http, &state.data_dir, &source, &existing()?).await?;
            if dry_run {
                skillpacks::discard(&state.data_dir, &preview.staging)?;
                return Outcome::plain(preview);
            }
            let picked: Vec<String> = preview
                .skills
                .iter()
                .filter(|c| {
                    if only.is_empty() {
                        c.selected
                    } else {
                        only.contains(&c.name)
                    }
                })
                .map(|c| c.name.clone())
                .collect();
            Outcome::plain(skillpacks::install(
                &state.data_dir,
                &preview.staging,
                &picked,
            )?)
        }
        SkillsCmd::Update { id } => {
            let preview =
                skillpacks::preview_update(&state.http, &state.data_dir, &id, &existing()?).await?;
            let picked: Vec<String> = preview
                .skills
                .iter()
                .filter(|c| c.selected)
                .map(|c| c.name.clone())
                .collect();
            Outcome::plain(skillpacks::install(
                &state.data_dir,
                &preview.staging,
                &picked,
            )?)
        }
        SkillsCmd::Remove { id } => {
            skillpacks::remove(&state.data_dir, &id)?;
            Outcome::plain(serde_json::json!({ "removed": id }))
        }
        SkillsCmd::Mode { name, mode } => {
            crate::skills::set_invocation(&state.db.lock().unwrap(), &name, &mode)?;
            Outcome::plain(serde_json::json!({ "name": name, "mode": mode }))
        }
    }
}

/// Project names or ids into ids.
fn project_ids(state: &AppState, names: &[String]) -> AppResult<Vec<String>> {
    let conn = state.db.lock().unwrap();
    names
        .iter()
        .map(|n| find_project(&conn, n).map(|p| p.id))
        .collect()
}

async fn run_plugins(state: &AppState, cmd: PluginsCmd) -> AppResult<Outcome> {
    use crate::plugins;
    let dir = &state.data_dir;
    match cmd {
        PluginsCmd::List => {
            let out: Vec<Value> = plugins::list(dir)
                .into_iter()
                .map(|inst| {
                    let plugin = plugins::load(dir, &inst);
                    let (skills, servers): (Vec<String>, Vec<Value>) = match &plugin {
                        Ok(p) => (
                            p.skills.iter().map(|s| s.name.clone()).collect(),
                            p.servers
                                .iter()
                                .map(|s| {
                                    serde_json::json!({
                                        "name": s.name,
                                        "runs": s.runs,
                                        "on": inst.approved(s),
                                        "changed": inst.changed(s),
                                    })
                                })
                                .collect(),
                        ),
                        Err(_) => (Vec::new(), Vec::new()),
                    };
                    let (agents, hooks) = match &plugin {
                        Ok(p) => (
                            p.agents
                                .iter()
                                .map(|a| format!("{}:{}", inst.id, a.name))
                                .collect::<Vec<_>>(),
                            serde_json::json!({
                                "count": p.hooks.len(),
                                "on": inst.hooks_approved(p),
                                "changed": inst.hooks_changed(p),
                            }),
                        ),
                        Err(_) => (Vec::new(), Value::Null),
                    };
                    serde_json::json!({
                        "installed": inst,
                        "skills": skills,
                        "servers": servers,
                        "agents": agents,
                        "hooks": hooks,
                        "error": plugin.err().map(|e| e.to_string()),
                    })
                })
                .collect();
            Outcome::plain(out)
        }
        PluginsCmd::Add {
            source,
            servers,
            no_skills,
            no_agents,
            hooks,
            dry_run,
            set,
            projects,
        } => {
            let preview = plugins::preview(&state.http, dir, &source).await?;
            if dry_run {
                if let Some(s) = &preview.staging {
                    plugins::discard(dir, s)?;
                }
                return Outcome::plain(preview);
            }
            let servers = if servers.iter().any(|s| s == "all") {
                preview
                    .plugin
                    .servers
                    .iter()
                    .map(|s| s.name.clone())
                    .collect()
            } else {
                servers
            };
            let choice = plugins::Choice {
                skills: !no_skills,
                servers,
                agents: !no_agents,
                hooks,
                marketplace: preview.marketplace.clone(),
                config: plugin_settings(&set)?,
                scope: if projects.is_empty() {
                    None
                } else {
                    Some(plugins::Scope::Only {
                        projects: project_ids(state, &projects)?,
                    })
                },
            };
            Outcome::plain(plugins::install(
                dir,
                preview.staging.as_deref(),
                preview.local.as_deref(),
                &choice,
            )?)
        }
        PluginsCmd::Update { id } => {
            let before = plugins::get(dir, &id)?;
            let preview = plugins::preview_update(&state.http, dir, &id).await?;
            let choice = plugins::Choice {
                skills: before.skills_on,
                servers: preview.servers_on.clone(),
                agents: before.agents_on,
                hooks: preview.hooks_on,
                marketplace: before.marketplace.clone(),
                config: before.config.clone(),
                scope: Some(before.scope.clone()),
            };
            Outcome::plain(plugins::install(
                dir,
                preview.staging.as_deref(),
                preview.local.as_deref(),
                &choice,
            )?)
        }
        PluginsCmd::Configure { id, values } => {
            let inst = if values.is_empty() {
                plugins::get(dir, &id)?
            } else {
                let mut given = plugins::config_of(dir, &id)?;
                given.extend(plugin_settings(&values)?);
                plugins::configure(dir, &id, &given)?
            };
            Outcome::plain(serde_json::json!({
                "id": inst.id,
                "settings": inst.config,
                "secretsSaved": inst.secrets,
            }))
        }
        PluginsCmd::Scope { id, mode, projects } => {
            let projects = project_ids(state, &projects)?;
            let scope = match mode.as_str() {
                "everywhere" => plugins::Scope::Everywhere,
                _ if projects.is_empty() => {
                    return Err(AppError::Other(format!(
                        "`{mode}` needs at least one --project"
                    )));
                }
                "only" => plugins::Scope::Only { projects },
                _ => plugins::Scope::Except { projects },
            };
            Outcome::plain(plugins::set_scope(dir, &id, scope)?)
        }
        PluginsCmd::Cost { project, model } => {
            let project = match project {
                Some(p) => Some(find_project(&state.db.lock().unwrap(), &p)?.id),
                None => None,
            };
            start_mcp(state).await;
            let budget = crate::plugin_budget_for(state, project.as_deref(), model).await;
            stop_mcp(state).await;
            Outcome::plain(budget?)
        }
        PluginsCmd::Panels { project, html } => {
            if let Some(which) = html {
                let (id, panel) = which
                    .split_once('/')
                    .ok_or_else(|| AppError::Other("--html takes PLUGIN/PANEL".into()))?;
                return Outcome::plain(plugins::open_panel(dir, id, panel)?);
            }
            let project = match project {
                Some(p) => Some(find_project(&state.db.lock().unwrap(), &p)?.id),
                None => None,
            };
            Outcome::plain(plugins::panels(dir, project.as_deref()))
        }
        PluginsCmd::Suggest { folder, project } => {
            let project = match project {
                Some(p) => Some(find_project(&state.db.lock().unwrap(), &p)?.id),
                None => None,
            };
            Outcome::plain(plugins::suggestions(dir, &folder, project.as_deref()))
        }
        PluginsCmd::Check => Outcome::plain(plugins::check_all(&state.http, dir, true).await),
        PluginsCmd::Marketplace(cmd) => match cmd {
            MarketCmd::Add { source } => {
                Outcome::plain(crate::marketplace::add(&state.http, dir, &source).await?)
            }
            MarketCmd::List => Outcome::plain(
                crate::marketplace::list(dir)
                    .into_iter()
                    .map(|m| {
                        serde_json::json!({
                            "name": m.name,
                            "from": m.input,
                            "plugins": m.plugins.len(),
                            "refreshedAt": m.refreshed_at,
                        })
                    })
                    .collect::<Vec<_>>(),
            ),
            MarketCmd::Refresh { name } => {
                let names: Vec<String> = match name {
                    Some(n) => vec![n],
                    None => crate::marketplace::list(dir)
                        .into_iter()
                        .map(|m| m.name)
                        .collect(),
                };
                let mut out = Vec::new();
                for n in names {
                    let m = crate::marketplace::refresh(&state.http, dir, &n).await?;
                    out.push(serde_json::json!({ "name": m.name, "plugins": m.plugins.len() }));
                }
                Outcome::plain(out)
            }
            MarketCmd::Browse { name } => {
                let m = crate::marketplace::get_market(dir, &name)?;
                let installed: Vec<String> = plugins::list(dir)
                    .into_iter()
                    .filter_map(|i| i.marketplace)
                    .collect();
                Outcome::plain(
                    m.plugins
                        .iter()
                        .map(|e| {
                            let id = format!("{}@{}", e.name, m.name);
                            serde_json::json!({
                                "id": id,
                                "description": e.description,
                                "from": e.from,
                                "installed": installed.contains(&id),
                                "whyNot": e.why_not,
                            })
                        })
                        .collect::<Vec<_>>(),
                )
            }
            MarketCmd::Remove { name } => {
                crate::marketplace::remove(dir, &name)?;
                Outcome::plain(serde_json::json!({ "removed": name }))
            }
        },
        PluginsCmd::Hooks { id, state } => {
            Outcome::plain(plugins::set_hooks(dir, &id, state == "on")?)
        }
        PluginsCmd::Agents { id, state } => {
            Outcome::plain(plugins::set_agents(dir, &id, state == "on")?)
        }
        PluginsCmd::Enable { id } => Outcome::plain(plugins::set_enabled(dir, &id, true)?),
        PluginsCmd::Disable { id } => Outcome::plain(plugins::set_enabled(dir, &id, false)?),
        PluginsCmd::Server { id, server, state } => {
            Outcome::plain(plugins::set_server(dir, &id, &server, state == "on")?)
        }
        PluginsCmd::Remove { id, keep_data } => {
            plugins::remove(dir, &id, keep_data)?;
            Outcome::plain(serde_json::json!({ "removed": id }))
        }
        PluginsCmd::Validate { folder } => {
            let plugin = plugins::scan(&folder)?;
            let passed = plugin.problems.is_empty();
            Ok(Outcome {
                gate: Some(Gate {
                    passed,
                    reason: if passed {
                        "no problems".into()
                    } else {
                        plugin.problems.join("; ")
                    },
                }),
                result: to_value(plugin)?,
            })
        }
        PluginsCmd::Try {
            folder,
            server,
            set,
        } => {
            let folder = folder
                .canonicalize()
                .map_err(|e| AppError::Other(format!("{}: {e}", folder.display())))?;
            let cfg = plugins::staged_server(
                dir,
                None,
                Some(&folder.display().to_string()),
                &server,
                &plugin_settings(&set)?,
            )?;
            let trial = crate::mcp::McpManager::default();
            let started = trial.start(&cfg).await;
            let tools: Vec<Value> = trial
                .tools()
                .await
                .into_iter()
                .map(|t| serde_json::json!({ "name": t.tool_name, "description": t.description }))
                .collect();
            let stderr = trial.recent_stderr(&cfg.id);
            trial.stop(&cfg.id).await;
            Ok(Outcome {
                gate: Some(Gate {
                    passed: started.is_ok(),
                    reason: match &started {
                        Ok(()) => format!("{} tools", tools.len()),
                        Err(e) => e.to_string(),
                    },
                }),
                result: serde_json::json!({ "runs": cfg.command, "args": cfg.args, "tools": tools, "stderr": stderr }),
            })
        }
    }
}

fn run_recipe(state: &AppState, cmd: RecipeCmd) -> AppResult<Outcome> {
    match cmd {
        RecipeCmd::Export { id, path } => {
            let manifest = crate::recipe_share::export_recipe(&state.data_dir, None, &id, &path)?;
            Outcome::plain(manifest)
        }
        RecipeCmd::Import {
            path,
            dry_run,
            replace,
            keep_both,
        } => {
            if dry_run {
                let preview = crate::recipe_share::preview_file(&state.data_dir, &path)?;
                return Outcome::plain(preview);
            }
            if replace && keep_both {
                return Err(AppError::Other(
                    "Pass --replace or --keep-both, not both.".into(),
                ));
            }
            let choice = if replace {
                Some(crate::recipe_share::CollisionChoice::Replace)
            } else if keep_both {
                Some(crate::recipe_share::CollisionChoice::KeepBoth)
            } else {
                None
            };
            let recipe = crate::recipe_share::import_file(&state.data_dir, &path, choice)?;
            Outcome::plain(recipe)
        }
        RecipeCmd::GalleryBuild { .. } | RecipeCmd::GalleryCheck { .. } => Err(AppError::Other(
            "Gallery commands run before the app data folder opens.".into(),
        )),
    }
}

fn run_import(state: &AppState, cmd: ImportCmd) -> AppResult<Outcome> {
    let conn = state.db.lock().unwrap();
    let summary = crate::import::run(
        &conn,
        &cmd.path,
        &crate::import::ImportOptions {
            dry_run: cmd.dry_run,
            make_folder: true,
            ..crate::import::ImportOptions::default()
        },
        |_| {},
    )?;
    Outcome::plain(summary)
}

async fn run_backup(state: &AppState, cmd: BackupCmd) -> AppResult<Outcome> {
    use crate::backup::{self, Watch};
    let mut shown = 0;
    let mut on = |p: backup::Progress| {
        let percent = p.done * 100 / p.total.max(1);
        if percent / 10 != shown {
            shown = percent / 10;
            eprintln!("{:?} {percent}%", p.phase);
        }
    };
    let watch = &mut Watch {
        cancel: &state.backup_cancel,
        on: &mut on,
    };
    let full = |path: PathBuf| std::path::absolute(path);
    match cmd {
        BackupCmd::Save { path } => {
            let models = crate::all_models(state).await;
            Outcome::plain(backup::save(
                &state.data_dir,
                &full(path)?,
                None,
                models,
                watch,
            )?)
        }
        BackupCmd::Check { path } => {
            Outcome::plain(backup::check(&full(path)?, &state.data_dir, watch)?)
        }
        BackupCmd::Restore { path } => {
            let summary = backup::switch::restore(&state.data_dir, &full(path)?, None, watch)?;
            eprintln!(
                "Ready. The next time Outrein or an outrein command starts, it uses this backup."
            );
            Outcome::plain(summary)
        }
    }
}

async fn run_listen(state: &AppState, cmd: ListenCmd, out: Out) -> AppResult<Outcome> {
    use crate::listen::{self, Update};
    if cmd.list {
        return Outcome::plain(listen::programs().map_err(AppError::Other)?);
    }
    // The words go to stderr as they come, so stdout stays JSON.
    let tell = move |update: Update| match update {
        Update::Note(n) | Update::MixedUp(n) => eprintln!("{n}"),
        Update::Download(percent) if percent % 10 == 0 => eprintln!("  {percent}%"),
        Update::Silent(listen::Who::You) => eprintln!(
            "The microphone gives only silence. If it isn't muted, allow this terminal in System Settings › Privacy & Security › Microphone."
        ),
        Update::Silent(listen::Who::Them) => eprintln!(
            "The app is playing but only silence arrives. If somebody is talking, allow this terminal in System Settings › Privacy & Security › Screen & System Audio Recording."
        ),
        Update::Download(_) | Update::Started | Update::Level { .. } => {}
        Update::Line(l) => {
            if out.jsonl {
                if let Ok(raw) = serde_json::to_string(l) {
                    print_line(&event_line(out.command, &raw));
                }
            } else {
                let who = match l.speaker {
                    Some(n) => format!("Speaker {n}"),
                    None => l.who.name().into(),
                };
                eprintln!("{}  {who:<9}  {}", listen::stamp(l.start), l.text);
            }
        }
    };
    let mic = match cmd.mic {
        _ if cmd.no_mic => listen::Mic::Off,
        Some(name) => listen::Mic::Named(name),
        None => listen::Mic::Default,
    };
    if cmd.check {
        let check = listen::check(&state.data_dir, &state.http, mic, &tell)
            .await
            .map_err(AppError::Other)?;
        let passed = check.call_sound && check.microphone;
        let reason = match (check.call_sound, check.microphone) {
            (true, true) => "the call's sound and the microphone both arrive",
            (true, false) => "the microphone gives only silence",
            (false, true) => "the call's sound doesn't arrive",
            (false, false) => "neither the call's sound nor the microphone arrives",
        };
        return Ok(Outcome {
            result: to_value(check)?,
            gate: Some(Gate {
                passed,
                reason: reason.into(),
            }),
        });
    }
    let stop = Arc::new(tokio::sync::Notify::new());
    let options = listen::Options {
        target: listen::Target::parse(cmd.app.as_deref()).map_err(AppError::Other)?,
        mic,
        file: cmd.file,
        you_file: cmd.you_file,
        minutes: cmd.minutes,
        out: cmd.out,
        keep_audio: cmd.keep_audio,
        fetch: true,
        stop: stop.clone(),
    };
    tokio::spawn(async move {
        while tokio::signal::ctrl_c().await.is_ok() {
            stop.notify_one();
        }
    });
    let report = listen::run(&state.data_dir, &state.http, &options, &tell)
        .await
        .map_err(AppError::Other)?;
    Outcome::plain(report)
}

async fn run_companion(state: &AppState) -> AppResult<Outcome> {
    let _seat = crate::companion::take_seat(&state.data_dir)?;
    let say = |line: Value| print_line(&line.to_string());
    let mouth = crate::companion::Natural(&state.data_dir);
    tokio::select! {
        () = crate::companion::serve(state, &mouth, crate::companion::input(), &say) => {}
        // The other app may end this command instead of closing its input.
        () = crate::companion::told_to_quit() => {}
    }
    if let Some(engine) = crate::llamaengine::get() {
        engine.stop().await;
    }
    crate::speak::natural::stop_now();
    Outcome::plain(json!({ "closed": true }))
}

async fn list(state: &AppState, what: ListWhat) -> AppResult<Outcome> {
    match what {
        ListWhat::Models => Outcome::plain(crate::models_with_runtime(state).await?),
        ListWhat::Probes => Outcome::plain(probes::summaries(&crate::probe_origins(state)?)),
        ListWhat::Packs => {
            let root = state.data_dir.join("packs");
            Outcome::plain(crate::packs::list_infos(&state.db.lock().unwrap(), &root)?)
        }
        ListWhat::Profiles => Outcome::plain(profiles::list(&state.db.lock().unwrap())?),
        ListWhat::Cards => Outcome::plain(cards::list_cards(&state.db.lock().unwrap())?),
        ListWhat::Labs => Outcome::plain(lab::list_experiments(&state.db.lock().unwrap())?),
        ListWhat::Sessions => Outcome::plain(probes::list_sessions(&state.db.lock().unwrap())?),
        ListWhat::Rules => Outcome::plain(crate::rules::list(&state.db.lock().unwrap())?),
        ListWhat::Chats => Outcome::plain(db::list_conversations(&state.db.lock().unwrap())?),
        ListWhat::Goals => Outcome::plain(crate::goal::list(&state.db.lock().unwrap())?),
        ListWhat::Projects => Outcome::plain(crate::projects::list(&state.db.lock().unwrap())?),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn os(args: &[&str]) -> Vec<OsString> {
        args.iter().map(OsString::from).collect()
    }

    /// One that is left out would open a window instead.
    #[test]
    fn every_command_runs_without_a_window() {
        use clap::CommandFactory;
        for c in Cli::command().get_subcommands() {
            let name = c.get_name().to_string();
            assert!(
                wants_cli(&["outrein".into(), name.clone().into()]),
                "{name}"
            );
        }
    }

    #[test]
    fn only_known_commands_start_the_runner() {
        assert!(!wants_cli(&os(&["outrein"])));
        assert!(!wants_cli(&os(&["outrein", "-psn_0_12345"])));
        assert!(wants_cli(&os(&["outrein", "run", "hi"])));
        assert!(wants_cli(&os(&["outrein", "--help"])));
        assert!(wants_cli(&os(&["outrein", "list", "models"])));
        assert!(wants_cli(&os(&[
            "outrein",
            "--jsonl",
            "--data-dir",
            "/tmp/x",
            "run"
        ])));
        assert!(wants_cli(&os(&[
            "outrein",
            "--data-dir=/tmp/x",
            "list",
            "cards"
        ])));
        assert!(!wants_cli(&os(&["outrein", "--jsonl"])));
        assert!(!wants_cli(&os(&["outrein", "--data-dir", "run"])));
    }

    #[test]
    fn identifier_matches_tauri_config() {
        let conf: Value = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        assert_eq!(conf["identifier"], crate::rename::IDENTIFIER);
    }

    #[test]
    fn listen_parses_and_keeps_its_modes_apart() {
        assert!(wants_cli(&os(&["outrein", "listen", "--app", "zoom"])));
        let cli = Cli::try_parse_from(os(&["outrein", "listen", "--app", "zoom", "-o", "c.md"]));
        let Command::Listen(cmd) = cli.unwrap().command else {
            panic!("not listen")
        };
        assert_eq!(cmd.app.as_deref(), Some("zoom"));
        assert!(!cmd.no_mic && cmd.keep_audio.is_none());
        let both = os(&["outrein", "listen", "--app", "zoom", "--file", "a.wav"]);
        assert!(Cli::try_parse_from(both).is_err());
    }

    #[test]
    fn art_parses_and_the_banner_tops_only_the_main_help() {
        assert!(wants_cli(&os(&["outrein", "art"])));
        assert!(wants_cli(&os(&["outrein", "install-cli"])));
        assert!(wants_cli(&os(&["outrein", "install-cli", "--user"])));
        assert!(wants_cli(&os(&["outrein", "uninstall-cli"])));
        let cli = Cli::try_parse_from(os(&["outrein", "art", "dawn", "--ascii", "--width", "60"]))
            .unwrap();
        let Command::Art(cmd) = cli.command else {
            panic!("not art")
        };
        assert_eq!(cmd.piece, Some(crate::art::Piece::Dawn));
        assert!(cmd.ascii);
        assert_eq!(cmd.width, Some(60));
        assert!(is_top_level_help(&os(&["outrein", "--help"])));
        assert!(is_top_level_help(&os(&["outrein", "--jsonl", "help"])));
        assert!(!is_top_level_help(&os(&["outrein", "run", "--help"])));
        assert!(!is_top_level_help(&os(&["outrein", "help", "run"])));
    }

    #[test]
    fn sleep_parses_and_needs_dry_run_flag_to_run() {
        let args: Vec<OsString> = [
            "outrein",
            "sleep",
            "--dry-run",
            "-m",
            "ollama::qwen4:latest",
            "--project",
            "Breakout",
            "--project",
            "Notes",
            "--days",
            "3",
            "--no-verify",
        ]
        .iter()
        .map(OsString::from)
        .collect();
        assert!(wants_cli(&args));
        let cli = Cli::try_parse_from(args).unwrap();
        let Command::Sleep(cmd) = cli.command else {
            panic!("not sleep")
        };
        assert!(cmd.dry_run && cmd.no_verify);
        assert_eq!(cmd.projects, ["Breakout", "Notes"]);
        assert_eq!(cmd.days, 3);
        assert!(
            Cli::try_parse_from([
                "outrein",
                "sleep",
                "--dry-run",
                "-m",
                "x",
                "--since",
                "2026-12-01",
                "--days",
                "2"
            ])
            .is_err()
        );
    }

    #[test]
    fn parses_run_flags() {
        let cli = Cli::try_parse_from(os(&[
            "outrein",
            "--jsonl",
            "run",
            "-m",
            "ollama::qwen3:8b",
            "--plan",
            "on",
            "--subagents",
            "on",
            "--skills",
            "off",
            "--ask",
            "allow",
            "fix the tests",
        ]))
        .unwrap();
        assert!(cli.jsonl);
        let Command::Run(cmd) = cli.command else {
            panic!("expected run");
        };
        assert_eq!(cmd.model.as_deref(), Some("ollama::qwen3:8b"));
        assert_eq!(cmd.plan, Some(Toggle::On));
        assert_eq!(cmd.subagents, Some(Toggle::On));
        assert_eq!(cmd.skills, Some(Toggle::Off));
        assert!(cmd.commit.is_none());
        assert_eq!(cmd.ask, AskArg::Allow);
        assert_eq!(cmd.edits, EditsArg::Reject);
        assert_eq!(cmd.prompt.as_deref(), Some("fix the tests"));
    }

    #[test]
    fn parses_repeated_images() {
        let cli = Cli::try_parse_from(os(&[
            "outrein",
            "run",
            "-m",
            "ollama::gemma3:4b",
            "--image",
            "a.png",
            "-i",
            "b.jpg",
            "what changed between these?",
        ]))
        .unwrap();
        let Command::Run(cmd) = cli.command else {
            panic!("expected run");
        };
        assert_eq!(
            cmd.images,
            vec![PathBuf::from("a.png"), PathBuf::from("b.jpg")]
        );
    }

    #[test]
    fn parses_repeated_files() {
        let cli = Cli::try_parse_from(os(&[
            "outrein",
            "run",
            "-m",
            "ollama::qwen3:8b",
            "--file",
            "report.pdf",
            "-f",
            "notes.md",
            "compare these",
        ]))
        .unwrap();
        let Command::Run(cmd) = cli.command else {
            panic!("expected run");
        };
        assert_eq!(
            cmd.files,
            vec![PathBuf::from("report.pdf"), PathBuf::from("notes.md")]
        );
    }

    #[test]
    fn lab_needs_exactly_one_source() {
        assert!(Cli::try_parse_from(os(&["outrein", "lab"])).is_err());
        assert!(
            Cli::try_parse_from(os(&["outrein", "lab", "--spec", "a.json", "--rerun", "x"]))
                .is_err()
        );
        assert!(Cli::try_parse_from(os(&["outrein", "lab", "--rerun", "x"])).is_ok());
    }

    #[test]
    fn event_lines_wrap_the_raw_event() {
        let line = event_line("probes", r#"{"event":"started","data":{"total":2}}"#);
        let value: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(value["type"], "event");
        assert_eq!(value["schema"], SCHEMA);
        assert_eq!(value["command"], "probes");
        assert_eq!(value["event"]["data"]["total"], 2);
    }

    #[test]
    fn result_lines_and_exit_codes() {
        let (ok, code) = result_line("list", Outcome::plain(json!([1, 2])));
        assert_eq!(code, 0);
        assert_eq!(ok["ok"], true);
        assert_eq!(ok["result"], json!([1, 2]));
        assert!(ok.get("gate").is_none());

        let gated = Ok(Outcome {
            result: json!({}),
            gate: Some(Gate {
                passed: false,
                reason: "1 of 2 passed".into(),
            }),
        });
        let (line, code) = result_line("probes", gated);
        assert_eq!(code, EXIT_GATE);
        assert_eq!(line["gate"]["passed"], false);

        let (err, code) = result_line("run", Err(AppError::Other("boom".into())));
        assert_eq!(code, EXIT_ERROR);
        assert_eq!(err["ok"], false);
        assert_eq!(err["error"], "boom");
    }

    #[test]
    fn step_limit_events_carry_the_count() {
        assert_eq!(
            step_limit_hit(r#"{"event":"stepLimit","data":{"steps":50}}"#),
            Some(50)
        );
        assert_eq!(
            step_limit_hit(r#"{"event":"delta","data":{"text":"stepLimit"}}"#),
            None
        );
    }

    #[test]
    fn a_guard_stop_carries_its_kind() {
        assert_eq!(
            stuck_kind(
                r#"{"event":"stepLimit","data":{"steps":4,"stuck":{"kind":"repeat","text":"x"}}}"#
            ),
            Some("repeat".into())
        );
        assert_eq!(
            stuck_kind(r#"{"event":"stepLimit","data":{"steps":50}}"#),
            None
        );
        let next = handoff_in(
            r#"{"event":"handoff","data":{"handoff":{"from":"a","to":"b","reason":"r"}}}"#,
        )
        .unwrap();
        assert_eq!((next.from.as_str(), next.to.as_str()), ("a", "b"));
        assert!(handoff_in(r#"{"event":"notice","data":{"text":"\"handoff\""}}"#).is_none());
    }

    #[test]
    fn finished_events_carry_the_rate() {
        assert_eq!(
            finished_rate(
                r#"{"event":"finished","data":{"tokensPerSecond":12.5,"cancelled":false}}"#
            ),
            Some(Some(12.5))
        );
        assert_eq!(
            finished_rate(r#"{"event":"delta","data":{"text":"finished"}}"#),
            None
        );
    }

    fn origin(id: &str, pack: &str) -> probes::ProbeOrigin {
        probes::ProbeOrigin {
            probe: probes::Probe {
                id: id.into(),
                title: id.into(),
                category: "c".into(),
                blurb: String::new(),
                system: String::new(),
                prompt: "p".into(),
                tools: Vec::new(),
                images: Vec::new(),
                expect: probes::Expect::Contains {
                    all: vec!["x".into()],
                    none: Vec::new(),
                    case_sensitive: false,
                },
            },
            pack_name: pack.into(),
            pack_version: "1".into(),
        }
    }

    #[test]
    fn picks_probes_by_id_pack_or_all() {
        let origins = vec![
            origin("a", "Core"),
            origin("b", "Core"),
            origin("c", "Extra"),
        ];
        assert!(pick_probes(&origins, &[], &[], false).is_err());
        assert_eq!(
            pick_probes(&origins, &["c".into()], &["core".into()], false).unwrap(),
            vec!["a", "b", "c"]
        );
        assert_eq!(pick_probes(&origins, &[], &[], true).unwrap().len(), 3);
        assert!(pick_probes(&origins, &["zzz".into()], &[], false).is_err());
        assert!(pick_probes(&origins, &[], &["nope".into()], false).is_err());
    }

    #[test]
    fn pass_rate_gate_compares_the_share() {
        let results = [(true, 1.0), (false, 0.0), (true, 1.0), (true, 0.9)];
        assert!(pass_rate_gate(&results, 0.75).passed);
        let gate = pass_rate_gate(&results, 0.8);
        assert!(!gate.passed);
        assert_eq!(gate.reason, "3 of 4 passed (75%), minimum 80%");
        assert!(!pass_rate_gate(&[], 0.5).passed);
    }

    #[test]
    fn difference_gate_names_flips() {
        let row = |relation: &str| cards::ComparisonRow {
            label: "Tool call".into(),
            model: "m".into(),
            card_passed: true,
            local_passed: relation == "similar",
            card_score: 1.0,
            local_score: 0.0,
            relation: relation.into(),
        };
        let same = cards::Comparison {
            rows: vec![row("similar")],
            summary: String::new(),
            note: String::new(),
        };
        assert!(difference_gate(&same).passed);
        let flipped = cards::Comparison {
            rows: vec![row("similar"), row("different")],
            summary: String::new(),
            note: String::new(),
        };
        let gate = difference_gate(&flipped);
        assert!(!gate.passed);
        assert_eq!(gate.reason, "1 flipped: Tool call on m");
    }

    #[test]
    fn parses_transcript_export() {
        assert!(wants_cli(&os(&["outrein", "transcript", "abc"])));
        let cli = Cli::try_parse_from(os(&[
            "outrein",
            "transcript",
            "abc",
            "--no-tools",
            "-o",
            "chat.md",
        ]))
        .unwrap();
        let Command::Transcript {
            conversation,
            no_tools,
            max_result,
            out,
        } = cli.command
        else {
            panic!("expected transcript");
        };
        assert_eq!(conversation, "abc");
        assert!(no_tools);
        assert_eq!(max_result, crate::transcript::DEFAULT_MAX_RESULT_CHARS);
        assert_eq!(out.as_deref(), Some("chat.md"));
    }
}
