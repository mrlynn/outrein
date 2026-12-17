//! The Chronicle's opt-in news desk. Only configured public topic queries leave
//! the machine. No chat, file, or memory contents are used to construct requests.
use crate::{
    db,
    error::{AppError, AppResult},
    websearch,
};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{collections::HashSet, time::Duration};
const KEY: &str = "chronicle_news";
const CACHE: &str = "chronicle_news_cache";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Topic {
    pub project_id: String,
    pub query: String,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub enabled: bool,
    pub topics: Vec<Topic>,
    pub period: String,
    pub count: usize,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            enabled: false,
            topics: vec![],
            period: "week".into(),
            count: 6,
        }
    }
}
pub fn load(conn: &Connection) -> AppResult<Settings> {
    Ok(db::get_setting(conn, KEY)?
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default())
}
pub fn save(conn: &Connection, mut s: Settings) -> AppResult<Settings> {
    s.topics
        .iter_mut()
        .for_each(|t| t.query = t.query.split_whitespace().collect::<Vec<_>>().join(" "));
    s.topics.retain(|t| !t.query.is_empty());
    if s.topics.len() > 6 || s.topics.iter().any(|t| t.query.chars().count() > 160) {
        return Err(AppError::Other(
            "Choose up to six topics, each at most 160 characters.".into(),
        ));
    }
    if !matches!(s.period.as_str(), "day" | "week" | "month") || !(1..=12).contains(&s.count) {
        return Err(AppError::Other(
            "Choose a day, week, or month and 1–12 articles.".into(),
        ));
    }
    if s.enabled && s.topics.is_empty() {
        return Err(AppError::Other("Add a topic before enabling news.".into()));
    }
    if s.enabled && !websearch::load(conn)?.ready() {
        return Err(AppError::Other(
            "Configure a search provider before enabling news.".into(),
        ));
    }
    db::set_setting(
        conn,
        KEY,
        &serde_json::to_string(&s).map_err(|e| AppError::Other(e.to_string()))?,
    )?;
    // Changing consent or topics invalidates previous results.
    db::set_setting(conn, CACHE, "")?;
    Ok(s)
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Article {
    pub title: String,
    pub url: String,
    pub snippet: String,
    pub publisher: String,
    pub published: Option<String>,
    pub topic: String,
    pub project_id: String,
}
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Feed {
    pub articles: Vec<Article>,
    pub fetched_at: Option<String>,
    pub warnings: Vec<String>,
}
#[derive(Serialize, Deserialize)]
struct Cached {
    signature: String,
    feed: Feed,
}
fn signature(s: &Settings, provider: &websearch::WebSearchSettings) -> String {
    // Never duplicate API keys into cached article metadata.
    serde_json::json!([s, provider.provider, provider.url]).to_string()
}
pub fn cached(
    conn: &Connection,
    s: &Settings,
    provider: &websearch::WebSearchSettings,
    fresh: bool,
) -> AppResult<Option<Feed>> {
    let c: Option<Cached> =
        db::get_setting(conn, CACHE)?.and_then(|v| serde_json::from_str(&v).ok());
    Ok(c.filter(|c| c.signature == signature(s, provider))
        .filter(|c| {
            !fresh
                || c.feed
                    .fetched_at
                    .as_deref()
                    .and_then(|d| chrono::DateTime::parse_from_rfc3339(d).ok())
                    .is_some_and(|d| {
                        let age = chrono::Utc::now().signed_duration_since(d).num_seconds();
                        (0..21600).contains(&age)
                    })
        })
        .map(|c| c.feed))
}
pub fn store(
    conn: &Connection,
    s: &Settings,
    provider: &websearch::WebSearchSettings,
    feed: &Feed,
) -> AppResult<()> {
    // An in-flight request must not overwrite a newer settings selection.
    if load(conn)? == *s {
        db::set_setting(
            conn,
            CACHE,
            &serde_json::to_string(&Cached {
                signature: signature(s, provider),
                feed: feed.clone(),
            })
            .map_err(|e| AppError::Other(e.to_string()))?,
        )?;
    }
    Ok(())
}
fn clean(value: &str, limit: usize) -> String {
    crate::tools::html_to_text(value)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(limit)
        .collect()
}
fn parse(body: &Value, provider: &str, topic: &Topic) -> Vec<Article> {
    body["results"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|r| {
            let mut url = reqwest::Url::parse(r["url"].as_str()?).ok()?;
            if !matches!(url.scheme(), "https" | "http")
                || !url.username().is_empty()
                || url.password().is_some()
            {
                return None;
            }
            let publisher = url.host_str()?.trim_start_matches("www.").to_string();
            url.set_fragment(None);
            let params: Vec<(String, String)> = url
                .query_pairs()
                .filter(|(k, _)| !k.starts_with("utm_") && k != "fbclid" && k != "gclid")
                .map(|(k, v)| (k.into_owned(), v.into_owned()))
                .collect();
            url.set_query(None);
            if !params.is_empty() {
                url.query_pairs_mut().extend_pairs(params);
            }
            let title = clean(r["title"].as_str()?, 240);
            if title.is_empty() {
                return None;
            }
            Some(Article {
                title,
                url: url.to_string(),
                publisher,
                snippet: clean(
                    r[if provider == "brave" {
                        "description"
                    } else {
                        "content"
                    }]
                    .as_str()
                    .unwrap_or_default(),
                    500,
                ),
                published: r[if provider == "brave" {
                    "page_age"
                } else if provider == "tavily" {
                    "published_date"
                } else {
                    "publishedDate"
                }]
                .as_str()
                .map(|d| clean(d, 80)),
                topic: topic.query.clone(),
                project_id: topic.project_id.clone(),
            })
        })
        .collect()
}
fn request_url(
    provider: &websearch::WebSearchSettings,
    topic: &Topic,
    settings: &Settings,
) -> AppResult<reqwest::Url> {
    let base = match provider.provider.as_str() {
        "brave" => "https://api.search.brave.com/res/v1/news/search".to_string(),
        "searxng" => format!("{}/search", provider.url.trim_end_matches('/')),
        _ => {
            return Err(AppError::Other(
                "Choose a search provider in Settings → Tools.".into(),
            ));
        }
    };
    let mut url = reqwest::Url::parse(&base).map_err(|e| AppError::Other(e.to_string()))?;
    url.query_pairs_mut().append_pair("q", &topic.query);
    if provider.provider == "brave" {
        url.query_pairs_mut()
            .append_pair("count", &settings.count.to_string())
            .append_pair(
                "freshness",
                match settings.period.as_str() {
                    "day" => "pd",
                    "month" => "pm",
                    _ => "pw",
                },
            );
    } else {
        url.query_pairs_mut()
            .append_pair("format", "json")
            .append_pair("categories", "news")
            .append_pair(
                "time_range",
                if settings.period == "week" {
                    "month"
                } else {
                    &settings.period
                },
            );
    }
    Ok(url)
}
fn within_week(date: &str, now: chrono::DateTime<chrono::Utc>) -> bool {
    let parsed = chrono::DateTime::parse_from_rfc3339(date)
        .map(|d| d.naive_utc())
        .ok()
        .or_else(|| chrono::NaiveDateTime::parse_from_str(date, "%Y-%m-%d %H:%M:%S").ok())
        .or_else(|| {
            chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d")
                .ok()
                .and_then(|d| d.and_hms_opt(0, 0, 0))
        });
    parsed.is_some_and(|d| {
        let age = now.naive_utc().signed_duration_since(d).num_seconds();
        (0..=7 * 86400).contains(&age)
    })
}

pub async fn fetch(
    http: &reqwest::Client,
    provider: &websearch::WebSearchSettings,
    settings: &Settings,
) -> Feed {
    let mut batches = Vec::new();
    let mut warnings = Vec::new();
    for topic in &settings.topics {
        let result: AppResult<Vec<Article>> = async {
            let mut req = if provider.provider == "tavily" {
                websearch::tavily_request(http,provider,&topic.query,settings.count as u32,Some(&settings.period)).map_err(AppError::Other)?
            } else {
                http.get(request_url(provider,topic,settings)?)
            }.header("Accept","application/json");
            if provider.provider == "brave" { req = req.header("X-Subscription-Token",&provider.api_key); }
            let response = req.timeout(Duration::from_secs(20)).send().await.map_err(|_|AppError::Other("Search provider could not be reached.".into()))?;
            if !response.status().is_success() { return Err(AppError::Other(format!("Search returned HTTP {}. Check provider access, quota, and news-search support.",response.status().as_u16()))); }
            let body: Value = response.json().await.map_err(|_|AppError::Other("Search provider returned an unreadable response.".into()))?;
            let mut articles = parse(&body,&provider.provider,topic);
            if provider.provider == "searxng" && settings.period == "week" {
                articles.retain(|a|a.published.as_deref().is_some_and(|d|within_week(d,chrono::Utc::now())));
            }
            Ok(articles)
        }.await;
        match result {
            Ok(items) => batches.push(items),
            Err(e) => warnings.push(format!("{}: {e}", topic.query)),
        }
    }
    // Round-robin gives every configured project a place in the paper.
    let mut seen = HashSet::new();
    let mut articles = Vec::new();
    for i in 0..settings.count {
        for batch in &batches {
            if let Some(a) = batch.get(i)
                && seen.insert(a.url.clone())
            {
                articles.push(a.clone());
            }
            if articles.len() == settings.count {
                break;
            }
        }
        if articles.len() == settings.count {
            break;
        }
    }
    Feed {
        articles,
        fetched_at: Some(chrono::Utc::now().to_rfc3339()),
        warnings,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn news_requests_use_news_index_and_recency() {
        let topic = Topic {
            project_id: "p".into(),
            query: "local language models".into(),
        };
        let mut p = websearch::WebSearchSettings {
            provider: "brave".into(),
            ..Default::default()
        };
        let u = request_url(&p, &topic, &Settings::default()).unwrap();
        assert!(u.path().ends_with("/news/search"));
        assert!(u.as_str().contains("freshness=pw"));
        p.provider = "searxng".into();
        p.url = "http://localhost:8080".into();
        let u = request_url(&p, &topic, &Settings::default()).unwrap();
        assert!(u.as_str().contains("categories=news"));
        assert!(u.as_str().contains("time_range=month"));
    }
    #[test]
    fn extracts_provenance_and_rejects_unsafe_links() {
        let t = Topic {
            project_id: "p".into(),
            query: "Rust".into(),
        };
        let body = serde_json::json!({"results":[{"title":"Rust <b>release</b>","url":"https://example.org/news?utm_source=feed#top","description":"An update","page_age":"2026-12-17"},{"title":"Bad","url":"javascript:alert(1)"}]});
        let a = parse(&body, "brave", &t);
        assert_eq!(a.len(), 1);
        assert_eq!(a[0].url, "https://example.org/news");
        assert_eq!(a[0].project_id, "p");
        assert_eq!(a[0].published.as_deref(), Some("2026-12-17"));
    }
    #[test]
    fn settings_and_cache_are_persistent_and_invalidated() {
        let conn = Connection::open_in_memory().unwrap();
        crate::db::migrate(&conn).unwrap();
        assert!(!load(&conn).unwrap().enabled);
        assert!(
            save(
                &conn,
                Settings {
                    enabled: true,
                    ..Default::default()
                }
            )
            .is_err()
        );
        let s = save(&conn, Settings::default()).unwrap();
        let p = websearch::WebSearchSettings::default();
        store(
            &conn,
            &s,
            &p,
            &Feed {
                fetched_at: Some(chrono::Utc::now().to_rfc3339()),
                ..Default::default()
            },
        )
        .unwrap();
        assert!(cached(&conn, &s, &p, true).unwrap().is_some());
        save(&conn, s.clone()).unwrap();
        assert!(cached(&conn, &s, &p, false).unwrap().is_none());
    }
    #[test]
    fn weekly_searxng_results_need_a_recent_date() {
        let now = chrono::DateTime::parse_from_rfc3339("2026-12-17T12:00:00Z")
            .unwrap()
            .with_timezone(&chrono::Utc);
        assert!(within_week("2026-12-16 10:00:00", now));
        assert!(!within_week("2026-11-17", now));
        assert!(!within_week("unknown", now));
    }
    #[tokio::test]
    async fn fetches_topics_and_balances_deduplicated_results() {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            for i in 0..2 {
                let (mut stream, _) = listener.accept().unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(5)))
                    .unwrap();
                let mut bytes = [0; 8192];
                let n = stream.read(&mut bytes).unwrap();
                let request = String::from_utf8_lossy(&bytes[..n]);
                assert!(request.contains("categories=news"));
                let body=serde_json::json!({"results":[{"title":"Shared headline","url":"https://example.org/shared?utm_source=news"},{"title":format!("Topic {i}"),"url":format!("https://example.org/{i}")}]}).to_string();
                write!(stream,"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",body.len(),body).unwrap();
            }
        });
        let provider = websearch::WebSearchSettings {
            provider: "searxng".into(),
            url: format!("http://{address}"),
            ..Default::default()
        };
        let settings = Settings {
            enabled: true,
            period: "month".into(),
            count: 3,
            topics: vec![
                Topic {
                    project_id: "a".into(),
                    query: "Rust".into(),
                },
                Topic {
                    project_id: "b".into(),
                    query: "AI".into(),
                },
            ],
        };
        let feed = fetch(&reqwest::Client::new(), &provider, &settings).await;
        server.join().unwrap();
        assert!(feed.warnings.is_empty());
        assert_eq!(feed.articles.len(), 3);
        assert_eq!(feed.articles[0].url, "https://example.org/shared");
        assert_eq!(feed.articles[2].project_id, "b");
    }
    #[test]
    fn tavily_news_preserves_reported_dates() {
        let topic = Topic {
            project_id: "p".into(),
            query: "AI".into(),
        };
        let items = parse(
            &serde_json::json!({"results":[{"title":"Model release","url":"https://example.org/release","content":"New model","published_date":"Thu, 17 Dec 2026 10:00:00 GMT"}]}),
            "tavily",
            &topic,
        );
        assert_eq!(
            items[0].published.as_deref(),
            Some("Thu, 17 Dec 2026 10:00:00 GMT")
        );
        assert_eq!(items[0].snippet, "New model");
    }
    #[tokio::test]
    #[ignore = "Uses a configured Tavily key and two live search requests"]
    async fn live_tavily_smoke() {
        let provider = websearch::WebSearchSettings {
            provider: "tavily".into(),
            ..Default::default()
        };
        assert!(provider.ready(), "Tavily key is unavailable");
        let http = reqwest::Client::new();
        let general = websearch::search(&http, &provider, "local language models", Some(2))
            .await
            .expect("Tavily general search failed");
        assert!(!general.is_empty(), "No web results returned");
        let settings = Settings {
            enabled: true,
            period: "week".into(),
            count: 3,
            topics: vec![Topic {
                project_id: "".into(),
                query: "local language models".into(),
            }],
        };
        let feed = fetch(&http, &provider, &settings).await;
        assert!(
            feed.warnings.is_empty(),
            "News search failed: {:?}",
            feed.warnings
        );
        assert!(!feed.articles.is_empty(), "No news results returned");
        println!(
            "Live Tavily check: {} web results, {} news articles ({} with dates).",
            general.len(),
            feed.articles.len(),
            feed.articles
                .iter()
                .filter(|a| a.published.is_some())
                .count()
        );
    }
}
