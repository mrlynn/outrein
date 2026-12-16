# Plan: model discovery as a core feature

OpenHarness exists to give free access to open-weight models. Today you find a new
model by already knowing its name: Explore searches Hugging Face by downloads, so the
list is the same old favourites. This plan makes "what's new and worth trying" a
first-class part of the app, from the home screen to a one-click compare against the
model you use today.

## What the person sees

1. **Home: "New on the shelf" ticker.** Under the composer, a quiet line in the same
   style as the Dream Journal teaser. It rotates through the newest notable releases
   ("Qwen · Qwen4-Coder-Flash · coding · 2 days ago"), pauses on hover or focus,
   and stands still when the Mac asks for reduced motion. Arrows step through it; the
   line opens the model's card; "See all" opens the release feed. A small count shows
   how many arrived since you last looked.
2. **Models → New releases.** A third source tab next to "On this Mac" and "Hugging
   Face". A dated list, newest first, grouped "This week / Earlier this month /
   Older". Lenses: All, Coding, Reads images, Small (fits my memory). Each row says
   who published it, how old it is, size, what it is good at, and whether it would
   fit. Rows you have not seen yet carry a "New" mark.
3. **Try and compare.** A row opens the existing model card, which already pulls a
   GGUF into Ollama and sends a model to Compare. The card gains "Compare with
   <your current model>" so the question "is this better than Qwen for me?" is one
   click.

## Where releases come from

- **Labs watchlist.** The Hugging Face API (`/api/models?author=<org>&sort=createdAt`)
  for a fixed list of labs that publish open weights: Qwen, deepseek-ai, mistralai,
  meta-llama, google, microsoft, ibm-granite, nvidia, allenai, openai, zai-org,
  moonshotai, MiniMaxAI, LiquidAI, HuggingFaceTB, tencent, baidu, ByteDance-Seed,
  internlm, stepfun-ai, inclusionAI. Editable later in Settings.
- **Trending.** `sort=trendingScore` over text-generation and image-text-to-text, kept
  only when created in the last 60 days, so a community release that takes off shows
  up even if its lab is not on the list.
- **Cleanup.** Drop quantized copies, adapters and merges (`gguf`, `-AWQ`, `-FP8`,
  `-MLX`, `base_model:adapter:` and friends) so one release is one row; the card still
  finds GGUF variants to pull.
- **Ollama library (PR 3).** ollama.com has no public JSON list, so newest-library
  entries need a small HTML reader with a fixture test. Kept out of the first slice.
- **Cache.** Every request goes through the existing SQLite cache with a 6 hour TTL,
  so the feed opens offline and the app makes at most ~25 small requests in 6 hours.
  The app refreshes in the background on launch and every 6 hours while open.

## Classification (no model calls)

From the repo name, tags and pipeline: **coding** (coder, code, devstral, codestral,
starcoder, swe), **reasoning** (thinking, reasoning, r1), **vision**
(image-text-to-text), **parameter label** from the name (`32B`, `30B-A3B`), and a
memory **fit** from that label at Q4 against the detected budget, using the same
estimate as the model card.

## PRs

1. **This PR: plan + first slice.** Rust `releases` module (fetch, merge, dedupe,
   classify, cache) and a `model_releases` command; New releases tab in Models with
   lenses and the "New" mark; Home ticker; preview fixtures and tests.
2. **Compare with what you use.** "Compare with <current model>" on the card, a "Like
   what you use" lens (same family or same strengths as your default model), and a
   weekly notification "3 new coding models this week" (off by default).
3. **More sources.** Ollama library newest, a watchlist editor in Settings, and a
   short "why it matters" line per release drawn from the model card's opening
   paragraph.
4. **Try it in one go.** From a release row: pull the best-fitting quant, run the
   saved Bakeoff prompt set against your current model, and file the result in the
   Leaderboard.

## Open questions (defaults in brackets)

- Ticker on by default? [Yes, with a setting to hide it.]
- How far back does the feed reach? [60 days.]
- Should the feed include community fine-tunes that trend? [Yes, marked "Community".]
