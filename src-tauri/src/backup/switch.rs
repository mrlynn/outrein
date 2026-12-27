//! Changing which data Outrein uses: restoring a backup, starting fresh, and
//! going back.
//!
//! None of them deletes or overwrites anything. The data in use is a folder,
//! and the other data waits in a folder beside it, `<data folder>.saved/`. A
//! switch renames the first to `<saved>/<id>` and the second to where the first
//! was. Both are on one disk, so it takes no room and no time, and going back
//! is the same switch the other way. Only [`forget`] deletes, when the person
//! asks for exactly that.
//!
//! The database is open while the app runs, so the app only prepares the new
//! folder and writes down what to do ([`request`]). The next process to start
//! does it before it opens anything ([`settle`]). Each step can be repeated, so
//! a crash halfway is finished by the start after it.
//!
//! Every process that uses the folder holds a shared lock on it ([`hold`]), and
//! a switch needs it for itself. That keeps it from pulling the folder away
//! from an `outrein` command in a terminal.

use std::fs::File;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use rusqlite::{Connection, OpenFlags};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{
    Counts, INTERFACE, MODELS, ModelNote, Summary, WORKING_COPIES, Watch, at_path, counts, keys,
    other, read,
};
use crate::db;
use crate::error::{AppError, AppResult};
use crate::rename::DB_FILE;

/// Locked by every process that has the data folder open.
pub const LOCK: &str = "in-use.lock";
/// In the data folder after a switch, until the person has seen it.
pub const REPORT: &str = "switch-report.json";
const PENDING: &str = "pending.json";
/// In the data folder: the last backup of it that passed the check.
pub const CHECKED: &str = "checked-backup.json";
/// How long the app waits for its own earlier process to be gone.
pub const PATIENCE: Duration = Duration::from_secs(15);

/// `<data folder>.saved`, beside the data folder.
pub fn saved_dir(data_dir: &Path) -> PathBuf {
    let mut name = data_dir.file_name().unwrap_or_default().to_os_string();
    name.push(".saved");
    data_dir.with_file_name(name)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Why {
    Restore,
    Fresh,
    /// Earlier data was brought back.
    Back,
}

/// Data that was set aside, as `<saved>/<id>.json` keeps it.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Note {
    at: String,
    /// What it made way for.
    why: Why,
    counts: Counts,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Aside {
    pub id: String,
    pub at: String,
    pub why: Why,
    pub counts: Counts,
    pub bytes: u64,
    pub unsaved_work: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize)]
struct Pending {
    /// The name the data in use gets.
    id: String,
    /// What takes its place: a folder in `<saved>`.
    target: String,
    /// Folders that stay with the data in use, unless the target has its own.
    carry: Vec<String>,
    note: Note,
}

/// What the window says after a switch.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    /// `restored`, `back`, or `failed`.
    pub what: String,
    #[serde(default)]
    pub message: String,
    #[serde(default)]
    pub counts: Counts,
    /// When the backup was made.
    #[serde(default)]
    pub created_at: Option<String>,
    #[serde(default)]
    pub models: Vec<ModelNote>,
    #[serde(default)]
    pub keys: Vec<String>,
    /// Project folders that aren't on this Mac.
    #[serde(default)]
    pub missing_folders: Vec<String>,
}

fn write_json(path: &Path, value: &impl Serialize) -> AppResult<()> {
    let raw = serde_json::to_vec_pretty(value).map_err(|e| other(e.to_string()))?;
    let new = path.with_extension("new");
    let file = File::create(&new).map_err(at_path(&new))?;
    std::io::Write::write_all(&mut &file, &raw).map_err(at_path(&new))?;
    file.sync_all().map_err(at_path(&new))?;
    std::fs::rename(&new, path).map_err(at_path(path))
}

fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> Option<T> {
    serde_json::from_slice(&std::fs::read(path).ok()?).ok()
}

// ---------------------------------------------------------------- the lock

fn lock_file(data_dir: &Path) -> std::io::Result<File> {
    File::options()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(data_dir.join(LOCK))
}

/// Says the data folder is in use for as long as the result is kept.
pub fn hold(data_dir: &Path) -> Option<File> {
    let file = lock_file(data_dir).ok()?;
    // Held for itself only for the moment a switch takes.
    let end = Instant::now() + Duration::from_secs(5);
    while let Err(std::fs::TryLockError::WouldBlock) = file.try_lock_shared() {
        if Instant::now() > end {
            return None;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    Some(file)
}

/// The folder for this process alone, or `None` when others keep using it.
fn take(data_dir: &Path, patience: Duration) -> AppResult<Option<File>> {
    let file = lock_file(data_dir).map_err(at_path(data_dir))?;
    let end = Instant::now() + patience;
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(Some(file)),
            Err(std::fs::TryLockError::WouldBlock) if Instant::now() < end => {
                std::thread::sleep(Duration::from_millis(100));
            }
            Err(std::fs::TryLockError::WouldBlock) => return Ok(None),
            Err(std::fs::TryLockError::Error(e)) => return Err(e.into()),
        }
    }
}

// ---------------------------------------------------------------- the switch

/// Writes down the switch to `<saved>/<target>`. `interface` is what the window
/// keeps now; it stays with the data in use.
fn request(
    data_dir: &Path,
    target: String,
    why: Why,
    carry: &[&str],
    interface: Option<&Value>,
) -> AppResult<()> {
    let saved = saved_dir(data_dir);
    if saved.join(PENDING).exists() {
        return Err(other(
            "Outrein is about to change its data already. Quit it and open it again.",
        ));
    }
    // Not there yet when nothing has opened the folder since a fresh start.
    let db = data_dir.join(DB_FILE);
    let counts = if db.exists() {
        counts(&Connection::open_with_flags(
            db,
            OpenFlags::SQLITE_OPEN_READ_ONLY,
        )?)?
    } else {
        Counts::default()
    };
    if let Some(value) = interface {
        write_json(&data_dir.join(INTERFACE), value)?;
    }
    write_json(
        &saved.join(PENDING),
        &Pending {
            id: uuid::Uuid::new_v4().to_string(),
            target,
            carry: carry.iter().map(|c| c.to_string()).collect(),
            note: Note {
                at: chrono::Utc::now().to_rfc3339(),
                why,
                counts,
            },
        },
    )
}

/// Does what [`request`] wrote down. Call it before anything opens the data
/// folder. When another process still has it open after `patience`, the data
/// stays as it is: for good with `give_up`, or until the next start.
pub fn settle(data_dir: &Path, patience: Duration, give_up: bool) {
    let saved = saved_dir(data_dir);
    let file = saved.join(PENDING);
    if !file.exists() {
        return;
    }
    let fail = |message: String| {
        eprintln!("outrein: {message}");
        if let Some(p) = read_json::<Pending>(&file)
            && p.target.starts_with(STAGED)
        {
            let _ = std::fs::remove_dir_all(saved.join(&p.target));
        }
        let _ = std::fs::remove_file(&file);
        let _ = write_json(
            &data_dir.join(REPORT),
            &json!({ "what": "failed", "message": message }),
        );
    };
    let Some(pending) = read_json::<Pending>(&file) else {
        return fail("The change of data couldn't be read, so nothing was changed.".into());
    };
    // Missing only when an earlier try was cut off after its first step.
    let _alone = if data_dir.exists() {
        match take(data_dir, patience) {
            Ok(Some(lock)) => Some(lock),
            Ok(None) if !give_up => return,
            Ok(None) => {
                return fail(
                    "Another copy of Outrein, or an outrein command in a terminal, was using your data, so nothing was changed. Quit it, then try again.".into(),
                );
            }
            Err(e) => return fail(format!("Nothing was changed. {e}")),
        }
    } else {
        None
    };
    if let Err(e) = swap(data_dir, &saved, &pending) {
        return fail(format!("Your data is as it was. {e}"));
    }
    let _ = std::fs::remove_file(saved.join(format!("{}.json", pending.target)));
    let _ = std::fs::remove_file(&file);
}

fn swap(data_dir: &Path, saved: &Path, p: &Pending) -> AppResult<()> {
    let aside = saved.join(&p.id);
    let target = saved.join(&p.target);
    if !aside.exists() {
        if !target.is_dir() {
            return Err(other("The other data is no longer there."));
        }
        // First, so the data can be found whatever happens next.
        write_json(&saved.join(format!("{}.json", p.id)), &p.note)?;
        if let Err(e) = std::fs::rename(data_dir, &aside) {
            let _ = std::fs::remove_file(saved.join(format!("{}.json", p.id)));
            return Err(at_path(data_dir)(e));
        }
    }
    if !data_dir.exists()
        && let Err(e) = std::fs::rename(&target, data_dir)
    {
        let _ = std::fs::rename(&aside, data_dir);
        let _ = std::fs::remove_file(saved.join(format!("{}.json", p.id)));
        return Err(at_path(&target)(e));
    }
    for name in &p.carry {
        let (from, to) = (aside.join(name), data_dir.join(name));
        if !from.exists() {
            continue;
        }
        if let Some(parent) = to.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        // Only an empty folder gives way.
        let _ = std::fs::remove_dir(&to);
        if !to.exists()
            && let Err(e) = std::fs::rename(&from, &to)
        {
            eprintln!("outrein: {} stayed with the earlier data: {e}", name);
        }
    }
    Ok(())
}

/// Folders in `<saved>` that were made for a switch, not set aside by one.
const STAGED: &str = "staged-";

fn staged(data_dir: &Path) -> AppResult<(String, PathBuf)> {
    let name = format!("{STAGED}{}", uuid::Uuid::new_v4());
    let dir = saved_dir(data_dir).join(&name);
    std::fs::create_dir_all(&dir).map_err(at_path(&dir))?;
    Ok((name, dir))
}

/// Clears what a crash left behind. Call it while nothing is pending.
pub fn tidy(data_dir: &Path) {
    let saved = saved_dir(data_dir);
    if saved.join(PENDING).exists() {
        return;
    }
    let day = Duration::from_secs(24 * 3600);
    for e in std::fs::read_dir(&saved).into_iter().flatten().flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let old = e
            .metadata()
            .and_then(|m| m.modified())
            .is_ok_and(|t| t.elapsed().is_ok_and(|age| age > day));
        if old && (name.starts_with(STAGED) || name.starts_with("tmp-")) {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
}

// ---------------------------------------------------------------- restore

/// Unpacks a backup beside the data in use and arranges for the next start to
/// use it.
pub fn restore(
    data_dir: &Path,
    path: &Path,
    interface: Option<&Value>,
    watch: &mut Watch,
) -> AppResult<Summary> {
    let (name, dir) = staged(data_dir)?;
    let made = (|| {
        let manifest = read(path, data_dir, Some(&dir), watch)?;
        let live =
            Connection::open_with_flags(data_dir.join(DB_FILE), OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        // Brings an older database up to date.
        let conn = db::open(&dir.join(DB_FILE))?;
        move_paths(&conn, Path::new(&manifest.data_dir), data_dir)?;
        keys::fill(&conn, &live, &manifest.keys)?;
        crate::telemetry::carry_over(&conn, &live)?;
        let scope = crate::secrets::scope_of(&dir);
        write_json(
            &dir.join(REPORT),
            &Report {
                what: "restored".into(),
                message: String::new(),
                counts: manifest.counts.clone(),
                created_at: Some(manifest.created_at.clone()),
                models: manifest.models.clone(),
                keys: keys::missing(&conn, scope.as_deref(), &manifest.keys)?,
                missing_folders: missing_folders(&conn, data_dir)?,
            },
        )?;
        conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE); PRAGMA journal_mode = DELETE;")?;
        drop(conn);
        let carry: Vec<&str> = MODELS.iter().copied().chain([WORKING_COPIES]).collect();
        request(data_dir, name, Why::Restore, &carry, interface)?;
        Ok(Summary::of(path, &manifest))
    })();
    made.inspect_err(|_: &AppError| {
        let _ = std::fs::remove_dir_all(&dir);
    })
}

/// Points saved paths into the old data folder at the new one. The folder has
/// another name on a Mac with another user, and once had the app's old name.
fn move_paths(conn: &Connection, old: &Path, new: &Path) -> AppResult<()> {
    let mut froms = vec![old.display().to_string()];
    if old
        .file_name()
        .is_some_and(|n| n == crate::rename::IDENTIFIER)
    {
        let before = old.with_file_name(crate::rename::OLD_IDENTIFIER);
        froms.push(before.display().to_string());
    }
    let new = new.display().to_string();
    froms.retain(|f| *f != new && !f.is_empty());
    if froms.is_empty() {
        return Ok(());
    }
    let tables: Vec<String> = conn
        .prepare(
            "SELECT name FROM sqlite_master WHERE type = 'table'
             AND name NOT LIKE 'sqlite_%' AND name NOT LIKE 'messages_fts%'",
        )?
        .query_map([], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    let tx = conn.unchecked_transaction()?;
    for table in tables {
        let columns: Vec<String> = tx
            .prepare(&format!("PRAGMA table_info(\"{table}\")"))?
            .query_map([], |r| Ok((r.get::<_, String>(1)?, r.get::<_, String>(2)?)))?
            .collect::<Result<Vec<_>, _>>()?
            .into_iter()
            .filter(|(_, kind)| kind.eq_ignore_ascii_case("TEXT"))
            .map(|(name, _)| name)
            .collect();
        for column in columns {
            for from in &froms {
                // With the slash, so `…app.saved` isn't taken for `…app`.
                tx.execute(
                    &format!(
                        "UPDATE \"{table}\" SET \"{column}\" = CASE WHEN \"{column}\" = ?1
                            THEN ?2 ELSE replace(\"{column}\", ?1 || '/', ?2 || '/') END
                         WHERE \"{column}\" = ?1 OR instr(\"{column}\", ?1 || '/') > 0"
                    ),
                    [from, &new],
                )?;
            }
        }
    }
    tx.commit()?;
    Ok(())
}

fn missing_folders(conn: &Connection, data_dir: &Path) -> AppResult<Vec<String>> {
    let all: Vec<String> = conn
        .prepare(
            "SELECT workspace FROM conversations WHERE workspace <> ''
             UNION SELECT workspace FROM projects WHERE workspace <> '' ORDER BY 1",
        )?
        .query_map([], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    Ok(all
        .into_iter()
        .filter(|w| !Path::new(w).starts_with(data_dir) && !Path::new(w).is_dir())
        .collect())
}

// ---------------------------------------------------------------- start fresh

/// The last backup of this data that was checked.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Checked {
    path: String,
    at: String,
    bytes: u64,
    modified: u64,
    /// What the data looked like. See [`mark`].
    mark: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Unlock {
    pub path: String,
    pub at: String,
    /// Why the backup doesn't count any more. Empty when it does.
    pub problem: String,
}

/// Changes when chats, projects, memories or assistants do.
fn mark(conn: &Connection) -> AppResult<String> {
    let last = |sql: &str| conn.query_row(sql, [], |r| r.get::<_, Option<String>>(0));
    Ok(json!([
        counts(conn)?,
        last("SELECT CAST(MAX(rowid) AS TEXT) FROM messages")?,
        last("SELECT MAX(updated_at) FROM projects")?,
        last("SELECT MAX(updated_at) FROM memories")?,
    ])
    .to_string())
}

/// Notes that `path` is a checked backup of what is in `snapshot`.
pub(super) fn remember_checked(data_dir: &Path, path: &Path, snapshot: &Path) -> AppResult<()> {
    let meta = std::fs::metadata(path).map_err(at_path(path))?;
    let mark = mark(&Connection::open(snapshot)?)?;
    write_json(
        &data_dir.join(CHECKED),
        &Checked {
            path: path.display().to_string(),
            at: chrono::Utc::now().to_rfc3339(),
            bytes: meta.len(),
            modified: super::modified_ms(&meta),
            mark,
        },
    )
}

/// The last checked backup, and whether it still holds everything.
pub fn unlock(data_dir: &Path, conn: &Connection) -> AppResult<Option<Unlock>> {
    let Some(c) = read_json::<Checked>(&data_dir.join(CHECKED)) else {
        return Ok(None);
    };
    let same = std::fs::metadata(&c.path)
        .is_ok_and(|m| m.len() == c.bytes && super::modified_ms(&m) == c.modified);
    let problem = if !same {
        "The backup was moved, changed or deleted since it was checked."
    } else if mark(conn)? != c.mark {
        "Something changed since the last backup."
    } else {
        ""
    };
    Ok(Some(Unlock {
        path: c.path,
        at: c.at,
        problem: problem.into(),
    }))
}

/// Sets the data in use aside at the next start and begins with none, as on a
/// new Mac. Refuses unless [`unlock`] finds nothing wrong.
pub fn fresh(
    data_dir: &Path,
    conn: &Connection,
    keep_models: bool,
    interface: Option<&Value>,
) -> AppResult<()> {
    match unlock(data_dir, conn)? {
        None => return Err(other("Make a backup first.")),
        Some(u) if !u.problem.is_empty() => {
            return Err(other(format!("{} Make a new backup first.", u.problem)));
        }
        Some(_) => {}
    }
    let (name, dir) = staged(data_dir)?;
    let made = (|| {
        // The window clears what it kept, and keys start over too.
        write_json(&dir.join(INTERFACE), &json!({}))?;
        let scope = uuid::Uuid::new_v4().to_string();
        std::fs::write(dir.join(crate::secrets::SCOPE_FILE), scope)?;
        let carry = if keep_models { MODELS } else { &[] };
        request(data_dir, name, Why::Fresh, carry, interface)
    })();
    made.inspect_err(|_| {
        let _ = std::fs::remove_dir_all(&dir);
    })
}

// ---------------------------------------------------------------- set aside

fn aside_dir(data_dir: &Path, id: &str) -> AppResult<PathBuf> {
    let gone = || other("That data is no longer there.");
    // An id becomes a path, so it must be one of ours.
    uuid::Uuid::try_parse(id).map_err(|_| gone())?;
    let dir = saved_dir(data_dir).join(id);
    let real = std::fs::symlink_metadata(&dir).is_ok_and(|m| m.is_dir());
    if real { Ok(dir) } else { Err(gone()) }
}

pub(super) fn folder_bytes(dir: &Path) -> u64 {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| match std::fs::symlink_metadata(e.path()) {
            Ok(m) if m.is_dir() => folder_bytes(&e.path()),
            Ok(m) => m.len(),
            Err(_) => 0,
        })
        .sum()
}

/// Everything that was set aside, newest first.
pub fn asides(data_dir: &Path) -> Vec<Aside> {
    let saved = saved_dir(data_dir);
    let mut out: Vec<Aside> = std::fs::read_dir(&saved)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let id = e.file_name().to_str()?.to_string();
            let dir = aside_dir(data_dir, &id).ok()?;
            let note: Note = read_json(&saved.join(format!("{id}.json")))?;
            Some(Aside {
                id,
                at: note.at,
                why: note.why,
                counts: note.counts,
                bytes: folder_bytes(&dir),
                unsaved_work: super::unsaved_work(&dir),
            })
        })
        .collect();
    out.sort_by(|a, b| b.at.cmp(&a.at));
    out
}

/// Uses data that was set aside again, from the next start.
pub fn bring_back(data_dir: &Path, id: &str, interface: Option<&Value>) -> AppResult<()> {
    let dir = aside_dir(data_dir, id)?;
    let counts = counts(&Connection::open(dir.join(DB_FILE))?)?;
    write_json(
        &dir.join(REPORT),
        &json!({ "what": "back", "counts": counts }),
    )?;
    let carry: Vec<&str> = MODELS.iter().copied().chain([WORKING_COPIES]).collect();
    request(data_dir, id.into(), Why::Back, &carry, interface)
}

/// Deletes data that was set aside, for good.
pub fn forget(data_dir: &Path, id: &str) -> AppResult<()> {
    let dir = aside_dir(data_dir, id)?;
    let saved = saved_dir(data_dir);
    if read_json::<Pending>(&saved.join(PENDING)).is_some_and(|p| p.target == id) {
        return Err(other("Outrein is about to use that data."));
    }
    std::fs::remove_dir_all(&dir).map_err(at_path(&dir))?;
    let _ = std::fs::remove_file(saved.join(format!("{id}.json")));
    Ok(())
}

pub fn report(data_dir: &Path) -> Option<Report> {
    read_json(&data_dir.join(REPORT))
}

/// What the window should keep from now on, when the data has just changed.
pub fn interface(data_dir: &Path) -> Option<Value> {
    read_json(&data_dir.join(INTERFACE))
}
