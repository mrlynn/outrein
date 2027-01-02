//! Roost: one list of today's work and of what waits for the person.
//!
//! Every source gives its work in the same shape, [`Work`], so the screen
//! doesn't have to know where it came from. Outrein's own work comes from the
//! live jobs (activity.rs) and the finished ones (activity_log.rs), and this
//! adds who did it and for which project. Other tools' work comes from
//! outside.rs, which claude.rs, codex.rs and the notes (notes.rs) fill. Pull requests come from
//! github.rs. board.rs puts all of it on cards, with the issues they are for.

pub mod alerts;
pub mod answer;
pub mod aside;
pub mod ask;
pub mod board;
pub mod branches;
pub mod claude;
pub mod codex;
pub mod github;
pub mod hand;
pub mod initiative;
pub mod notes;
pub mod outside;
pub mod own;
pub mod proof;
pub mod reporters;
pub mod server;
pub mod start;
pub mod status;
pub mod store;
pub mod tools;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;

use crate::activity::{State, View};
use crate::activity_log::{self, Need, Record};
use crate::error::AppResult;

const OUTREIN: &str = "outrein";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Stage {
    Working,
    /// It can't go on until the person answers.
    Waiting,
    Finished,
    /// The person or a quit ended it early.
    Stopped,
    Failed,
    /// It was going, and nothing has been heard of it for a while.
    Unheard,
}

/// The assistant that did the work. Work without one is Pip's.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Who {
    pub id: String,
    pub name: String,
    pub icon: Option<String>,
    pub look: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Work {
    pub id: String,
    /// The app it comes from.
    pub source: String,
    /// That app's name. Empty for Outrein's own work.
    pub app: Option<String>,
    pub who: Option<Who>,
    pub kind: String,
    pub title: String,
    /// What it is on, what it asks, or how it ended.
    pub detail: String,
    /// What another tool does right now: the kind of step, and its file.
    pub step: Option<notes::Step>,
    pub project_id: Option<String>,
    pub project_name: Option<String>,
    pub chat_id: Option<String>,
    pub stage: Stage,
    /// Unix milliseconds, like the other times. Empty when nobody knows.
    pub started_at: Option<i64>,
    /// When it began to wait.
    pub since: Option<i64>,
    pub ended_at: Option<i64>,
    /// How a wait is answered here: `allow`, `approve`, `resume` or `open`.
    /// `goTo` when it is answered in the app it comes from, `link` on the web.
    pub action: Option<String>,
    pub ask_id: Option<String>,
    /// The command that another tool asks about, when it can be answered here.
    pub ask: Option<answer::Ask>,
    pub recipe_run_id: Option<String>,
    pub terminal: bool,
    /// The other tool's id for it, to go there.
    pub session: Option<String>,
    /// Where it is on the web.
    pub link: Option<String>,
    /// Where another tool works. The board looks up its branch there.
    #[serde(skip)]
    pub folder: Option<String>,
    /// That branch. Only on the board.
    pub branch: Option<String>,
}

/// Who and which project a chat belongs to.
#[derive(Clone, Default)]
struct Place {
    who: Option<Who>,
    project: Option<String>,
}

struct Lookup<'a> {
    conn: &'a Connection,
    chats: HashMap<String, Place>,
    projects: HashMap<String, Option<String>>,
}

impl Lookup<'_> {
    fn chat(&mut self, id: &str) -> AppResult<Place> {
        if let Some(p) = self.chats.get(id) {
            return Ok(p.clone());
        }
        let found = self
            .conn
            .query_row(
                "SELECT c.project_id, p.id, p.name, p.icon, p.look FROM conversations c
                 LEFT JOIN profiles p ON p.id = c.profile_id WHERE c.id = ?1",
                params![id],
                |r| {
                    let who = match r.get::<_, Option<String>>(1)? {
                        Some(id) => Some(Who {
                            id,
                            name: r.get(2)?,
                            icon: r.get(3)?,
                            look: r.get(4)?,
                        }),
                        None => None,
                    };
                    Ok(Place {
                        who,
                        project: r.get(0)?,
                    })
                },
            )
            .optional()?
            .unwrap_or_default();
        self.chats.insert(id.into(), found.clone());
        Ok(found)
    }

    fn project(&mut self, id: &str) -> AppResult<Option<String>> {
        if let Some(name) = self.projects.get(id) {
            return Ok(name.clone());
        }
        let name: Option<String> = self
            .conn
            .query_row(
                "SELECT name FROM projects WHERE id = ?1",
                params![id],
                |r| r.get(0),
            )
            .optional()?;
        self.projects.insert(id.into(), name.clone());
        Ok(name)
    }

    /// Fills in who did it and the project's name. A project that is gone
    /// leaves the work without one.
    fn place(&mut self, mut w: Work) -> AppResult<Work> {
        if let Some(chat) = &w.chat_id {
            let place = self.chat(chat)?;
            w.who = place.who;
            w.project_id = w.project_id.or(place.project);
        }
        if let Some(id) = &w.project_id {
            w.project_name = self.project(id)?;
            if w.project_name.is_none() {
                w.project_id = None;
            }
        }
        Ok(w)
    }
}

pub(crate) fn blank(id: String, kind: String, title: String, stage: Stage) -> Work {
    Work {
        id,
        source: OUTREIN.into(),
        app: None,
        who: None,
        kind,
        title,
        detail: String::new(),
        step: None,
        project_id: None,
        project_name: None,
        chat_id: None,
        stage,
        started_at: None,
        since: None,
        ended_at: None,
        action: None,
        ask_id: None,
        ask: None,
        recipe_run_id: None,
        terminal: false,
        session: None,
        link: None,
        folder: None,
        branch: None,
    }
}

fn waiting(n: Need, live: &[View], waits: &HashMap<String, i64>) -> Work {
    let job = live.iter().find(|j| j.id == n.id);
    Work {
        detail: n.detail,
        project_id: n.project_id,
        chat_id: n.chat_id,
        started_at: job.and_then(|j| j.started_at),
        since: n.since.or_else(|| waits.get(&n.id).copied()),
        action: Some(n.action),
        ask_id: n.ask_id,
        recipe_run_id: n.recipe_run_id,
        terminal: job.is_some_and(|j| j.terminal),
        ..blank(n.id, n.kind, n.title, Stage::Waiting)
    }
}

fn working(j: &View) -> Work {
    Work {
        detail: j.detail.clone(),
        project_id: j.project_id.clone(),
        chat_id: j.chat_id.clone(),
        started_at: j.started_at,
        terminal: j.terminal,
        ..blank(
            j.id.clone(),
            activity_log::kind_name(j.kind),
            j.title.clone(),
            Stage::Working,
        )
    }
}

fn ended(r: Record) -> Work {
    let stage = match r.outcome.as_str() {
        "failed" => Stage::Failed,
        "stopped" | "interrupted" => Stage::Stopped,
        _ => Stage::Finished,
    };
    Work {
        detail: if r.reason.is_empty() {
            r.summary
        } else {
            r.reason
        },
        project_id: r.project_id,
        chat_id: r.chat_id,
        started_at: Some(r.started_at),
        ended_at: r.ended_at,
        terminal: r.terminal,
        ..blank(r.id, r.kind, r.title, stage)
    }
}

/// The address a folder's repository was cloned from, or its own top folder
/// when it has none. Asked once for each folder, since Git is slow to start.
fn repository(folder: &str) -> Option<(PathBuf, String)> {
    type Known = HashMap<String, Option<(PathBuf, String)>>;
    static KNOWN: Mutex<Option<Known>> = Mutex::new(None);
    if let Some(found) = KNOWN.lock().unwrap().as_ref().and_then(|k| k.get(folder)) {
        return found.clone();
    }
    let git = |args: &[&str]| {
        let out = std::process::Command::new("git")
            .arg("-C")
            .arg(folder)
            .args(args)
            .output()
            .ok()?;
        let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
        (out.status.success() && !text.is_empty()).then_some(text)
    };
    // A worktree shares the main folder's `.git`.
    let found = git(&["rev-parse", "--path-format=absolute", "--git-common-dir"]).map(|dir| {
        let dir = PathBuf::from(dir);
        let top = if dir.ends_with(".git") {
            dir.parent().map(Path::to_path_buf).unwrap_or(dir)
        } else {
            dir
        };
        let origin = git(&["config", "--get", "remote.origin.url"])
            .map(|url| same_address(&url))
            .unwrap_or_else(|| top.to_string_lossy().into_owned());
        (top, origin)
    });
    KNOWN
        .lock()
        .unwrap()
        .get_or_insert_with(HashMap::new)
        .insert(folder.into(), found.clone());
    found
}

/// `git@host:a/b.git` and `https://me@host/a/b` are one repository.
fn same_address(url: &str) -> String {
    let url = url.trim().trim_end_matches('/');
    let url = url.strip_suffix(".git").unwrap_or(url);
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    let rest = rest.rsplit_once('@').map_or(rest, |(_, r)| r);
    rest.replacen(':', "/", 1).to_lowercase()
}

/// Its id, name and folder.
type Project = (String, String, String);

/// The projects that have a folder.
fn projects(conn: &Connection) -> AppResult<Vec<Project>> {
    let mut stmt = conn.prepare(
        "SELECT id, name, workspace FROM projects WHERE workspace IS NOT NULL AND workspace <> ''",
    )?;
    let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// The project whose folder has a repository from the same address.
fn belongs_to_origin<'a>(origin: &str, projects: &'a [Project]) -> Option<&'a Project> {
    let origin = origin.to_lowercase();
    projects
        .iter()
        .find(|(_, _, at)| repository(at).is_some_and(|(_, o)| o == origin))
}

/// The project a folder belongs to: the one whose folder holds it, or one
/// with the same repository. Without a project, the repository's own name.
fn belongs(folder: &str, projects: &[Project]) -> (Option<String>, Option<String>) {
    if folder.is_empty() || dirs::home_dir().is_some_and(|h| h == Path::new(folder)) {
        return (None, None);
    }
    let inside = projects
        .iter()
        .filter(|(_, _, at)| Path::new(folder).starts_with(at))
        .max_by_key(|(_, _, at)| at.len());
    let repo = inside.is_none().then(|| repository(folder)).flatten();
    let same = || {
        let (top, origin) = repo.as_ref()?;
        projects
            .iter()
            .find(|(_, _, at)| repository(at).is_some_and(|(t, o)| t == *top || o == *origin))
    };
    if let Some((id, name, _)) = inside.or_else(same) {
        return (Some(id.clone()), Some(name.clone()));
    }
    let top = repo.map_or_else(|| PathBuf::from(folder), |(top, _)| top);
    let name = top.file_name().map(|n| n.to_string_lossy().into_owned());
    (None, name)
}

/// What other tools on this Mac did since `day_start`, and what they need.
/// A tool that is turned off is left out, and its notes are not read.
pub fn others(
    conn: &Connection,
    data_dir: &Path,
    day_start: i64,
    now: i64,
) -> AppResult<Vec<Work>> {
    let off = reporters::off(conn)?;
    let mut notes = notes::except(data_dir, &off);
    outside::from_notes(conn, data_dir, &mut notes)?;
    let projects = projects(conn)?;
    let mut places = HashMap::new();
    let mut out = Vec::new();
    let started = start::all(conn)?;
    for r in outside::rows(conn, day_start, now)? {
        if off.contains(&r.source) {
            continue;
        }
        let stage = match r.stage.as_str() {
            "working" => Stage::Working,
            "waiting" => Stage::Waiting,
            "finished" => Stage::Finished,
            "failed" => Stage::Failed,
            _ => Stage::Unheard,
        };
        let (project_id, project_name) = places
            .entry(r.folder.clone())
            .or_insert_with(|| belongs(&r.folder, &projects))
            .clone();
        let note = notes
            .iter()
            .find(|n| n.from == r.source && n.id == r.session);
        let needs = note
            .filter(|n| !n.needs.is_empty())
            .map(|n| n.needs.clone());
        // Claude Code's list knows its processes. The others say so in a note.
        // What Roost started gets a window when it is opened.
        let window = r.source == notes::CLAUDE
            || note.is_some_and(|n| n.pid.is_some())
            || started.iter().any(|s| s.made(&r.source, &r.session));
        let ask = (stage == Stage::Waiting && r.asks == claude::ASKS_PERMISSION)
            .then(|| answer::of(&r.session))
            .flatten();
        let title = match Path::new(&r.folder).file_name() {
            _ if !r.title.is_empty() => r.title,
            Some(folder) => format!("Session in {}", folder.to_string_lossy()),
            None => r.app.clone(),
        };
        let step = (stage == Stage::Working)
            .then(|| notes::step(data_dir, &r.source, &r.session, r.started_at))
            .flatten();
        out.push(Work {
            step,
            source: r.source,
            app: Some(r.app),
            detail: match stage {
                Stage::Waiting => needs
                    .or_else(|| (!r.asks.is_empty()).then_some(r.asks))
                    .unwrap_or_else(|| "It waits for you".into()),
                _ => String::new(),
            },
            project_id,
            project_name,
            started_at: Some(r.started_at),
            since: r.since,
            ended_at: r
                .ended_at
                .or((stage == Stage::Unheard).then_some(r.seen_at)),
            action: (window && matches!(stage, Stage::Waiting | Stage::Working))
                .then(|| "goTo".into()),
            ask,
            session: Some(r.session),
            folder: Some(r.folder),
            ..blank(r.id, "outside".into(), title, stage)
        });
    }
    Ok(out)
}

/// Outrein's own work: what waits, what is going, and what ended since
/// `day_start`. Call [`activity_log::sync`] with the same jobs first.
pub fn outrein(conn: &Connection, live: &[View], day_start: i64) -> AppResult<Vec<Work>> {
    let waits = activity_log::waits(conn)?;
    let mut needs = activity_log::needs_from_live(live);
    needs.extend(activity_log::extra_needs(conn, live)?);
    let mut look = Lookup {
        conn,
        chats: HashMap::new(),
        projects: HashMap::new(),
    };
    needs
        .into_iter()
        .map(|n| waiting(n, live, &waits))
        .chain(
            live.iter()
                .filter(|j| j.state != State::Waiting)
                .map(working),
        )
        .chain(
            activity_log::done_since(conn, day_start)?
                .into_iter()
                .map(ended),
        )
        .map(|w| look.place(w))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::activity::Kind;
    use crate::db;

    fn chat(id: &str, title: &str, state: State) -> View {
        let mut v = View::new(format!("chat:{id}"), Kind::Chat, title);
        v.chat_id = Some(id.into());
        v.started_at = Some(1_000);
        v.state = state;
        v
    }

    /// A project "Garden", an assistant "Wren", and Wren's chat `c1` in it.
    fn garden() -> Connection {
        let conn = db::open_in_memory().unwrap();
        conn.execute_batch(
            "INSERT INTO projects (id, name, created_at, updated_at) VALUES ('p1', 'Garden', '', '');
             INSERT INTO profiles (id, name, system_prompt, use_tools, look, created_at)
                VALUES ('w', 'Wren', '', 1, 'reader', '');
             INSERT INTO conversations (id, title, project_id, profile_id, created_at, updated_at)
                VALUES ('c1', 'Sowing plan', 'p1', 'w', '', ''), ('c2', 'Loose', NULL, NULL, '', '');",
        )
        .unwrap();
        conn
    }

    #[test]
    fn work_says_who_did_it_and_for_which_project() {
        let conn = garden();
        let mut ask = chat("c1", "Sowing plan", State::Waiting);
        ask.ask_id = Some("call-1".into());
        ask.detail = "Run npm test".into();
        let live = [ask, chat("c2", "Loose", State::Running)];
        activity_log::sync(&conn, &live).unwrap();
        let all = outrein(&conn, &live, 0).unwrap();
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].stage, Stage::Waiting);
        assert_eq!(all[0].who.as_ref().unwrap().name, "Wren");
        assert_eq!(all[0].project_name.as_deref(), Some("Garden"));
        assert_eq!(all[0].action.as_deref(), Some("allow"));
        assert_eq!(all[0].started_at, Some(1_000));
        assert!(all[0].since.is_some());
        assert_eq!(all[1].stage, Stage::Working);
        assert!(all[1].who.is_none() && all[1].project_name.is_none());
    }

    #[test]
    fn finished_work_is_only_todays_and_says_how_it_ended() {
        let conn = garden();
        for id in ["c1", "c2"] {
            activity_log::sync(&conn, &[chat(id, id, State::Running)]).unwrap();
        }
        activity_log::sync(&conn, &[]).unwrap();
        activity_log::note_failure(&conn, "chat:c2", "The disk is full.").unwrap();
        conn.execute(
            "UPDATE activity_log SET ended_at = 10 WHERE id = 'chat:c1'",
            [],
        )
        .unwrap();
        let today = outrein(&conn, &[], 11).unwrap();
        assert_eq!(today.len(), 1);
        assert_eq!(today[0].stage, Stage::Failed);
        assert_eq!(today[0].detail, "The disk is full.");
        let both = outrein(&conn, &[], 10).unwrap();
        assert_eq!(both[1].project_name.as_deref(), Some("Garden"));
    }

    #[test]
    fn a_project_that_is_gone_leaves_the_work_without_one() {
        let conn = garden();
        let mut job = View::new("m1", Kind::Measure, "Measuring");
        job.project_id = Some("gone".into());
        let all = outrein(&conn, &[job], 0).unwrap();
        assert_eq!((&all[0].project_id, &all[0].project_name), (&None, &None));
    }

    #[test]
    fn other_tools_land_in_the_project_their_folder_or_repository_belongs_to() {
        let t = notes::tests::Temp::new();
        let conn = db::open_in_memory().unwrap();
        let make = |name: &str, origin: Option<&str>| {
            let dir = t.0.join(name);
            std::fs::create_dir_all(dir.join("src")).unwrap();
            let git = |args: &[&str]| {
                let mut run = std::process::Command::new("git");
                run.arg("-C").arg(&dir).args(args);
                assert!(run.output().unwrap().status.success());
            };
            git(&["init", "-q"]);
            if let Some(url) = origin {
                git(&["remote", "add", "origin", url]);
            }
            dir
        };
        let mine = make("mine", Some("git@github.com:Me/Garden.git"));
        let copy = make("copy", Some("https://x@github.com/me/garden"));
        let loose = make("loose", None);
        conn.execute(
            "INSERT INTO projects (id, name, workspace, created_at, updated_at) VALUES ('p1', 'Garden', ?1, '', '')",
            params![mine.to_string_lossy()],
        )
        .unwrap();
        let projects = [(
            "p1".into(),
            "Garden".into(),
            mine.to_string_lossy().into_owned(),
        )];
        let of = |p: PathBuf| belongs(&p.to_string_lossy(), &projects);
        let garden = (Some("p1".to_string()), Some("Garden".to_string()));
        assert_eq!(of(mine.join("src")), garden);
        assert_eq!(of(copy.join("src")), garden);
        assert_eq!(of(loose.join("src")), (None, Some("loose".into())));
        assert_eq!(belongs("", &projects), (None, None));

        let note = notes::Note {
            version: 1,
            from: "robin".into(),
            app: "Robin".into(),
            id: "1".into(),
            folder: copy.to_string_lossy().into_owned(),
            title: "Sort seeds".into(),
            state: notes::State::Waiting,
            needs: "Which bed?".into(),
            started: 10,
            time: 20,
            pid: None,
        };
        note.write(&t.0).unwrap();
        let all = others(&conn, &t.0, 0, 30).unwrap();
        assert_eq!(all.len(), 1);
        let w = &all[0];
        assert_eq!((w.stage, w.detail.as_str()), (Stage::Waiting, "Which bed?"));
        assert_eq!((w.app.as_deref(), w.since), (Some("Robin"), Some(20)));
        assert_eq!(w.project_name.as_deref(), Some("Garden"));
        // Its words are in the note only.
        let kept: String = conn
            .query_row(
                "SELECT group_concat(quote(asks) || title) FROM outside_work",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert!(!kept.contains("bed"));
    }

    #[test]
    fn claude_code_shows_only_while_it_is_on() {
        let t = notes::tests::Temp::new();
        let conn = db::open_in_memory().unwrap();
        let list = claude::parse(r#"[{"sessionId":"a","cwd":"","status":"waiting"}]"#).unwrap();
        claude::keep(&conn, &t.0, &list, &[], 10, 20).unwrap();
        assert!(others(&conn, &t.0, 0, 30).unwrap().is_empty());
        tools::Tool::Claude.choose(&conn, true).unwrap();
        let on = others(&conn, &t.0, 0, 30).unwrap();
        assert_eq!(on[0].action.as_deref(), Some("goTo"));
        assert_eq!(on[0].detail, "It waits for you");
    }
}

#[cfg(test)]
#[path = "roost/store_tests.rs"]
mod store_tests;
