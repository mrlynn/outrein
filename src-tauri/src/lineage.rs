//! Who a model came from: base, fine-tune, quantization, merge, or adapter.
//!
//! A link is cited when a model card or Ollama names the parent and the relation.
//! A link is inferred when this app had to guess the relation, or guessed the
//! parent from a shared family and a quantization suffix. Inferred links stay
//! marked. The cache is additive, so an older database keeps working offline.

use std::collections::{HashMap, HashSet};

use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};

use crate::error::AppResult;
use crate::ollama::OllamaShow;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "camelCase")]
pub enum Relation {
    Finetune,
    Quantized,
    Merge,
    Adapter,
}

impl Relation {
    pub fn as_str(self) -> &'static str {
        match self {
            Relation::Finetune => "finetune",
            Relation::Quantized => "quantized",
            Relation::Merge => "merge",
            Relation::Adapter => "adapter",
        }
    }

    fn parse(text: &str) -> Option<Self> {
        match text.trim().to_ascii_lowercase().as_str() {
            "finetune" | "fine-tune" | "finetuned" => Some(Relation::Finetune),
            "quantized" | "quantization" => Some(Relation::Quantized),
            "merge" | "merged" => Some(Relation::Merge),
            "adapter" => Some(Relation::Adapter),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LineageLink {
    pub child_id: String,
    pub parent_id: String,
    pub relation: Relation,
    /// Where the parent and the relation were read.
    pub citation: String,
    pub inferred: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LineageNode {
    pub id: String,
    pub label: String,
    pub installed: bool,
    pub downloads: Option<u64>,
    pub family: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LineageGraph {
    pub focus: Option<String>,
    pub nodes: Vec<LineageNode>,
    pub links: Vec<LineageLink>,
    pub offline: bool,
    pub note: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedHub {
    pub node: LineageNode,
    pub links: Vec<LineageLink>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalModel {
    pub name: String,
    pub family: Option<String>,
    pub installed: bool,
}

pub fn hub_id(repo: &str) -> String {
    format!("hf:{repo}")
}

pub fn ollama_id(name: &str) -> String {
    format!("ollama::{name}")
}

/// Reads `base_model`, `base_model_relation`, and `base_model:*` tags from a model card.
pub fn parse_hub_json(body: &str) -> Result<ParsedHub, String> {
    let value: serde_json::Value =
        serde_json::from_str(body).map_err(|err| format!("model card is not JSON: {err}"))?;
    parse_hub_value(&value)
}

pub fn parse_hub_value(value: &serde_json::Value) -> Result<ParsedHub, String> {
    let id = value
        .get("id")
        .or_else(|| value.get("modelId"))
        .and_then(|item| item.as_str())
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .ok_or("model card has no id")?;
    let tags = string_list(value.get("tags"));
    let card = value.get("cardData").filter(|item| item.is_object());
    let declared = card
        .and_then(|item| item.get("base_model_relation"))
        .and_then(|item| item.as_str())
        .and_then(Relation::parse);
    let card_parents = card
        .and_then(|item| item.get("base_model"))
        .map(string_values)
        .unwrap_or_default();
    let child_id = hub_id(id);
    let mut links = Vec::new();

    for tag in &tags {
        let Some((tagged, parent)) = parse_base_tag(tag) else {
            continue;
        };
        let parent_id = parent_id_for(&parent);
        if parent_id == child_id {
            continue;
        }
        if let Some(relation) = tagged {
            links.push(LineageLink {
                child_id: child_id.clone(),
                parent_id,
                relation,
                citation: format!("Hugging Face tag `{tag}` on {id}"),
                inferred: false,
            });
        } else {
            links.push(link_for_parent(
                &child_id,
                parent_id,
                declared,
                &tags,
                &format!("Hugging Face tag `{tag}` on {id}"),
            ));
        }
    }

    for parent in &card_parents {
        let parent_id = parent_id_for(parent);
        if parent_id == child_id || links.iter().any(|link| link.parent_id == parent_id) {
            continue;
        }
        links.push(link_for_parent(
            &child_id,
            parent_id,
            declared,
            &tags,
            &format!("Hugging Face model card base_model on {id}"),
        ));
    }

    Ok(ParsedHub {
        node: LineageNode {
            id: child_id,
            label: id.to_string(),
            installed: false,
            downloads: value.get("downloads").and_then(json_u64),
            family: None,
        },
        links: merge_links(links),
    })
}

fn link_for_parent(
    child_id: &str,
    parent_id: String,
    declared: Option<Relation>,
    tags: &[String],
    source: &str,
) -> LineageLink {
    if let Some(relation) = declared {
        LineageLink {
            child_id: child_id.to_string(),
            parent_id,
            relation,
            citation: format!("{source}. base_model_relation is {}.", relation.as_str()),
            inferred: false,
        }
    } else {
        let (relation, why) = infer_relation(tags);
        LineageLink {
            child_id: child_id.to_string(),
            parent_id,
            relation,
            citation: format!(
                "{source}. The card does not name the relation, so this is inferred as {why}."
            ),
            inferred: true,
        }
    }
}

/// `base_model:finetune:org/name` cites a relation. `base_model:org/name` does not.
fn parse_base_tag(tag: &str) -> Option<(Option<Relation>, String)> {
    let rest = tag.trim().strip_prefix("base_model:")?.trim();
    if rest.is_empty() {
        return None;
    }
    for name in ["finetune", "quantized", "merge", "adapter"] {
        if let Some(parent) = rest.strip_prefix(&format!("{name}:")) {
            let parent = parent.trim();
            if parent.is_empty() {
                return None;
            }
            return Some((Relation::parse(name), parent.to_string()));
        }
    }
    Some((None, rest.to_string()))
}

fn infer_relation(tags: &[String]) -> (Relation, &'static str) {
    let blob = tags
        .iter()
        .map(|tag| tag.to_ascii_lowercase())
        .collect::<Vec<_>>()
        .join(" ");
    if blob.contains("mergekit") || blob.split_whitespace().any(|tag| tag == "merge") {
        return (Relation::Merge, "a merge");
    }
    if blob.contains("adapter") || blob.contains("lora") || blob.contains("peft") {
        return (Relation::Adapter, "an adapter");
    }
    if blob.contains("gguf") || blob.contains("quant") {
        return (Relation::Quantized, "a quantization");
    }
    (Relation::Finetune, "a fine-tune")
}

fn parent_id_for(parent: &str) -> String {
    if parent.contains('/') {
        hub_id(parent)
    } else {
        ollama_id(parent)
    }
}

/// Ollama `parent_model`, quantization, and the Modelfile `FROM` line.
pub fn links_from_show(name: &str, show: &OllamaShow) -> Vec<LineageLink> {
    let child_id = ollama_id(name);
    let mut links = Vec::new();
    if let Some(parent) = show
        .parent_model
        .as_deref()
        .map(str::trim)
        .filter(|parent| !parent.is_empty())
    {
        let parent_id = parent_id_for(parent);
        if parent_id != child_id {
            links.push(ollama_parent_link(&child_id, &parent_id, parent, show));
        }
    } else if let Some(parent) = from_line(&show.modelfile) {
        let parent_id = parent_id_for(&parent);
        if parent_id != child_id {
            let (relation, inferred) = if show.quantization.is_some() {
                (Relation::Quantized, true)
            } else {
                (Relation::Finetune, true)
            };
            links.push(LineageLink {
                child_id,
                parent_id,
                relation,
                citation: format!(
                    "Ollama Modelfile FROM `{parent}` on {name}. The file names the parent and not the relation, so this is inferred."
                ),
                inferred,
            });
        }
    }
    links
}

fn ollama_parent_link(
    child_id: &str,
    parent_id: &str,
    parent: &str,
    show: &OllamaShow,
) -> LineageLink {
    if let Some(quant) = show.quantization.as_deref() {
        LineageLink {
            child_id: child_id.to_string(),
            parent_id: parent_id.to_string(),
            relation: Relation::Quantized,
            citation: format!(
                "Ollama details.parent_model `{parent}` and quantization_level `{quant}`"
            ),
            inferred: false,
        }
    } else {
        LineageLink {
            child_id: child_id.to_string(),
            parent_id: parent_id.to_string(),
            relation: Relation::Finetune,
            citation: format!(
                "Ollama details.parent_model `{parent}` names the parent. The relation is not declared, so this is inferred as a fine-tune."
            ),
            inferred: true,
        }
    }
}

fn from_line(modelfile: &str) -> Option<String> {
    modelfile.lines().find_map(|line| {
        let rest = line.trim().strip_prefix("FROM ")?;
        let name = rest.split_whitespace().next()?.trim();
        if name.is_empty() || name == "." || name.eq_ignore_ascii_case("scratch") {
            None
        } else {
            Some(name.to_string())
        }
    })
}

/// When two installed models share a family and one name adds a quant suffix, the link is inferred.
pub fn infer_quant_siblings(models: &[LocalModel]) -> Vec<LineageLink> {
    let mut links = Vec::new();
    for child in models {
        if child.family.as_deref().unwrap_or("").is_empty() {
            continue;
        }
        let Some(suffix_at) = quant_suffix_index(&child.name) else {
            continue;
        };
        let stem = child.name[..suffix_at].trim_end_matches(['-', ':', '_', '.']);
        if stem.is_empty() {
            continue;
        }
        for parent in models {
            if parent.name == child.name {
                continue;
            }
            if parent.family != child.family {
                continue;
            }
            if !parent.name.eq_ignore_ascii_case(stem) {
                continue;
            }
            links.push(LineageLink {
                child_id: ollama_id(&child.name),
                parent_id: ollama_id(&parent.name),
                relation: Relation::Quantized,
                citation: format!(
                    "Inferred: `{}` shares the {} family with `{}` and its name adds a quantization suffix.",
                    child.name,
                    child.family.as_deref().unwrap_or("same"),
                    parent.name
                ),
                inferred: true,
            });
        }
    }
    links
}

fn quant_suffix_index(name: &str) -> Option<usize> {
    let lower = name.to_ascii_lowercase();
    let markers = [
        "-q2", "-q3", "-q4", "-q5", "-q6", "-q8", ":q2", ":q3", ":q4", ":q5", ":q6", ":q8",
        "-fp16", "-f16", "-bf16", "_q4", "_q5", "_q8",
    ];
    markers
        .iter()
        .filter_map(|marker| lower.rfind(marker))
        .min()
}

pub fn merge_links(links: Vec<LineageLink>) -> Vec<LineageLink> {
    let mut kept: HashMap<(String, String, Relation), LineageLink> = HashMap::new();
    for link in links {
        let key = (link.child_id.clone(), link.parent_id.clone(), link.relation);
        match kept.get(&key) {
            Some(existing) if !existing.inferred && link.inferred => {}
            _ => {
                kept.insert(key, link);
            }
        }
    }
    let mut out: Vec<_> = kept.into_values().collect();
    out.sort_by(|a, b| {
        (&a.child_id, &a.parent_id, a.relation.as_str()).cmp(&(
            &b.child_id,
            &b.parent_id,
            b.relation.as_str(),
        ))
    });
    out
}

pub fn upsert_edges(conn: &Connection, links: &[LineageLink]) -> AppResult<()> {
    let now = chrono::Utc::now().to_rfc3339();
    for link in links {
        conn.execute(
            "INSERT INTO lineage_edges (child_id, parent_id, relation, citation, inferred, fetched_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(child_id, parent_id, relation) DO UPDATE SET
                citation = excluded.citation,
                inferred = excluded.inferred,
                fetched_at = excluded.fetched_at
             WHERE lineage_edges.inferred != 0 OR excluded.inferred = 0",
            params![
                link.child_id,
                link.parent_id,
                link.relation.as_str(),
                link.citation,
                link.inferred as i64,
                now,
            ],
        )?;
    }
    Ok(())
}

pub fn load_edges(conn: &Connection) -> AppResult<Vec<LineageLink>> {
    let mut stmt = conn.prepare(
        "SELECT child_id, parent_id, relation, citation, inferred FROM lineage_edges ORDER BY child_id, parent_id",
    )?;
    let rows = stmt
        .query_map([], |row| {
            let relation: String = row.get(2)?;
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                relation,
                row.get::<_, String>(3)?,
                row.get::<_, i64>(4)? != 0,
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    let mut links = Vec::new();
    for (child_id, parent_id, relation, citation, inferred) in rows {
        let Some(relation) = Relation::parse(&relation) else {
            continue;
        };
        links.push(LineageLink {
            child_id,
            parent_id,
            relation,
            citation,
            inferred,
        });
    }
    Ok(links)
}

pub fn cached_hub_bodies(conn: &Connection) -> AppResult<Vec<(String, String)>> {
    let mut stmt =
        conn.prepare("SELECT key, body FROM hub_cache WHERE key LIKE 'model:%' ORDER BY key")?;
    let rows = stmt
        .query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows
        .into_iter()
        .filter_map(|(key, body)| {
            key.strip_prefix("model:")
                .map(|repo| (repo.to_string(), body))
        })
        .collect())
}

pub fn build_graph(
    focus: Option<&str>,
    installed: &[LocalModel],
    extras: &[LineageNode],
    links: Vec<LineageLink>,
    offline: bool,
) -> LineageGraph {
    let mut links = merge_links(links);
    let installed_ids: HashSet<String> = installed
        .iter()
        .map(|model| ollama_id(&model.name))
        .collect();
    let mut nodes: HashMap<String, LineageNode> = HashMap::new();
    for model in installed {
        nodes.insert(
            ollama_id(&model.name),
            LineageNode {
                id: ollama_id(&model.name),
                label: model.name.clone(),
                installed: model.installed,
                downloads: None,
                family: model.family.clone(),
            },
        );
    }
    for extra in extras {
        nodes
            .entry(extra.id.clone())
            .or_insert_with(|| extra.clone());
    }
    for link in &links {
        nodes
            .entry(link.child_id.clone())
            .or_insert_with(|| named_node(&link.child_id));
        nodes
            .entry(link.parent_id.clone())
            .or_insert_with(|| named_node(&link.parent_id));
    }
    for node in nodes.values_mut() {
        if installed_ids.contains(&node.id) {
            node.installed = true;
        }
    }
    attach_installed_copies(&nodes, &mut links);
    let mut graph = LineageGraph {
        focus: focus.map(str::to_string),
        nodes: nodes.into_values().collect(),
        links,
        offline,
        note: String::new(),
    };
    graph.nodes.sort_by(|a, b| a.label.cmp(&b.label));
    if let Some(focus_id) = focus {
        graph = component(graph, focus_id);
    }
    if graph.note.is_empty() {
        graph.note = note_for(graph.offline, graph.links.is_empty(), focus.is_some());
    }
    graph
}

/// An installed copy whose name matches a card, and that has no link of its own, is kept in the family.
fn attach_installed_copies(nodes: &HashMap<String, LineageNode>, links: &mut Vec<LineageLink>) {
    let installed: Vec<LineageNode> = nodes
        .values()
        .filter(|node| node.installed)
        .cloned()
        .collect();
    for model in installed {
        if links
            .iter()
            .any(|link| link.child_id == model.id || link.parent_id == model.id)
        {
            continue;
        }
        let name = alnum(&model.label);
        if name.len() < 4 {
            continue;
        }
        let mut best: Option<(usize, String, String)> = None;
        for node in nodes.values() {
            if node.id == model.id {
                continue;
            }
            let label = alnum(&node.label);
            if label.len() < 4 || (!label.contains(&name) && !name.contains(&label)) {
                continue;
            }
            let rank = if name == label { 0 } else { label.len() };
            match &best {
                Some((current, _, _)) if *current <= rank => {}
                _ => best = Some((rank, node.id.clone(), node.label.clone())),
            }
        }
        if let Some((_, parent_id, parent_label)) = best {
            let relation = if quant_suffix_index(&model.label).is_some() {
                Relation::Quantized
            } else {
                Relation::Finetune
            };
            links.push(LineageLink {
                child_id: model.id,
                parent_id,
                relation,
                citation: format!(
                    "Inferred: `{}` is installed here and its name matches `{parent_label}`. The card does not name this copy.",
                    model.label
                ),
                inferred: true,
            });
        }
    }
}

fn alnum(value: &str) -> String {
    value
        .chars()
        .filter(|ch| ch.is_ascii_alphanumeric())
        .flat_map(|ch| ch.to_lowercase())
        .collect()
}

fn named_node(id: &str) -> LineageNode {
    let label = id
        .strip_prefix("hf:")
        .or_else(|| id.strip_prefix("ollama::"))
        .unwrap_or(id)
        .to_string();
    LineageNode {
        id: id.to_string(),
        label,
        installed: false,
        downloads: None,
        family: None,
    }
}

fn component(mut graph: LineageGraph, focus: &str) -> LineageGraph {
    let Some(focus_id) = resolve_focus(&graph, focus) else {
        graph.nodes.clear();
        graph.links.clear();
        graph.note = if graph.offline {
            note_for(true, true, true)
        } else {
            "No lineage is recorded for this model. Authors often leave the base model off the card.".into()
        };
        graph.focus = Some(focus.to_string());
        return graph;
    };
    let mut keep = HashSet::from([focus_id.clone()]);
    loop {
        let before = keep.len();
        for link in &graph.links {
            if keep.contains(&link.child_id) {
                keep.insert(link.parent_id.clone());
            }
            if keep.contains(&link.parent_id) {
                keep.insert(link.child_id.clone());
            }
        }
        if keep.len() == before {
            break;
        }
    }
    graph.nodes.retain(|node| keep.contains(&node.id));
    graph
        .links
        .retain(|link| keep.contains(&link.child_id) && keep.contains(&link.parent_id));
    graph.focus = Some(focus_id);
    graph
}

fn resolve_focus(graph: &LineageGraph, focus: &str) -> Option<String> {
    if graph.nodes.iter().any(|node| node.id == focus) {
        return Some(focus.to_string());
    }
    let tail = focus.rsplit(['/', ':']).next().unwrap_or(focus);
    graph
        .nodes
        .iter()
        .find(|node| node.label == focus || node.label.ends_with(tail) || node.id.ends_with(focus))
        .map(|node| node.id.clone())
}

fn note_for(offline: bool, empty: bool, focused: bool) -> String {
    if empty && offline {
        return "Hugging Face is unreachable, and nothing is saved for this model yet.".into();
    }
    if empty && focused {
        return "No lineage is recorded for this model. Authors often leave the base model off the card.".into();
    }
    if empty {
        return "No lineage is recorded yet. Open a model card while online, or install a model whose Ollama info names a parent.".into();
    }
    if offline {
        return "Hugging Face did not respond. This is the saved copy, plus models installed here."
            .into();
    }
    String::new()
}

fn string_list(value: Option<&serde_json::Value>) -> Vec<String> {
    value
        .and_then(|item| item.as_array())
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

fn string_values(value: &serde_json::Value) -> Vec<String> {
    if let Some(text) = value.as_str() {
        let text = text.trim();
        return if text.is_empty() {
            Vec::new()
        } else {
            vec![text.to_string()]
        };
    }
    value
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.as_str())
                .map(str::trim)
                .filter(|text| !text.is_empty())
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

fn json_u64(value: &serde_json::Value) -> Option<u64> {
    value
        .as_u64()
        .or_else(|| value.as_i64().filter(|n| *n >= 0).map(|n| n as u64))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ollama::{self, Ollama};

    #[test]
    fn every_relation_is_cited_and_a_bare_tag_is_inferred() {
        let cards: serde_json::Value =
            serde_json::from_str(include_str!("../fixtures/hf_lineage.json")).unwrap();
        let cards = cards.as_array().unwrap();
        let parsed: Vec<ParsedHub> = cards
            .iter()
            .map(|card| parse_hub_value(card).unwrap())
            .collect();
        let by_label = |label: &str| parsed.iter().find(|item| item.node.label == label).unwrap();

        let instruct = by_label("Org/Instruct");
        assert_eq!(instruct.links.len(), 1);
        assert_eq!(instruct.links[0].relation, Relation::Finetune);
        assert!(!instruct.links[0].inferred);
        assert!(
            instruct.links[0]
                .citation
                .contains("base_model:finetune:Org/Base")
        );
        assert_eq!(instruct.links[0].parent_id, "hf:Org/Base");

        let quant = by_label("Org/Quant");
        assert_eq!(quant.links[0].relation, Relation::Quantized);
        assert!(!quant.links[0].inferred);
        assert!(quant.links[0].citation.contains("quantized"));

        let merged = by_label("Org/Merged");
        assert_eq!(merged.links.len(), 2);
        assert!(
            merged
                .links
                .iter()
                .all(|link| link.relation == Relation::Merge)
        );
        assert!(merged.links.iter().all(|link| !link.inferred));
        assert!(merged.links.iter().any(|link| link.parent_id == "hf:Org/A"));
        assert!(merged.links.iter().any(|link| link.parent_id == "hf:Org/B"));

        let adapter = by_label("Org/Adapter");
        assert_eq!(adapter.links[0].relation, Relation::Adapter);
        assert!(!adapter.links[0].inferred);
        assert!(adapter.links[0].citation.contains("adapter"));

        let inferred = by_label("Org/Inferred");
        assert_eq!(inferred.links.len(), 1);
        assert_eq!(inferred.links[0].relation, Relation::Quantized);
        assert!(inferred.links[0].inferred);
        assert!(inferred.links[0].citation.contains("inferred"));
        assert!(inferred.links[0].citation.contains("base_model:Org/Base"));
    }

    #[test]
    fn the_shipped_model_card_infers_a_fine_tune() {
        let parsed = parse_hub_json(include_str!("../fixtures/hf_model.json")).unwrap();
        assert_eq!(parsed.node.id, "hf:Qwen/Qwen2.5-7B-Instruct");
        assert_eq!(parsed.links.len(), 1);
        assert_eq!(parsed.links[0].parent_id, "hf:Qwen/Qwen2.5-7B");
        assert_eq!(parsed.links[0].relation, Relation::Finetune);
        assert!(parsed.links[0].inferred, "{}", parsed.links[0].citation);
        assert!(
            parsed.links[0]
                .citation
                .contains("Qwen/Qwen2.5-7B-Instruct")
        );
    }

    #[test]
    fn ollama_quantization_is_cited_and_a_family_suffix_is_inferred() {
        let show = ollama::parse_show(include_str!("../fixtures/ollama_show.json")).unwrap();
        let links = links_from_show("qwen2.5:7b", &show);
        assert_eq!(links.len(), 1);
        assert_eq!(links[0].child_id, "ollama::qwen2.5:7b");
        assert_eq!(links[0].parent_id, "ollama::qwen2.5");
        assert_eq!(links[0].relation, Relation::Quantized);
        assert!(!links[0].inferred);
        assert!(links[0].citation.contains("parent_model"));
        assert!(links[0].citation.contains("Q4_K_M"));

        let siblings = infer_quant_siblings(&[
            LocalModel {
                name: "qwen2.5:7b".into(),
                family: Some("qwen2".into()),
                installed: true,
            },
            LocalModel {
                name: "qwen2.5:7b-q4_k_m".into(),
                family: Some("qwen2".into()),
                installed: true,
            },
            LocalModel {
                name: "llama3.1:8b".into(),
                family: Some("llama".into()),
                installed: true,
            },
        ]);
        assert_eq!(siblings.len(), 1);
        assert!(siblings[0].inferred);
        assert_eq!(siblings[0].relation, Relation::Quantized);
        assert_eq!(siblings[0].parent_id, "ollama::qwen2.5:7b");
        assert_eq!(siblings[0].child_id, "ollama::qwen2.5:7b-q4_k_m");
    }

    #[test]
    fn cache_and_migration_keep_an_older_database_readable() {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        crate::db::migrate_to(&conn, 15).unwrap();
        crate::db::set_setting(&conn, "vram_budget_gb", "auto").unwrap();
        conn.execute(
            "INSERT INTO probe_sessions (id, title, models, created_at) VALUES ('s', 'Check', '[]', '2026-12-01T00:00:00Z')",
            [],
        )
        .unwrap();
        crate::db::migrate(&conn).unwrap();
        let version: i64 = conn
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .unwrap();
        assert_eq!(version, crate::db::MIGRATIONS.len() as i64);
        let link = LineageLink {
            child_id: "hf:Org/Instruct".into(),
            parent_id: "hf:Org/Base".into(),
            relation: Relation::Finetune,
            citation: "Hugging Face tag `base_model:finetune:Org/Base` on Org/Instruct".into(),
            inferred: false,
        };
        upsert_edges(&conn, std::slice::from_ref(&link)).unwrap();
        crate::db::migrate(&conn).unwrap();
        let loaded = load_edges(&conn).unwrap();
        assert_eq!(loaded, vec![link]);
        let setting = crate::db::get_setting(&conn, "vram_budget_gb").unwrap();
        assert_eq!(setting.as_deref(), Some("auto"));
        let sessions: i64 = conn
            .query_row("SELECT COUNT(*) FROM probe_sessions", [], |row| row.get(0))
            .unwrap();
        assert_eq!(sessions, 1);
    }

    #[test]
    fn an_offline_graph_uses_the_cache_and_says_so() {
        let cached = vec![LineageLink {
            child_id: "hf:Qwen/Qwen2.5-7B-Instruct".into(),
            parent_id: "hf:Qwen/Qwen2.5-7B".into(),
            relation: Relation::Finetune,
            citation: "saved card".into(),
            inferred: true,
        }];
        let graph = build_graph(
            Some("hf:Qwen/Qwen2.5-7B-Instruct"),
            &[LocalModel {
                name: "qwen2.5:7b".into(),
                family: Some("qwen2".into()),
                installed: true,
            }],
            &[],
            cached,
            true,
        );
        assert!(graph.offline);
        assert!(graph.note.contains("saved copy"));
        assert!(
            graph
                .links
                .iter()
                .any(|link| link.child_id == "hf:Qwen/Qwen2.5-7B-Instruct")
        );
        assert!(
            graph
                .nodes
                .iter()
                .any(|node| node.id == "hf:Qwen/Qwen2.5-7B")
        );
        let missing = build_graph(Some("hf:Missing/Model"), &[], &[], Vec::new(), true);
        assert!(missing.offline);
        assert!(missing.links.is_empty());
        assert!(missing.note.contains("unreachable"));
    }

    #[tokio::test]
    async fn a_fake_ollama_show_and_a_closed_hub_agree_with_the_fixtures() {
        let show_body = include_str!("../fixtures/ollama_show.json");
        let url = fake_show(show_body).await;
        let show = Ollama::new(&url).show("qwen2.5:7b").await.unwrap();
        let links = links_from_show("qwen2.5:7b", &show);
        assert_eq!(links[0].relation, Relation::Quantized);
        assert!(!links[0].inferred);

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        drop(listener);
        let hub = crate::huggingface::Hub::with_base(format!("http://{addr}")).unwrap();
        let err = hub.model("Qwen/Qwen2.5-7B-Instruct").await.unwrap_err();
        let message = err.to_string();
        assert!(
            message.contains("Hugging Face")
                || message.contains("reach")
                || message.contains("respond"),
            "{message}"
        );

        let conn = crate::db::open_in_memory().unwrap();
        crate::catalog::cache_put(
            &conn,
            "model:Qwen/Qwen2.5-7B-Instruct",
            include_str!("../fixtures/hf_model.json"),
        )
        .unwrap();
        let bodies = cached_hub_bodies(&conn).unwrap();
        assert_eq!(bodies.len(), 1);
        let parsed = parse_hub_json(&bodies[0].1).unwrap();
        upsert_edges(&conn, &parsed.links).unwrap();
        let graph = build_graph(
            Some("hf:Qwen/Qwen2.5-7B-Instruct"),
            &[LocalModel {
                name: "qwen2.5:7b".into(),
                family: Some("qwen2".into()),
                installed: true,
            }],
            &[parsed.node],
            load_edges(&conn).unwrap(),
            true,
        );
        assert!(graph.offline);
        assert!(
            graph
                .links
                .iter()
                .any(|link| link.inferred && link.relation == Relation::Finetune)
        );
        assert!(
            graph
                .nodes
                .iter()
                .any(|node| node.installed && node.id == "ollama::qwen2.5:7b")
        );
    }

    async fn fake_show(body: &str) -> String {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let body = body.to_string();
        tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.unwrap();
            let mut buf = vec![0u8; 8192];
            let _ = sock.read(&mut buf).await.unwrap();
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = sock.write_all(resp.as_bytes()).await;
        });
        format!("http://{addr}")
    }
}
