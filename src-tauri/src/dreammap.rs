//! The Dream Journal's map of one night: what Outrein read, what it learned,
//! and the threads it found between them.
//!
//! A night already knows most of its own edges: a fact came from a chat, was
//! filed on a page, in a project; a memory change came from chats and rewrites
//! older memories. What it never wrote down are the echoes, the places where
//! something learned tonight sounds like something it knew before, often in
//! another project, or like one of the person's own preferences. Those are
//! worked out here when the journal asks, from the facts graph (`facts.rs`),
//! with embeddings when the facts have them and word overlap when they don't.
//!
//! Nothing is stored: the map is a view of tables the night already wrote.

use std::collections::{BTreeMap, HashMap, HashSet};

use rusqlite::{Connection, params};
use serde::Serialize;

use crate::error::AppResult;
use crate::facts::{self, Fact};
use crate::night::{self, NightDetail};

/// How alike two facts must be before the map draws an echo between them.
const ECHO: f32 = facts::RELATED;
/// Preferences are short and general, so they echo a fact at a lower bar.
const PREFERENCE_ECHO: f32 = 0.45;
/// Older facts drawn in for each fact learned tonight.
const ECHOES_PER_FACT: usize = 2;
/// The most older facts the map draws in, so a long history stays readable.
const MAX_KNOWN: usize = 28;
/// The most facts learned tonight that the map draws.
const MAX_FACTS: usize = 90;

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MapNode {
    pub id: String,
    /// you | project | chat | page | fact | memory | known | old-memory
    pub kind: String,
    pub label: String,
    /// The project it sits in, when it has one.
    pub project_id: Option<String>,
    /// A proposal's status (pending, kept, applied, held…), or a known fact's.
    pub status: Option<String>,
    /// What it opens: a chat id for chats, a proposal id for facts and memories.
    pub ref_id: Option<String>,
    /// True for what this night learned or read, false for what it already knew.
    pub tonight: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MapLink {
    pub source: String,
    pub target: String,
    /// from (chat → what it taught) | filed (fact → page) | in (page or chat → project)
    /// | about (memory → you) | changes (old memory → new) | echo (alike, same project)
    /// | bridge (alike, across projects or between a preference and a project).
    pub kind: String,
    /// 0..1, how alike, for echoes and bridges. 1 otherwise.
    pub strength: f32,
}

#[derive(Debug, Clone, Default, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DreamMap {
    pub nodes: Vec<MapNode>,
    pub links: Vec<MapLink>,
    /// Project id → name, for every project on the map.
    pub projects: BTreeMap<String, String>,
}

struct Builder {
    map: DreamMap,
    seen: HashSet<String>,
    linked: HashSet<(String, String)>,
}

impl Builder {
    fn node(&mut self, n: MapNode) -> String {
        let id = n.id.clone();
        if self.seen.insert(id.clone()) {
            self.map.nodes.push(n);
        }
        id
    }
    fn link(&mut self, source: &str, target: &str, kind: &str, strength: f32) {
        if source == target {
            return;
        }
        let key = if source < target {
            (source.to_string(), target.to_string())
        } else {
            (target.to_string(), source.to_string())
        };
        if self.linked.insert(key) {
            self.map.links.push(MapLink {
                source: source.into(),
                target: target.into(),
                kind: kind.into(),
                strength: (strength * 100.0).round() / 100.0,
            });
        }
    }
    fn has(&self, id: &str) -> bool {
        self.seen.contains(id)
    }
}

fn project_node(b: &mut Builder, id: &str, name: &str) -> String {
    b.map.projects.insert(id.to_string(), name.to_string());
    b.node(MapNode {
        id: format!("p:{id}"),
        kind: "project".into(),
        label: name.into(),
        project_id: Some(id.into()),
        status: None,
        ref_id: Some(id.into()),
        tonight: true,
    })
}

/// The project each chat belongs to, for the chats the night read.
fn chat_projects(conn: &Connection, ids: &[String]) -> AppResult<HashMap<String, String>> {
    let mut out = HashMap::new();
    let mut stmt = conn
        .prepare("SELECT project_id FROM conversations WHERE id = ?1 AND project_id IS NOT NULL")?;
    for id in ids {
        if let Ok(p) = stmt.query_row(params![id], |r| r.get::<_, String>(0)) {
            out.insert(id.clone(), p);
        }
    }
    Ok(out)
}

fn similar(a: &Fact, b: &Fact) -> f32 {
    facts::similarity(
        (&a.text, a.embedding.as_deref()),
        (&b.text, b.embedding.as_deref()),
    )
}

/// The map of one night, for the Dream Journal.
pub fn night_map(conn: &Connection, id: &str) -> AppResult<DreamMap> {
    let detail = night::night_detail(conn, id)?;
    let all_facts = facts::list(conn, None, &[]).unwrap_or_default();
    build(conn, &detail, &all_facts)
}

fn build(conn: &Connection, detail: &NightDetail, all_facts: &[Fact]) -> AppResult<DreamMap> {
    let mut b = Builder {
        map: DreamMap::default(),
        seen: HashSet::new(),
        linked: HashSet::new(),
    };
    let names: HashMap<String, String> = crate::projects::list(conn)?
        .into_iter()
        .map(|p| (p.id, p.name))
        .collect();
    let you = b.node(MapNode {
        id: "you".into(),
        kind: "you".into(),
        label: "You".into(),
        project_id: None,
        status: None,
        ref_id: None,
        tonight: true,
    });
    for (pid, name) in &detail.projects {
        project_node(&mut b, pid, name);
    }

    // Every chat the night drew from, and the project it lives in.
    let mut chat_ids: Vec<String> = Vec::new();
    for p in &detail.proposals {
        for c in &p.chats {
            if !chat_ids.contains(&c.id) {
                chat_ids.push(c.id.clone());
            }
        }
    }
    let chat_project = chat_projects(conn, &chat_ids)?;

    // What it learned: facts on pages, and memory changes about the person.
    // Rejected and wrong proposals stay off the map; the person said no.
    let mut fact_node_of_text: HashMap<String, String> = HashMap::new();
    let mut fact_count = 0;
    for p in &detail.proposals {
        if matches!(p.status.as_str(), "rejected" | "wrong") {
            continue;
        }
        let node = if p.target == "memory" {
            let m = b.node(MapNode {
                id: format!("m:{}", p.id),
                kind: "memory".into(),
                label: if p.op == "retire" {
                    p.memories
                        .first()
                        .and_then(|m| m.text.clone())
                        .unwrap_or_else(|| p.text.clone())
                } else {
                    p.text.clone()
                },
                project_id: None,
                status: Some(p.status.clone()),
                ref_id: Some(p.id.clone()),
                tonight: true,
            });
            b.link(&m, &you, "about", 1.0);
            for old in &p.memories {
                let Some(text) = &old.text else { continue };
                let o = b.node(MapNode {
                    id: format!("om:{}", old.id),
                    kind: "old-memory".into(),
                    label: text.clone(),
                    project_id: None,
                    status: None,
                    ref_id: None,
                    tonight: false,
                });
                b.link(&o, &m, "changes", 1.0);
            }
            m
        } else {
            if fact_count >= MAX_FACTS {
                continue;
            }
            fact_count += 1;
            let f = b.node(MapNode {
                id: format!("f:{}", p.id),
                kind: "fact".into(),
                label: p.text.clone(),
                project_id: p.project_id.clone(),
                status: Some(p.status.clone()),
                ref_id: Some(p.id.clone()),
                tonight: true,
            });
            fact_node_of_text.insert(norm(&p.text), f.clone());
            if let Some(pid) = &p.project_id {
                let proj = match names.get(pid) {
                    Some(n) => project_node(&mut b, pid, n),
                    None => format!("p:{pid}"),
                };
                match p.page.as_deref().filter(|s| !s.is_empty()) {
                    Some(page) => {
                        let pg = b.node(MapNode {
                            id: format!("pg:{pid}:{page}"),
                            kind: "page".into(),
                            label: p.title.clone().unwrap_or_else(|| page_title(page)),
                            project_id: Some(pid.clone()),
                            status: None,
                            ref_id: Some(page.into()),
                            tonight: true,
                        });
                        b.link(&f, &pg, "filed", 1.0);
                        if b.has(&proj) {
                            b.link(&pg, &proj, "in", 1.0);
                        }
                    }
                    None if b.has(&proj) => b.link(&f, &proj, "in", 1.0),
                    None => {}
                }
            }
            f
        };
        for c in &p.chats {
            let cn = b.node(MapNode {
                id: format!("c:{}", c.id),
                kind: "chat".into(),
                label: c.title.clone(),
                project_id: chat_project.get(&c.id).cloned(),
                status: None,
                ref_id: Some(c.id.clone()),
                tonight: true,
            });
            b.link(&cn, &node, "from", 1.0);
        }
    }
    // A chat sits in its project; a chat outside projects hangs off what it taught.
    for (chat, pid) in &chat_project {
        if let Some(name) = names.get(pid) {
            let proj = project_node(&mut b, pid, name);
            b.link(&format!("c:{chat}"), &proj, "in", 1.0);
        }
    }

    // The echoes: tonight's facts against everything it knew before.
    let tonight: Vec<&Fact> = all_facts
        .iter()
        .filter(|f| f.night_id.as_deref() == Some(detail.night.id.as_str()))
        .collect();
    let node_for = |f: &Fact, m: &HashMap<String, String>| m.get(&norm(&f.text)).cloned();
    let before: Vec<&Fact> = all_facts
        .iter()
        .filter(|f| f.night_id.as_deref() != Some(detail.night.id.as_str()))
        .filter(|f| f.status == "active")
        .collect();
    let mut candidates: Vec<(f32, String, &Fact)> = Vec::new();
    for t in &tonight {
        let Some(tn) = node_for(t, &fact_node_of_text) else {
            continue;
        };
        let mut best: Vec<(f32, &Fact)> = before
            .iter()
            .map(|o| (similar(t, o), *o))
            .filter(|(s, _)| *s >= ECHO)
            .collect();
        best.sort_by(|a, b| b.0.total_cmp(&a.0));
        for (s, o) in best.into_iter().take(ECHOES_PER_FACT) {
            candidates.push((s, tn.clone(), o));
        }
    }
    candidates.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut known = 0;
    for (s, tn, o) in candidates {
        let on = format!("k:{}", o.id);
        if !b.has(&on) {
            if known >= MAX_KNOWN {
                continue;
            }
            known += 1;
            b.node(MapNode {
                id: on.clone(),
                kind: "known".into(),
                label: o.text.clone(),
                project_id: Some(o.project_id.clone()).filter(|p| !p.is_empty()),
                status: Some(o.status.clone()),
                ref_id: o.chats.first().map(|c| c.id.clone()),
                tonight: false,
            });
            if let Some(name) = names.get(&o.project_id) {
                let proj = project_node(&mut b, &o.project_id, name);
                b.link(&on, &proj, "in", 1.0);
            }
        }
        let tp = b
            .map
            .nodes
            .iter()
            .find(|n| n.id == tn)
            .and_then(|n| n.project_id.clone());
        let kind = if tp.as_deref() == Some(o.project_id.as_str()) {
            "echo"
        } else {
            "bridge"
        };
        b.link(&tn, &on, kind, s);
    }
    // Tonight's facts that echo each other across projects.
    for (i, a) in tonight.iter().enumerate() {
        for c in &tonight[i + 1..] {
            if a.project_id == c.project_id {
                continue;
            }
            let s = similar(a, c);
            if s < ECHO {
                continue;
            }
            if let (Some(x), Some(y)) = (
                node_for(a, &fact_node_of_text),
                node_for(c, &fact_node_of_text),
            ) {
                b.link(&x, &y, "bridge", s);
            }
        }
    }

    // Preferences that reach into the work: a memory that sounds like a fact.
    let memories: Vec<(String, String)> = b
        .map
        .nodes
        .iter()
        .filter(|n| n.kind == "memory")
        .map(|n| (n.id.clone(), n.label.clone()))
        .collect();
    let work: Vec<(String, String)> = b
        .map
        .nodes
        .iter()
        .filter(|n| n.kind == "fact" || n.kind == "known")
        .map(|n| (n.id.clone(), n.label.clone()))
        .collect();
    for (mid, mt) in &memories {
        let mut best: Vec<(f32, &String)> = work
            .iter()
            .map(|(id, t)| (facts::overlap(mt, t), id))
            .filter(|(s, _)| *s >= PREFERENCE_ECHO)
            .collect();
        best.sort_by(|a, b| b.0.total_cmp(&a.0));
        for (s, w) in best.into_iter().take(2) {
            b.link(mid, w, "bridge", s);
        }
    }

    // Links whose ends never made it onto the map are dropped.
    let ids: HashSet<String> = b.map.nodes.iter().map(|n| n.id.clone()).collect();
    b.map
        .links
        .retain(|l| ids.contains(&l.source) && ids.contains(&l.target));
    Ok(b.map)
}

fn norm(s: &str) -> String {
    s.trim().trim_end_matches('.').to_lowercase()
}

/// `pages/decisions/difficulty.md` → `Difficulty`.
fn page_title(page: &str) -> String {
    let stem = page
        .rsplit('/')
        .next()
        .unwrap_or(page)
        .trim_end_matches(".md");
    let mut words = stem.replace(['-', '_'], " ");
    if let Some(first) = words.get(0..1) {
        words.replace_range(0..1, &first.to_uppercase());
    }
    words
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::night::{NightSummary, ProposalView, SourceChat};

    fn db() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        crate::db::migrate(&conn).unwrap();
        conn.execute_batch(
            "INSERT INTO projects (id, name, created_at, updated_at) VALUES ('pa', 'Breakout', '2026-12-01', '2026-12-01');
             INSERT INTO projects (id, name, created_at, updated_at) VALUES ('pb', 'Arcade site', '2026-12-01', '2026-12-01');
             INSERT INTO conversations (id, title, created_at, updated_at, project_id) VALUES ('c1', 'Levels refactor', '2026-12-13', '2026-12-13', 'pa');",
        )
        .unwrap();
        conn
    }

    fn proposal(
        id: &str,
        target: &str,
        project: Option<&str>,
        text: &str,
        chat: &str,
    ) -> ProposalView {
        ProposalView {
            id: id.into(),
            night_id: "n1".into(),
            target: target.into(),
            op: if target == "memory" {
                "add".into()
            } else {
                "append".into()
            },
            project_id: project.map(str::to_string),
            status: if target == "memory" {
                "pending".into()
            } else {
                "applied".into()
            },
            text: text.into(),
            page: (target == "wiki").then(|| "pages/components/levels.md".into()),
            title: None,
            reason: None,
            verdict: None,
            error: None,
            memories: vec![],
            chats: vec![SourceChat {
                id: chat.into(),
                title: "Levels refactor".into(),
                date: "2026-12-13".into(),
            }],
            sources: vec![],
        }
    }

    fn detail(proposals: Vec<ProposalView>) -> NightDetail {
        NightDetail {
            night: NightSummary {
                id: "n1".into(),
                started_at: "2026-12-14T02:00:00Z".into(),
                ended_at: Some("2026-12-14T02:20:00Z".into()),
                trigger: "manual".into(),
                status: "done".into(),
                model: "m".into(),
                summary: String::new(),
                error: None,
                pending: 1,
                seen: false,
                chats: None,
                messages: None,
                items: None,
            },
            since: None,
            stages: vec![],
            stats: serde_json::Value::Null,
            applied: serde_json::Value::Null,
            dropped: 0,
            proposals,
            writes: vec![],
            projects: BTreeMap::from([("pa".to_string(), "Breakout".to_string())]),
        }
    }

    fn fact(id: &str, project: &str, night: &str, text: &str) -> Fact {
        Fact {
            id: id.into(),
            project_id: project.into(),
            kind: "fact".into(),
            text: text.into(),
            status: "active".into(),
            night_id: Some(night.into()),
            ..Default::default()
        }
    }

    fn link<'a>(m: &'a DreamMap, a: &str, b: &str) -> Option<&'a MapLink> {
        m.links
            .iter()
            .find(|l| (l.source == a && l.target == b) || (l.source == b && l.target == a))
    }

    #[test]
    fn a_fact_hangs_from_its_chat_page_and_project() {
        let conn = db();
        let d = detail(vec![proposal(
            "w1",
            "wiki",
            Some("pa"),
            "Levels live in src/levels.json.",
            "c1",
        )]);
        let m = build(&conn, &d, &[]).unwrap();
        assert_eq!(link(&m, "c:c1", "f:w1").unwrap().kind, "from");
        assert_eq!(
            link(&m, "f:w1", "pg:pa:pages/components/levels.md")
                .unwrap()
                .kind,
            "filed"
        );
        assert_eq!(
            link(&m, "pg:pa:pages/components/levels.md", "p:pa")
                .unwrap()
                .kind,
            "in"
        );
        assert_eq!(link(&m, "c:c1", "p:pa").unwrap().kind, "in");
        let page = m.nodes.iter().find(|n| n.kind == "page").unwrap();
        assert_eq!(page.label, "Levels");
    }

    #[test]
    fn a_fact_that_sounds_like_another_project_bridges_to_it() {
        let conn = db();
        let d = detail(vec![proposal(
            "w1",
            "wiki",
            Some("pa"),
            "Levels load from src/levels.json at start.",
            "c1",
        )]);
        let all = vec![
            fact(
                "f-new",
                "pa",
                "n1",
                "Levels load from src/levels.json at start.",
            ),
            fact(
                "f-old",
                "pb",
                "n0",
                "The arcade site loads levels from src/levels.json at start.",
            ),
            fact("f-far", "pb", "n0", "Deploys go out on Fridays."),
        ];
        let m = build(&conn, &d, &all).unwrap();
        let l = link(&m, "f:w1", "k:f-old").expect("an echo to the older fact");
        assert_eq!(l.kind, "bridge");
        assert!(
            m.nodes.iter().any(|n| n.id == "p:pb"),
            "the other project joins the map"
        );
        assert!(!m.nodes.iter().any(|n| n.id == "k:f-far"));
    }

    #[test]
    fn a_memory_hangs_off_you_and_said_no_stays_off() {
        let conn = db();
        let mut no = proposal("p2", "memory", None, "Uses Emacs.", "c1");
        no.status = "rejected".into();
        let d = detail(vec![
            proposal("p1", "memory", None, "Never uses Tailwind.", "c1"),
            no,
        ]);
        let m = build(&conn, &d, &[]).unwrap();
        assert_eq!(link(&m, "m:p1", "you").unwrap().kind, "about");
        assert!(!m.nodes.iter().any(|n| n.id == "m:p2"));
    }

    #[test]
    fn page_titles_read_like_titles() {
        assert_eq!(page_title("pages/decisions/difficulty.md"), "Difficulty");
        assert_eq!(page_title("pages/game-loop.md"), "Game loop");
    }
}
