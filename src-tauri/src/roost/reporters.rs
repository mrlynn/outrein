//! Tools that joined by themselves, by leaving notes (notes.rs). They are
//! shown until the person turns one off. From then on its notes aren't read.

use std::path::Path;

use rusqlite::{Connection, OptionalExtension};

use super::alerts;
use super::notes::{self, Note};
use super::tools::{self, Status, Tool};
use crate::db;
use crate::error::{AppError, AppResult};

/// The ones that are turned off, as a JSON list of ids.
const SETTING: &str = "roost_notes_off";

fn turned_off(conn: &Connection) -> AppResult<Vec<String>> {
    Ok(db::get_setting(conn, SETTING)?
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default())
}

/// Every source whose notes are left alone. The tools Roost knows by name are
/// among them until the person turns them on.
pub fn off(conn: &Connection) -> AppResult<Vec<String>> {
    let mut off = turned_off(conn)?;
    for tool in tools::ALL {
        if !tool.is_on(conn)? {
            off.push(tool.id().into());
        }
    }
    Ok(off)
}

/// The notes of the sources that are on.
pub fn notes(conn: &Connection, data_dir: &Path) -> AppResult<Vec<Note>> {
    Ok(notes::except(data_dir, &off(conn)?))
}

/// The tools that left notes, by name, with those that are turned off.
pub fn statuses(conn: &Connection, data_dir: &Path) -> AppResult<Vec<Status>> {
    let off = turned_off(conn)?;
    let mut ids = off.clone();
    ids.extend(notes(conn, data_dir)?.into_iter().map(|n| n.from));
    let mut stmt = conn.prepare("SELECT DISTINCT source FROM outside_work")?;
    for id in stmt.query_map([], |r| r.get::<_, String>(0))? {
        ids.push(id?);
    }
    ids.retain(|id| Tool::from_id(id).is_none());
    ids.sort();
    ids.dedup();
    let mut out = Vec::new();
    for id in ids {
        let name: Option<String> = conn
            .query_row(
                "SELECT app FROM outside_work WHERE source = ?1 ORDER BY seen_at DESC LIMIT 1",
                [&id],
                |r| r.get(0),
            )
            .optional()?;
        let last = tools::last_heard(conn, &id)?;
        out.push(Status {
            name: name.unwrap_or_else(|| id.clone()),
            found: true,
            choice: if off.contains(&id) { "off" } else { "on" }.into(),
            plugin: true,
            heard: last.is_some(),
            last,
            reports: true,
            alerts: alerts::wanted(conn, &id)?,
            answers: None,
            id,
        });
    }
    out.sort_by_key(|s| s.name.to_lowercase());
    Ok(out)
}

pub fn choose(conn: &Connection, data_dir: &Path, id: &str, on: bool) -> AppResult<()> {
    if !statuses(conn, data_dir)?.iter().any(|s| s.id == id) {
        return Err(AppError::Other(format!("Roost doesn't know {id}.")));
    }
    let mut off = turned_off(conn)?;
    off.retain(|o| o != id);
    if !on {
        off.push(id.into());
    }
    db::set_setting(conn, SETTING, &serde_json::json!(off).to_string())
}

#[cfg(test)]
mod tests {
    use super::super::notes::tests::Temp;
    use super::super::others;
    use super::*;

    fn leave(t: &Temp, from: &str, id: &str, title: &str) {
        let dir = notes::dir(&t.0);
        std::fs::create_dir_all(&dir).unwrap();
        let text = format!(
            r#"{{"version":1,"from":"{from}","app":"Robin","id":"{id}","folder":"","title":"{title}","state":"working","started":1000,"time":2000}}"#
        );
        std::fs::write(dir.join(format!("{from}.{id}.json")), text).unwrap();
    }

    #[test]
    fn a_tool_that_is_turned_off_is_not_read_and_can_come_back() {
        let t = Temp::new();
        let conn = db::open_in_memory().unwrap();
        leave(&t, "robin", "a", "Seeds");
        leave(&t, "wren", "a", "Nest");
        assert_eq!(others(&conn, &t.0, 0, 2_000).unwrap().len(), 2);
        let all = statuses(&conn, &t.0).unwrap();
        assert_eq!(all.len(), 2);
        assert_eq!((all[0].choice.as_str(), all[0].last), ("on", Some(2_000)));

        choose(&conn, &t.0, "robin", false).unwrap();
        leave(&t, "robin", "b", "PRIVATE");
        let seen = others(&conn, &t.0, 0, 2_000).unwrap();
        assert_eq!(seen.len(), 1);
        assert_eq!(seen[0].source, "wren");
        let kept: i64 = conn
            .query_row(
                "SELECT count(*) FROM outside_work WHERE title = 'PRIVATE'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(kept, 0);
        let robin = statuses(&conn, &t.0).unwrap();
        assert!(robin.iter().any(|s| s.id == "robin" && s.choice == "off"));

        choose(&conn, &t.0, "robin", true).unwrap();
        assert_eq!(others(&conn, &t.0, 0, 2_000).unwrap().len(), 3);
        assert!(choose(&conn, &t.0, "nobody", false).is_err());
    }

    #[test]
    fn a_known_tool_is_not_read_until_it_is_turned_on() {
        let t = Temp::new();
        let conn = db::open_in_memory().unwrap();
        leave(&t, notes::CODEX, "a", "Seeds");
        assert!(notes(&conn, &t.0).unwrap().is_empty());
        assert!(statuses(&conn, &t.0).unwrap().is_empty());
        Tool::Codex.choose(&conn, true).unwrap();
        assert_eq!(notes(&conn, &t.0).unwrap().len(), 1);
        assert!(statuses(&conn, &t.0).unwrap().is_empty());
    }
}
