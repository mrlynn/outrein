//! Read-only Observatory views over the records Sleep actually persists.
//! Saved facts/proposals -> provenance browser; similarity -> suggested connections.
//! Context previews call the same prompt builders as chat, with an explicit window.
use crate::{budget::Budgets, error::AppResult, facts, memory, night, projects};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::path::Path;

pub fn browse(conn: &Connection) -> AppResult<Value> {
    let mut entries = Vec::new();
    for f in facts::list(conn, None, &[])? {
        entries.push(json!({"id":format!("fact:{}",f.id),"kind":"fact","text":f.text,"projectId":f.project_id,"nightId":f.night_id,"date":f.last_seen,"status":f.status,"chats":f.chats,"sources":f.sources,"files":f.files,"confidence":f.confidence,"firstSeen":f.first_seen,"seenCount":f.seen_count,"page":f.page,"filed":f.filed,"reason":f.reason,"supersededBy":f.superseded_by,"checkedAt":f.checked_at}));
    }
    for m in memory::list(conn)? {
        let chats: Vec<Value> = m
            .conversation_id
            .iter()
            .map(|id| json!({"id":id,"title":"Source conversation"}))
            .collect();
        entries.push(json!({"id":format!("memory:{}",m.id),"kind":"memory","text":m.text,"date":m.updated_at,"status":"saved","chats":chats,"sources":[],"files":[]}));
    }
    let nights = night::list_nights(conn)?;
    for n in &nights {
        entries.push(json!({"id":format!("night:{}",n.id),"kind":"summary","text":n.summary,"date":n.started_at,"nightId":n.id,"status":n.status,"chats":[],"sources":[],"files":[]}));
        for p in night::night_detail(conn, &n.id)?
            .proposals
            .into_iter()
            .filter(|p| p.target == "memory")
        {
            entries.push(json!({"id":format!("proposal:{}",p.id),"kind":"memory","text":p.text,"date":n.started_at,"nightId":n.id,"projectId":p.project_id,"status":p.status,"chats":p.chats,"sources":p.sources,"files":[],"reason":p.reason}));
        }
    }
    let mut stmt = conn.prepare("SELECT s.chat_id, s.summary, s.digested_at, c.title, c.project_id FROM sleep_chats s LEFT JOIN conversations c ON c.id=s.chat_id WHERE s.summary <> ''")?;
    let rows = stmt.query_map([], |r| Ok(json!({"id":format!("chat:{}",r.get::<_,String>(0)?),"kind":"summary","text":r.get::<_,String>(1)?,"date":r.get::<_,String>(2)?,"projectId":r.get::<_,Option<String>>(4)?,"status":"digest","chats":[{"id":r.get::<_,String>(0)?,"title":r.get::<_,Option<String>>(3)?.unwrap_or_else(|| "Deleted conversation".into())}],"sources":[],"files":[]})))?;
    for row in rows {
        entries.push(row?);
    }
    let projects: Vec<Value> = projects::list(conn)?
        .iter()
        .map(|p| json!({"id":p.id,"name":p.name}))
        .collect();
    Ok(json!({"entries":entries,"projects":projects,"nights":nights}))
}

pub fn connections(conn: &Connection, id: &str) -> AppResult<Value> {
    let Some(f) = facts::get(conn, id)? else {
        return Ok(json!([]));
    };
    let mut related: Vec<_> = facts::list(conn, None, &["active"] )?.into_iter().filter(|other| other.id != f.id).filter_map(|other| {
        // Embeddings from different models are not comparable.
        let embeddings = f.embedding.is_some() && other.embedding.is_some() && f.embed_model == other.embed_model && f.embedding.as_ref().map(Vec::len) == other.embedding.as_ref().map(Vec::len);
        let score = if embeddings { facts::similarity((&f.text, f.embedding.as_deref()), (&other.text, other.embedding.as_deref())) } else { facts::overlap(&f.text, &other.text) };
        (score >= facts::RELATED).then(|| (score, json!({"id":format!("fact:{}",other.id),"score":score,"method":if embeddings {"embedding similarity"} else {"word overlap"},"crossProject":other.project_id != f.project_id})))
    }).collect();
    related.sort_by(|a, b| b.0.total_cmp(&a.0));
    Ok(Value::Array(
        related.into_iter().take(12).map(|(_, v)| v).collect(),
    ))
}

pub fn context(
    conn: &Connection,
    dir: &Path,
    project: Option<&str>,
    window: u32,
) -> AppResult<Value> {
    let b = Budgets::for_window(window.clamp(1024, 2_000_000));
    let mut layers = vec![
        json!({"label":"Approved memory and personal instructions","text":memory::prompt_from_within(conn,b.memory)?.unwrap_or_default()}),
        json!({"label":"Sleep note","text":crate::dreams::prompt_note(conn,true)?}),
    ];
    if let Some(id) = project
        && let Some(p) = projects::get(conn, id)?
    {
        layers.push(json!({"label":"Kept cross-project ideas","text":crate::synthesis::prompt_note(conn,id,b.ideas)?.unwrap_or_default()}));
        layers.push(json!({"label":"Project instructions and files","text":projects::prompt_within(&p,b.instructions,b.files).unwrap_or_default()}));
        let enabled = crate::wiki::enabled(conn, id)?;
        layers.push(json!({"label":"Project brief","text":crate::brief::prompt_note(&crate::brief::read(dir,id),b.brief,enabled).unwrap_or_default()}));
        layers.push(json!({"label":"Wiki index","text":if enabled {crate::wiki::prompt_note_within(&crate::wiki::dir(dir,id)?,b.wiki)} else {String::new()}}));
    }
    Ok(json!(layers))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn db() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        crate::db::migrate(&conn).unwrap();
        conn
    }
    #[test]
    fn collection_preserves_provenance_and_does_not_mark_nights_seen() {
        let conn = db();
        conn.execute_batch("INSERT INTO sleep_nights (id,started_at,trigger,status,model,summary) VALUES ('night1','2026-12-17','manual','done','model','Learned a fact');").unwrap();
        let f = facts::Fact {
            id: "a".into(),
            text: "Levels loaded from JSON".into(),
            status: "active".into(),
            night_id: Some("night1".into()),
            sources: vec!["message1".into()],
            chats: vec![facts::ChatRef {
                id: "chat1".into(),
                title: "Level design".into(),
                date: "2026-12-17".into(),
            }],
            ..Default::default()
        };
        facts::insert(&conn, &f).unwrap();
        let result = browse(&conn).unwrap();
        let fact = &result["entries"][0];
        assert_eq!(fact["sources"][0], "message1");
        assert_eq!(fact["nightId"], "night1");
        assert_eq!(fact["chats"][0]["title"], "Level design");
        let seen: Option<String> = conn
            .query_row(
                "SELECT seen_at FROM sleep_nights WHERE id='night1'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert!(seen.is_none());
    }
    #[test]
    fn connections_cross_nights_exclude_retired_and_do_not_compare_different_models() {
        let conn = db();
        for (id, status, model, night) in [
            ("a", "active", "model-a", "n1"),
            ("b", "active", "model-b", "n2"),
            ("c", "stale", "model-a", "n1"),
        ] {
            facts::insert(
                &conn,
                &facts::Fact {
                    id: id.into(),
                    text: "Levels loaded from validated JSON files".into(),
                    project_id: id.into(),
                    status: status.into(),
                    night_id: Some(night.into()),
                    embedding: Some(vec![1.0, 0.0]),
                    embed_model: Some(model.into()),
                    ..Default::default()
                },
            )
            .unwrap();
        }
        let links = connections(&conn, "a").unwrap();
        assert_eq!(links.as_array().unwrap().len(), 1);
        assert_eq!(links[0]["id"], "fact:b");
        assert_eq!(links[0]["method"], "word overlap");
        assert_eq!(links[0]["crossProject"], true);
    }
    #[test]
    fn context_respects_disabled_memories() {
        let conn = db();
        crate::db::set_setting(&conn, "memory", r#"{"useMemories":false}"#).unwrap();
        let result = context(&conn, Path::new("/unused"), None, 8192).unwrap();
        assert_eq!(result[0]["text"], "");
        assert!(
            result[1]["text"]
                .as_str()
                .unwrap()
                .contains("hasn't slept yet")
        );
    }
}

/// Opt-in local verification using the production readers, never migrations.
#[cfg(test)]
mod desktop_snapshot_verification {
    #[test]
    #[ignore = "requires explicit local database and output paths"]
    fn export_read_only_snapshot() {
        let db = std::env::var("OUTREIN_VERIFY_DB").expect("OUTREIN_VERIFY_DB");
        let out = std::env::var("OUTREIN_VERIFY_OUTPUT").expect("OUTREIN_VERIFY_OUTPUT");
        let path = std::path::Path::new(&db);
        let conn =
            rusqlite::Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
                .unwrap();
        conn.execute_batch("PRAGMA query_only=ON; BEGIN DEFERRED;")
            .unwrap();
        let data = super::browse(&conn).unwrap();
        let ideas = crate::synthesis::list(&conn).unwrap();
        let layers = super::context(&conn, path.parent().unwrap(), None, 32768).unwrap();
        let snapshot = serde_json::json!({ "data": data, "ideas": ideas, "layers": layers });
        conn.execute_batch("ROLLBACK").unwrap();
        std::fs::write(out, serde_json::to_vec(&snapshot).unwrap()).unwrap();
    }
}
