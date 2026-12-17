# Chronicle: News & Notables

Open the Morning Edition from Home, then **News & Notables → Configure news**.

1. Add up to six public search topics and associate them with projects. **Start with project names** fills editable suggestions; replace private or vague names with useful terms such as “Rust desktop applications” or “local language models”. Only these configured queries are sent—no chat history, source files, or saved memories.
2. Configure the shared web-search provider in **Settings → Tools → Web search**, or expand **Search provider settings** in the news form. Tavily supports news searches; Brave requires News Search access on the API key/plan. SearXNG requires JSON responses and enabled news engines.
3. Choose the news window and article limit, enable **Gather news when I open the Chronicle**, and save.

The Chronicle checks when opened. Results are cached for six hours; **Refresh news** bypasses the cache. This is not a background scheduled job. Settings and the article cache live in the existing local SQLite settings table (`chronicle_news` and `chronicle_news_cache`). Changing news settings invalidates the cache; turning news off stops future searches.

Articles show a source-domain link, the date reported by the provider when available, a short search excerpt, and the matching project/topic. Excerpts are provider text, not generated summaries or independently verified reporting. Results are deduplicated and interleaved across topics. If a refresh fails, the previous selection remains visible with an error and its original timestamp.

Tavily uses its search endpoint with `topic: news`, a day/week/month time range, and basic search depth. Brave uses its dedicated news index and freshness filter. SearXNG uses its news category; weekly requests search a month and locally filter dates to seven days because SearXNG has no weekly API filter. Undated results are omitted from its weekly selection. Provider freshness filtering may depend on the source's published or modified date and engine support.

Browser preview configuration is temporary and clearly labeled. Live fetching and persisted settings require the desktop backend. No paid-provider credentials are included in the repository or test fixtures.

## Tavily credentials

Set `TAVILY_API_KEY` in the repository root’s `.env.local` for desktop development. Rust reads this at runtime; do not use a `VITE_` prefix. The environment key and its value never pass through frontend settings. Packaged apps use a process environment key or a key entered in Settings → Tools → Web search, which is stored in the system secret store (macOS Keychain). Explicit unsaved test input takes precedence, followed by process environment, development `.env.local`, and the secret store.

Choose Tavily as the shared provider to use it for both the web-search tool and Chronicle news. Backend key availability is shown without revealing the credential.
