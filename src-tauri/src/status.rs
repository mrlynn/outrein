//! Read-only `outrein_status`: the model, memory, connections and voice in
//! use right now. The report names things and says on or off. It never
//! includes keys, tokens, URLs, file contents, memory text or personal notes.

use rusqlite::Connection;
use serde_json::{Value, json};

use crate::mcp::McpManager;

pub const STATUS_TOOL: &str = "outrein_status";

pub fn tool_def() -> Value {
    json!({
        "type": "function",
        "function": {
            "name": STATUS_TOOL,
            "description": "Read the model, memory, connections and voice in use.",
            "parameters": {
                "type": "object",
                "properties": {}
            }
        }
    })
}

/// Run the tool. Arguments are ignored: the answer is the current snapshot.
pub fn run(state: &crate::AppState, model: &str) -> (bool, String) {
    let conn = state.db.lock().unwrap();
    (true, report(&conn, &state.mcp, model))
}

/// Names, on/off states and counts from the current settings.
pub fn report(conn: &Connection, mcp: &McpManager, model: &str) -> String {
    let mut out = String::from("Outrein status. Names, on or off, and counts only.\n");
    let model = model.trim();
    if model.is_empty() {
        out.push_str("Model: none\n");
    } else {
        out.push_str("Model: ");
        out.push_str(model);
        out.push('\n');
    }

    match crate::memory::load(conn) {
        Ok(memory) => {
            out.push_str(&format!("Memory: {}\n", on_off(memory.use_memories)));
            out.push_str(&format!("Memory suggestions: {}\n", on_off(memory.suggest)));
            out.push_str(&format!(
                "Look back at earlier chats: {}\n",
                on_off(memory.past_chats)
            ));
        }
        Err(_) => out.push_str("Memory: unknown\n"),
    }
    let kept = crate::memory::list(conn)
        .map(|rows| rows.len())
        .unwrap_or(0);
    out.push_str(&format!("Memories kept: {kept}\n"));

    match crate::connect::load(conn) {
        Ok(apps) => {
            out.push_str(&format!("Calendar: {}\n", on_off(apps.calendar)));
            out.push_str(&format!("Reminders: {}\n", on_off(apps.reminders)));
            out.push_str(&format!("Contacts: {}\n", on_off(apps.contacts)));
        }
        Err(_) => out.push_str("Calendar, Reminders and Contacts: unknown\n"),
    }

    match crate::connect::web::view(conn, mcp) {
        Ok(apps) => {
            for app in apps {
                out.push_str(&format!("{}: {}\n", app.name, on_off(app.on)));
            }
        }
        Err(_) => out.push_str("Web apps: unknown\n"),
    }

    match crate::db::list_mcp_servers(conn) {
        Ok(servers) => {
            let on = servers.iter().filter(|s| s.enabled).count();
            out.push_str(&format!(
                "Other servers: {on} on, {} listed\n",
                servers.len()
            ));
            for server in servers {
                out.push_str(&format!("{}: {}\n", server.name, on_off(server.enabled)));
            }
        }
        Err(_) => out.push_str("Other servers: unknown\n"),
    }

    match crate::backend::load(conn) {
        Ok(servers) => {
            let names: Vec<&str> = servers
                .iter()
                .filter(|s| s.enabled)
                .map(|s| s.name.as_str())
                .collect();
            if names.is_empty() {
                out.push_str("Model servers on: none\n");
            } else {
                out.push_str("Model servers on: ");
                out.push_str(&names.join(", "));
                out.push('\n');
            }
        }
        Err(_) => out.push_str("Model servers on: unknown\n"),
    }

    match crate::websearch::load(conn) {
        Ok(search) => {
            let provider = search.provider.trim();
            if provider.is_empty() || provider == "off" {
                out.push_str("Web search: off\n");
            } else {
                out.push_str(&format!(
                    "Web search: {provider}, ready {}\n",
                    on_off(search.ready())
                ));
            }
        }
        Err(_) => out.push_str("Web search: unknown\n"),
    }

    out.push_str("Talk model: ");
    out.push_str(crate::talkvoice::current_name());
    out.push('\n');
    out.push_str(
        "Read-aloud voice: chosen in Settings. This report does not include that choice.\n",
    );
    out
}

fn on_off(on: bool) -> &'static str {
    if on { "on" } else { "off" }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::{BackendConfig, Kind};
    use crate::memory::MemorySettings;

    fn secrets_conn() -> Connection {
        let conn = crate::db::open_in_memory().unwrap();
        crate::memory::save(
            &conn,
            MemorySettings {
                name: "ZeldaSecretName".into(),
                about_you: "Private about-you note".into(),
                style: "Secret style".into(),
                use_memories: true,
                suggest: false,
                past_chats: true,
            },
        )
        .unwrap();
        crate::memory::add(&conn, "Private memory sentence about a trip", None).unwrap();
        crate::connect::set(&conn, crate::connect::App::Calendar, true).unwrap();
        crate::db::set_setting(&conn, "connected_web_apps", r#"["notion"]"#).unwrap();
        let backends = vec![BackendConfig {
            id: "custom".into(),
            name: "Studio".into(),
            kind: Kind::OpenAi,
            base_url: "http://user:url-secret-token@127.0.0.1:9".into(),
            api_key: Some("sk-live-SECRETTOKEN-9f3a".into()),
            key_ref: Some("backend.custom".into()),
            enabled: true,
            builtin: false,
            auto: false,
            hosted: None,
        }];
        crate::db::set_setting(
            &conn,
            "backends",
            &serde_json::to_string(&backends).unwrap(),
        )
        .unwrap();
        crate::db::set_setting(
            &conn,
            crate::websearch::SETTING_WEB_SEARCH,
            r#"{"provider":"brave","url":"http://search.example/secret-path","apiKey":"brave-SECRET-KEY","results":5}"#,
        )
        .unwrap();
        crate::db::insert_mcp_server(
            &conn,
            &crate::mcp::ServerConfig {
                id: "notes".into(),
                name: "Notes".into(),
                command: "/secret/bin/notes-server".into(),
                args: vec![],
                env: [("TOKEN".into(), "env-SECRET-VALUE".into())]
                    .into_iter()
                    .collect(),
                enabled: true,
                url: Some("https://mcp.example/secret-endpoint".into()),
                headers: [("Authorization".into(), "Bearer header-SECRET".into())]
                    .into_iter()
                    .collect(),
                auth_token: None,
            },
        )
        .unwrap();
        conn.execute(
            "UPDATE mcp_servers SET auth_token = ?1 WHERE id = ?2",
            rusqlite::params!["mcp-AUTH-TOKEN-secret", "notes"],
        )
        .unwrap();
        conn
    }

    #[test]
    fn status_reports_names_and_on_off_states() {
        let conn = secrets_conn();
        let text = report(&conn, &McpManager::default(), "engine::tiny");
        assert!(text.contains("Model: engine::tiny"), "{text}");
        assert!(text.contains("Memory: on"), "{text}");
        assert!(text.contains("Memory suggestions: off"), "{text}");
        assert!(text.contains("Look back at earlier chats: on"), "{text}");
        assert!(text.contains("Memories kept: 1"), "{text}");
        assert!(text.contains("Calendar: on"), "{text}");
        assert!(text.contains("Reminders: off"), "{text}");
        assert!(text.contains("Notion: on"), "{text}");
        assert!(text.contains("Notes: on"), "{text}");
        assert!(text.contains("Studio"), "{text}");
        assert!(text.contains("Web search: brave"), "{text}");
        assert!(text.contains(crate::talkvoice::current_name()), "{text}");
        assert!(text.contains("Read-aloud voice:"), "{text}");
    }

    #[test]
    fn status_never_prints_secrets_tokens_or_personal_data() {
        let conn = secrets_conn();
        let text = report(&conn, &McpManager::default(), "engine::tiny");
        for secret in [
            "ZeldaSecretName",
            "Private about-you note",
            "Secret style",
            "Private memory sentence about a trip",
            "sk-live-SECRETTOKEN-9f3a",
            "url-secret-token",
            "brave-SECRET-KEY",
            "secret-path",
            "env-SECRET-VALUE",
            "header-SECRET",
            "mcp-AUTH-TOKEN-secret",
            "/secret/bin/notes-server",
            "https://mcp.example/secret-endpoint",
            "backend.custom",
        ] {
            assert!(
                !text.contains(secret),
                "status output leaked {secret}:\n{text}"
            );
        }
    }

    #[test]
    fn status_tool_is_read_only_and_needs_no_question() {
        let def = tool_def();
        assert_eq!(def["function"]["name"], STATUS_TOOL);
        assert!(def["function"]["parameters"]["required"].is_null());
    }
}
