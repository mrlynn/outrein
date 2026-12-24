//! Web search, through a provider the user picks: a SearXNG instance (which
//! can run on the same Mac) or the Brave and Tavily Search APIs. Off until one is set up,
//! so a fresh install sends nothing anywhere.
//!
//! Results change from day to day, which makes runs harder to repeat, so the
//! exact results the model saw are kept in the tool result, where Runs and
//! the transcript show them.

use std::time::Duration;

use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::db;
use crate::error::{AppError, AppResult};

pub const WEB_SEARCH_TOOL: &str = "web_search";
pub const SETTING_WEB_SEARCH: &str = "web_search";
pub const TAVILY_URL: &str = "https://api.tavily.com/search";
pub const TAVILY_ACCOUNT: &str = "web_search.tavily";
const BRAVE_URL: &str = "https://api.search.brave.com/res/v1/web/search";
pub const MAX_RESULTS: u32 = 10;
const SNIPPET_CHARS: usize = 300;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WebSearchSettings {
    /// `off`, `searxng`, `brave` or `tavily`.
    #[serde(default = "off")]
    pub provider: String,
    /// The SearXNG instance, such as `http://localhost:8080`.
    #[serde(default)]
    pub url: String,
    /// A typed API key. Tavily keys are moved to the secret store on save.
    #[serde(default)]
    pub api_key: String,
    /// How many results the model gets when it doesn't ask for a number.
    #[serde(default = "default_results")]
    pub results: u32,
}

fn off() -> String {
    "off".into()
}

fn default_results() -> u32 {
    5
}

impl Default for WebSearchSettings {
    fn default() -> Self {
        Self {
            provider: off(),
            url: String::new(),
            api_key: String::new(),
            results: default_results(),
        }
    }
}

impl WebSearchSettings {
    /// Whether the tool can be offered: a provider with what it needs.
    pub fn ready(&self) -> bool {
        match self.provider.as_str() {
            "searxng" => !self.url.trim().is_empty(),
            "brave" => !self.api_key.trim().is_empty(),
            "tavily" => tavily_key(self).is_some(),
            _ => false,
        }
    }
}

pub fn load(conn: &Connection) -> AppResult<WebSearchSettings> {
    Ok(db::get_setting(conn, SETTING_WEB_SEARCH)?
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default())
}

pub fn save(conn: &Connection, mut settings: WebSearchSettings) -> AppResult<WebSearchSettings> {
    settings.provider = settings.provider.trim().to_lowercase();
    settings.url = settings.url.trim().trim_end_matches('/').to_string();
    settings.api_key = settings.api_key.trim().to_string();
    settings.results = settings.results.clamp(1, MAX_RESULTS);
    match settings.provider.as_str() {
        "off" | "brave" | "tavily" => {}
        "searxng" => {
            if !settings.url.is_empty()
                && !(settings.url.starts_with("http://") || settings.url.starts_with("https://"))
            {
                return Err(AppError::Other(
                    "the SearXNG address must start with http:// or https://".into(),
                ));
            }
        }
        other => {
            return Err(AppError::Other(format!(
                "`{other}` is not a search provider: use off, searxng, brave or tavily"
            )));
        }
    }
    if settings.provider == "tavily" && !settings.api_key.is_empty() {
        crate::secrets::set(TAVILY_ACCOUNT, &settings.api_key)?;
        settings.api_key.clear();
    }
    db::set_setting(
        conn,
        SETTING_WEB_SEARCH,
        &serde_json::to_string(&settings).unwrap_or_else(|_| "{}".into()),
    )?;
    Ok(settings)
}

/// Resolve server-side only. Development reads the repository's .env.local
/// without mutating process environment; packaged apps use env or Keychain.
fn key_from_dotenv(path: &std::path::Path) -> Option<String> {
    dotenvy::from_path_iter(path)
        .ok()?
        .filter_map(Result::ok)
        .find(|(key, value)| key == "TAVILY_API_KEY" && !value.trim().is_empty())
        .map(|(_, value)| value.trim().to_string())
}
pub fn tavily_key(settings: &WebSearchSettings) -> Option<String> {
    if !settings.api_key.trim().is_empty() {
        return Some(settings.api_key.trim().to_string());
    }
    std::env::var("TAVILY_API_KEY")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .or_else(|| {
            if cfg!(debug_assertions) {
                key_from_dotenv(
                    &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../.env.local"),
                )
            } else {
                None
            }
        })
        .or_else(|| crate::secrets::get(TAVILY_ACCOUNT))
}
/// Only availability crosses IPC; environment/Keychain credentials stay in Rust.
pub fn public_settings(settings: WebSearchSettings) -> Value {
    let available = tavily_key(&WebSearchSettings::default()).is_some();
    let mut value = json!(settings);
    value["tavilyKeyAvailable"] = json!(available);
    if settings.provider == "tavily" {
        value["apiKey"] = json!("");
    }
    value
}
pub fn tavily_request(
    http: &reqwest::Client,
    settings: &WebSearchSettings,
    query: &str,
    count: u32,
    period: Option<&str>,
) -> Result<reqwest::RequestBuilder, String> {
    let key = tavily_key(settings).ok_or_else(|| {
        "Set TAVILY_API_KEY in .env.local or configure a Tavily key in Settings → Tools."
            .to_string()
    })?;
    let mut body = json!({"query":query,"topic":if period.is_some() {"news"} else {"general"},"max_results":count.clamp(1,20),"search_depth":"basic","include_answer":false,"include_raw_content":false,"include_images":false});
    if let Some(period) = period {
        body["time_range"] = json!(period);
        body["include_published_date"] = json!(true);
    }
    Ok(http.post(TAVILY_URL).bearer_auth(key.trim()).json(&body))
}

pub fn tool_def(settings: &WebSearchSettings) -> Value {
    json!({
        "type": "function",
        "function": {
            "name": WEB_SEARCH_TOOL,
            "description": "Search the web. Returns titles, URLs and short snippets. Read a result in full with fetch_url.",
            "parameters": {
                "type": "object",
                "required": ["query"],
                "properties": {
                    "query": { "type": "string", "description": "What to search for" },
                    "count": {
                        "type": "integer",
                        "description": format!("How many results, 1 to {MAX_RESULTS}. Default {}.", settings.results)
                    }
                }
            }
        }
    })
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchResult {
    pub title: String,
    pub url: String,
    pub snippet: String,
}

fn clip(text: &str) -> String {
    let text = crate::tools::html_to_text(text);
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.chars().count() <= SNIPPET_CHARS {
        return text;
    }
    let mut out: String = text.chars().take(SNIPPET_CHARS).collect();
    out.push('…');
    out
}

fn parse_searxng(body: &Value) -> Vec<SearchResult> {
    body["results"]
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(|r| {
                    Some(SearchResult {
                        title: clip(r["title"].as_str()?),
                        url: r["url"].as_str()?.to_string(),
                        snippet: clip(r["content"].as_str().unwrap_or_default()),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

fn parse_brave(body: &Value) -> Vec<SearchResult> {
    body["web"]["results"]
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(|r| {
                    Some(SearchResult {
                        title: clip(r["title"].as_str()?),
                        url: r["url"].as_str()?.to_string(),
                        snippet: clip(r["description"].as_str().unwrap_or_default()),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

/// What the model reads: a numbered list, or a plain sentence when empty.
pub fn render(query: &str, provider: &str, results: &[SearchResult]) -> String {
    if results.is_empty() {
        return format!("No results for \"{query}\" ({provider}). Try other words.");
    }
    let mut out = format!("Results for \"{query}\" ({provider}):\n");
    for (i, r) in results.iter().enumerate() {
        out.push_str(&format!("\n{}. {}\n   {}\n", i + 1, r.title, r.url));
        if !r.snippet.is_empty() {
            out.push_str(&format!("   {}\n", r.snippet));
        }
    }
    out
}

pub async fn search(
    http: &reqwest::Client,
    settings: &WebSearchSettings,
    query: &str,
    count: Option<u32>,
) -> Result<Vec<SearchResult>, String> {
    let query = query.trim();
    if query.is_empty() {
        return Err("`query` is empty".into());
    }
    let count = count.unwrap_or(settings.results).clamp(1, MAX_RESULTS) as usize;
    let with_query = |base: &str, pairs: &[(&str, &str)]| -> Result<reqwest::Url, String> {
        let mut url = reqwest::Url::parse(base)
            .map_err(|e| format!("`{base}` is not a valid address: {e}"))?;
        url.query_pairs_mut().extend_pairs(pairs);
        Ok(url)
    };
    let request = match settings.provider.as_str() {
        "tavily" => tavily_request(http, settings, query, count as u32, None)?,
        "searxng" if !settings.url.is_empty() => http.get(with_query(
            &format!("{}/search", settings.url),
            &[("q", query), ("format", "json")],
        )?),
        "brave" if !settings.api_key.is_empty() => http
            .get(with_query(
                BRAVE_URL,
                &[("q", query), ("count", &count.to_string())],
            )?)
            .header("Accept", "application/json")
            .header("X-Subscription-Token", &settings.api_key),
        _ => return Err("web search is not set up. Choose a provider in Settings → Tools.".into()),
    };
    let res = request
        .timeout(Duration::from_secs(20))
        .send()
        .await
        .map_err(|e| format!("the search provider did not answer: {e}"))?;
    let status = res.status();
    if !status.is_success() {
        let hint = match (settings.provider.as_str(), status.as_u16()) {
            ("searxng", 403) => {
                ": turn on the json format under search.formats in SearXNG's settings.yml"
            }
            ("brave", 401 | 403) => ": check the API key",
            ("brave", 429) | ("tavily", 429) => ": the API key's rate limit was reached",
            ("tavily", 401 | 403) => ": check the Tavily API key",
            ("tavily", 432 | 433) => ": check the Tavily account credit balance",
            _ => "",
        };
        return Err(format!("the search provider answered HTTP {status}{hint}"));
    }
    let body: Value = res
        .json()
        .await
        .map_err(|e| format!("the search provider's answer was not JSON: {e}"))?;
    let mut results = match settings.provider.as_str() {
        "brave" => parse_brave(&body),
        _ => parse_searxng(&body),
    };
    results.truncate(count);
    Ok(results)
}

/// Runs a `web_search` call: `(ok, text for the model)`.
pub async fn run(
    http: &reqwest::Client,
    settings: &WebSearchSettings,
    arguments: &Value,
) -> (bool, String) {
    let query = arguments
        .get("query")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let count = arguments
        .get("count")
        .and_then(|v| {
            v.as_u64()
                .or_else(|| v.as_str().and_then(|s| s.parse().ok()))
        })
        .map(|n| n.min(u64::from(MAX_RESULTS)) as u32);
    match search(http, settings, query, count).await {
        Ok(results) => (true, render(query, &settings.provider, &results)),
        Err(err) => (false, format!("Error: {err}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_both_providers_and_renders_a_numbered_list() {
        let searx = json!({"results": [
            {"title": "Rust <b>book</b>", "url": "https://doc.rust-lang.org/book/", "content": "Learn   Rust"},
            {"url": "https://no-title.example"}
        ]});
        let found = parse_searxng(&searx);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].title, "Rust book");
        assert_eq!(found[0].snippet, "Learn Rust");
        let brave = json!({"web": {"results": [
            {"title": "Ollama", "url": "https://ollama.com", "description": "Run models locally"}
        ]}});
        let found = parse_brave(&brave);
        assert_eq!(found[0].url, "https://ollama.com");
        let text = render("ollama", "brave", &found);
        assert!(text.contains("1. Ollama\n   https://ollama.com\n   Run models locally"));
        assert!(render("x", "brave", &[]).contains("No results"));
    }

    #[test]
    fn settings_are_off_until_a_provider_has_what_it_needs() {
        let conn = db::open_in_memory().unwrap();
        let s = load(&conn).unwrap();
        assert_eq!(s.provider, "off");
        assert!(!s.ready());
        let saved = save(
            &conn,
            WebSearchSettings {
                provider: "SearXNG".into(),
                url: "http://localhost:8080/".into(),
                results: 50,
                ..WebSearchSettings::default()
            },
        )
        .unwrap();
        assert_eq!(saved.url, "http://localhost:8080");
        assert_eq!(saved.results, MAX_RESULTS);
        assert!(load(&conn).unwrap().ready());
        assert!(
            save(
                &conn,
                WebSearchSettings {
                    provider: "google".into(),
                    ..WebSearchSettings::default()
                }
            )
            .is_err()
        );
        assert!(
            !WebSearchSettings {
                provider: "brave".into(),
                ..WebSearchSettings::default()
            }
            .ready()
        );
    }

    #[tokio::test]
    async fn searches_a_searxng_instance() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.unwrap();
            let mut buf = vec![0u8; 4096];
            let n = sock.read(&mut buf).await.unwrap();
            let head = String::from_utf8_lossy(&buf[..n]).to_string();
            let body = json!({"results": [
                {"title": "A", "url": "https://a.example", "content": "first"},
                {"title": "B", "url": "https://b.example", "content": "second"},
                {"title": "C", "url": "https://c.example", "content": "third"}
            ]})
            .to_string();
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            sock.write_all(resp.as_bytes()).await.unwrap();
            head
        });
        let settings = WebSearchSettings {
            provider: "searxng".into(),
            url: format!("http://{addr}"),
            ..WebSearchSettings::default()
        };
        let (ok, text) = run(
            &reqwest::Client::new(),
            &settings,
            &json!({"query": "local models", "count": 2}),
        )
        .await;
        assert!(ok, "{text}");
        assert!(text.contains("2. B") && !text.contains("3. C"), "{text}");
        let head = server.await.unwrap();
        assert!(
            head.starts_with("GET /search?q=local+models&format=json"),
            "{head}"
        );

        let (ok, text) = run(
            &reqwest::Client::new(),
            &WebSearchSettings::default(),
            &json!({"query": "x"}),
        )
        .await;
        assert!(!ok);
        assert!(text.contains("not set up"));
    }
    #[test]
    fn tavily_credentials_stay_out_of_settings_and_request_body() {
        let conn = db::open_in_memory().unwrap();
        let saved = save(
            &conn,
            WebSearchSettings {
                provider: "tavily".into(),
                api_key: "tvly-test-placeholder".into(),
                ..Default::default()
            },
        )
        .unwrap();
        assert!(saved.api_key.is_empty());
        assert!(
            !db::get_setting(&conn, SETTING_WEB_SEARCH)
                .unwrap()
                .unwrap()
                .contains("tvly-test-placeholder")
        );
        assert_eq!(
            crate::secrets::get(TAVILY_ACCOUNT).as_deref(),
            Some("tvly-test-placeholder")
        );
        let public = public_settings(saved);
        assert_eq!(public["apiKey"], "");
        assert_eq!(public["tavilyKeyAvailable"], true);
        let s = WebSearchSettings {
            provider: "tavily".into(),
            api_key: "tvly-request-placeholder".into(),
            ..Default::default()
        };
        let request = tavily_request(&reqwest::Client::new(), &s, "local AI", 3, Some("week"))
            .unwrap()
            .build()
            .unwrap();
        assert_eq!(request.method(), reqwest::Method::POST);
        assert_eq!(request.url().as_str(), TAVILY_URL);
        assert!(request.url().query().is_none());
        let body: Value =
            serde_json::from_slice(request.body().unwrap().as_bytes().unwrap()).unwrap();
        assert_eq!(body["topic"], "news");
        assert_eq!(body["time_range"], "week");
        assert_eq!(body["search_depth"], "basic");
        assert_eq!(body["max_results"], 3);
        assert!(body.get("api_key").is_none());
        assert_eq!(parse_searxng(&json!({"results":[{"title":"Release","url":"https://example.org","content":"An update"}]})).len(),1);
    }
    #[test]
    fn reads_only_tavily_key_from_dotenv() {
        let path = std::env::temp_dir().join(format!("outrein-env-{}", uuid::Uuid::new_v4()));
        std::fs::write(
            &path,
            "UNRELATED=value\nexport TAVILY_API_KEY=\"tvly-fixture\"\n",
        )
        .unwrap();
        let key = key_from_dotenv(&path);
        std::fs::remove_file(path).unwrap();
        assert_eq!(key.as_deref(), Some("tvly-fixture"));
    }
}
