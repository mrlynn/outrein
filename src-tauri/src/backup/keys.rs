//! Keys stay out of a backup.
//!
//! Most are in the Keychain and never reach the database. The rest are blanked
//! in the snapshot: fields with a key's name in the settings, and in a
//! connection's environment and headers everything that isn't plainly harmless,
//! because nothing there says which values are secret. A connection that lost
//! something is switched off, so it doesn't start without its key.
//!
//! On the Mac the backup was made on, the keys are still there. [`fill`] puts
//! them back from the data in use, and [`missing`] says what is left to add.

use std::path::Path;

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::db;
use crate::error::AppResult;
use crate::secrets;
use crate::sleep::{REDACTED, scrub};

/// Something whose key was left out, and where the key was.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyGap {
    /// What the person calls it.
    pub label: String,
    place: Place,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "in", content = "id")]
enum Place {
    /// An account in the Keychain.
    Keychain(String),
    /// A row in `settings`.
    Setting(String),
    /// A row in `mcp_servers`.
    Connection(String),
}

fn is_key_name(name: &str) -> bool {
    let plain: String = name
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect::<String>()
        .to_lowercase();
    matches!(
        plain.as_str(),
        "apikey" | "authtoken" | "accesstoken" | "token" | "password" | "secret" | "clientsecret"
    )
}

/// Blanks every field with a key's name. Returns the `name` of the closest
/// object around each one.
fn blank(value: &mut Value, around: Option<&str>, hit: &mut Vec<Option<String>>) {
    match value {
        Value::Object(map) => {
            let own = map.get("name").and_then(Value::as_str).map(str::to_string);
            let around = own.as_deref().or(around);
            for (k, v) in map.iter_mut() {
                if is_key_name(k) && v.as_str().is_some_and(|s| !s.trim().is_empty()) {
                    *v = Value::String(String::new());
                    hit.push(around.map(str::to_string));
                } else {
                    blank(v, around, hit);
                }
            }
        }
        Value::Array(list) => list.iter_mut().for_each(|v| blank(v, around, hit)),
        // A server's address can carry a password.
        Value::String(s) if s.contains("://") => {
            let (clean, n) = scrub(s);
            if n > 0 {
                *s = clean;
                hit.push(around.map(str::to_string));
            }
        }
        _ => {}
    }
}

fn harmless(value: &str) -> bool {
    let v = value.trim();
    v.is_empty()
        || v.len() <= 5 && v.chars().all(|c| c.is_ascii_digit())
        || matches!(v.to_lowercase().as_str(), "true" | "false" | "on" | "off")
        || (v.starts_with('/') || v.starts_with("~/")) && scrub(v).1 == 0
}

fn harmless_header(name: &str) -> bool {
    matches!(
        name.to_lowercase().as_str(),
        "accept" | "content-type" | "user-agent"
    )
}

fn blank_args(args: &mut [String]) -> bool {
    let mut hit = false;
    let mut after_flag = false;
    for a in args {
        let flag = a.starts_with('-') && !a.contains('=');
        if after_flag && !flag {
            *a = REDACTED.into();
            hit = true;
        } else {
            let (clean, n) = scrub(a);
            if n > 0 {
                *a = clean;
                hit = true;
            }
        }
        let name = a.trim_start_matches('-').to_lowercase();
        after_flag = flag
            && ["key", "token", "secret", "password", "auth", "header"]
                .iter()
                .any(|w| name.contains(w));
    }
    hit
}

struct Row {
    id: String,
    name: String,
    args: String,
    env: String,
    headers: String,
    url: Option<String>,
    token: Option<String>,
}

fn rows(conn: &Connection) -> AppResult<Vec<Row>> {
    let mut stmt =
        conn.prepare("SELECT id, name, args, env, headers, url, auth_token FROM mcp_servers")?;
    let rows = stmt.query_map([], |r| {
        Ok(Row {
            id: r.get(0)?,
            name: r.get(1)?,
            args: r.get(2)?,
            env: r.get(3)?,
            headers: r.get(4)?,
            url: r.get(5)?,
            token: r.get(6)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

fn blank_map(raw: &str, keep: impl Fn(&str, &str) -> bool) -> (String, bool) {
    let mut map: Map<String, Value> = serde_json::from_str(raw).unwrap_or_default();
    let mut hit = false;
    for (k, v) in map.iter_mut() {
        if !v.as_str().is_some_and(|s| s.is_empty() || keep(k, s)) {
            *v = Value::String(String::new());
            hit = true;
        }
    }
    (Value::Object(map).to_string(), hit)
}

/// Blanks the keys in a snapshot of the database, and lists them together with
/// the ones that are in the Keychain.
pub fn leave_out(copy: &Connection, data_dir: &Path) -> AppResult<Vec<KeyGap>> {
    crate::telemetry::leave_out(copy)?;
    let mut gaps: Vec<KeyGap> = Vec::new();
    let settings: Vec<(String, String)> = copy
        .prepare("SELECT key, value FROM settings")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_, _>>()?;
    for (key, raw) in settings {
        let Ok(mut value) = serde_json::from_str::<Value>(&raw) else {
            continue;
        };
        let mut hit = Vec::new();
        blank(&mut value, None, &mut hit);
        if hit.is_empty() {
            continue;
        }
        db::set_setting(copy, &key, &value.to_string())?;
        for name in hit {
            let label = match (key.as_str(), name) {
                (crate::websearch::SETTING_WEB_SEARCH, _) => "Web search".into(),
                (crate::imagegen::SETTING_IMAGE_GEN, _) => "Image server".into(),
                (_, Some(name)) => name,
                (key, None) => key.replace('_', " "),
            };
            gaps.push(KeyGap {
                label,
                place: Place::Setting(key.clone()),
            });
        }
    }
    for row in rows(copy)? {
        let mut args: Vec<String> = serde_json::from_str(&row.args).unwrap_or_default();
        let in_args = blank_args(&mut args);
        let (env, in_env) = blank_map(&row.env, |_, v| harmless(v));
        let (headers, in_headers) = blank_map(&row.headers, |k, _| harmless_header(k));
        let (url, in_url) = match &row.url {
            Some(u) => {
                let (u, n) = scrub(u);
                (Some(u), n > 0)
            }
            None => (None, false),
        };
        let in_table = row.token.is_some_and(|t| !t.trim().is_empty());
        if in_args || in_env || in_headers || in_url || in_table {
            copy.execute(
                "UPDATE mcp_servers SET args = ?2, env = ?3, headers = ?4, url = ?5,
                    auth_token = NULL, enabled = 0 WHERE id = ?1",
                params![
                    row.id,
                    serde_json::to_string(&args).unwrap_or_default(),
                    env,
                    headers,
                    url
                ],
            )?;
            gaps.push(KeyGap {
                label: row.name.clone(),
                place: Place::Connection(row.id.clone()),
            });
        }
        let account = secrets::mcp_account(&row.id);
        if secrets::get(&account).is_some() {
            gaps.push(KeyGap {
                label: row.name,
                place: Place::Keychain(account),
            });
        }
    }
    for (label, account) in crate::backend::saved_keys(copy)? {
        gaps.push(KeyGap {
            label,
            place: Place::Keychain(account),
        });
    }
    if secrets::get(crate::websearch::TAVILY_ACCOUNT).is_some() {
        gaps.push(KeyGap {
            label: "Web search".into(),
            place: Place::Keychain(crate::websearch::TAVILY_ACCOUNT.into()),
        });
    }
    for plugin in crate::plugins::list(data_dir) {
        for key in &plugin.secrets {
            gaps.push(KeyGap {
                label: plugin.name.clone(),
                place: Place::Keychain(secrets::plugin_account(&plugin.id, key)),
            });
        }
    }
    Ok(gaps)
}

/// Copies keys that are blank in `into` from the same place in `from`. Items
/// of a list are the same when their `id` is.
fn fill_value(into: &mut Value, from: &Value) {
    match (into, from) {
        (Value::Object(into), Value::Object(from)) => {
            let lost = into.get("apiKey").is_some_and(|k| k == "");
            for (k, v) in into.iter_mut() {
                let Some(old) = from.get(k) else { continue };
                if is_key_name(k) && v.as_str() == Some("") {
                    *v = old.clone();
                } else {
                    fill_value(v, old);
                }
            }
            // A backup from before server keys moved to the Keychain.
            if let Some(account) = from.get("keyRef").filter(|r| r.is_string())
                && lost
            {
                into.insert("keyRef".into(), account.clone());
            }
        }
        (Value::Array(into), Value::Array(from)) => {
            for v in into {
                if let Some(id) = v.get("id").cloned()
                    && let Some(old) = from.iter().find(|o| o.get("id") == Some(&id))
                {
                    fill_value(v, old);
                }
            }
        }
        // Only when it is the same address apart from the key.
        (Value::String(into), Value::String(from))
            if into.contains(REDACTED) && scrub(from).0 == *into =>
        {
            into.clone_from(from);
        }
        _ => {}
    }
}

/// Puts the keys that were blanked back into `restored`, where `live`, the data
/// in use on this Mac, still has them.
pub fn fill(restored: &Connection, live: &Connection, gaps: &[KeyGap]) -> AppResult<()> {
    for gap in gaps {
        match &gap.place {
            Place::Keychain(_) => {}
            Place::Setting(key) => {
                let (Some(raw), Some(old)) =
                    (db::get_setting(restored, key)?, db::get_setting(live, key)?)
                else {
                    continue;
                };
                if let (Ok(mut value), Ok(old)) = (
                    serde_json::from_str::<Value>(&raw),
                    serde_json::from_str::<Value>(&old),
                ) {
                    fill_value(&mut value, &old);
                    db::set_setting(restored, key, &value.to_string())?;
                }
            }
            Place::Connection(id) => {
                let old = live
                    .query_row(
                        "SELECT command, args, env, headers, url, enabled FROM mcp_servers
                         WHERE id = ?1",
                        [id],
                        |r| {
                            Ok((
                                r.get::<_, String>(0)?,
                                r.get::<_, String>(1)?,
                                r.get::<_, String>(2)?,
                                r.get::<_, String>(3)?,
                                r.get::<_, Option<String>>(4)?,
                                r.get::<_, bool>(5)?,
                            ))
                        },
                    )
                    .optional()?;
                if let Some((command, args, env, headers, url, enabled)) = old {
                    restored.execute(
                        "UPDATE mcp_servers SET args = ?3, env = ?4, headers = ?5, url = ?6,
                            enabled = ?7 WHERE id = ?1 AND command = ?2",
                        params![id, command, args, env, headers, url, enabled],
                    )?;
                }
            }
        }
    }
    Ok(())
}

/// What still has no key after [`fill`]. `scope` is the restored folder's.
pub fn missing(
    restored: &Connection,
    scope: Option<&str>,
    gaps: &[KeyGap],
) -> AppResult<Vec<String>> {
    let mut out: Vec<String> = Vec::new();
    for gap in gaps {
        let gone = match &gap.place {
            Place::Keychain(account) => secrets::get_in(scope, account).is_none(),
            Place::Setting(key) => db::get_setting(restored, key)?.is_some_and(|raw| {
                serde_json::from_str::<Value>(&raw).is_ok_and(|v| has_blank(&v, &gap.label))
            }),
            Place::Connection(id) => rows(restored)?.iter().any(|r| {
                r.id == *id
                    && [&r.args, &r.env, &r.headers]
                        .into_iter()
                        .chain(r.url.as_ref())
                        .any(|t| t.contains(REDACTED) || t.contains("\"\""))
            }),
        };
        if gone && !out.contains(&gap.label) {
            out.push(gap.label.clone());
        }
    }
    Ok(out)
}

/// Whether a key is blank in the object `label` names, or in one without a name.
fn has_blank(value: &Value, label: &str) -> bool {
    match value {
        Value::Object(map) => {
            let ours = map
                .get("name")
                .and_then(Value::as_str)
                .is_none_or(|n| n == label);
            map.iter().any(|(k, v)| match v {
                Value::String(s) => {
                    ours && (is_key_name(k) && s.is_empty() || s.contains(REDACTED))
                }
                v => has_blank(v, label),
            })
        }
        Value::Array(list) => list.iter().any(|v| has_blank(v, label)),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_key_blanked_before_the_keychain_is_found_there() {
        let live = json!([
            {"id": "a", "apiKey": null, "keyRef": "server.1"},
            {"id": "b", "apiKey": null, "keyRef": "server.2"},
        ]);
        let mut old = json!([{"id": "a", "apiKey": ""}, {"id": "b", "apiKey": null}]);
        fill_value(&mut old, &live);
        assert_eq!(old[0], live[0]);
        assert_eq!(old[1], json!({"id": "b", "apiKey": null}), "it had no key");
    }
}
