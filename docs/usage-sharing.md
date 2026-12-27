# Usage sharing

The promise to people is the docs page, [site/src/content/docs/usage-sharing.mdx](../site/src/content/docs/usage-sharing.mdx) (outrein.com/docs/usage-sharing). If you change what is sent, change that page in the same pull request, and ask people again if the change tells more about them. This file is for whoever works on it or runs the site.

## How it fits together

| Part | Where |
| --- | --- |
| Builds, sends and deletes reports | `src-tauri/src/telemetry.rs` |
| The switch, the sheet and the question on Home | `src/usage/` |
| Receives reports (`POST`) and deletes (`DELETE`) | `site/src/app/api/usage/route.ts` |
| Decides what is let through | `site/src/lib/usage/report.ts` |
| Decides what the public page may say | `site/src/lib/usage/facts.ts` |
| The public page and the private one | `site/src/app/world/`, `site/src/app/admin/` |

Two files keep the app and the site in step, and tests on both sides read them: `site/src/lib/usage/example.json` is a whole report, and `site/src/lib/usage/names.json` holds every name a report may contain. To add a feature, a tool group or a model family, add it to `telemetry.rs` and to `names.json`. The site drops names it doesn't know, so deploy the site first.

## Rules

- Off until someone turns it on. No other setting turns it on.
- Only counts and names from fixed lists. Never text that a person, a model or a server wrote.
- What Settings shows and what is sent come from the same function.
- The public page says nothing about fewer than 5 Macs (`ENOUGH` in `facts.ts`).
- Anyone can post a report, because the app is open source. The site checks every field, but the numbers can still be faked. Treat them as a good guess.

## Running the site's side

1. Make a MongoDB database. Atlas's free tier is enough to begin with. Give it a user that can read and write only the `outrein` database.
2. In Atlas, let Vercel connect (Network Access). Without a fixed outgoing address from Vercel, that means `0.0.0.0/0` and a long password.
3. In Vercel, set these for **Production** only, so previews don't mix in:

   | Name | What |
   | --- | --- |
   | `MONGODB_URI` | The connection string. Mark it Sensitive. |
   | `ADMIN_PASSWORD` | At least 16 characters. Changing it signs everyone out. Mark it Sensitive. |
   | `MONGODB_DB` | Optional. The database's name, `outrein` if left out. |

4. Deploy, and open `/admin`.
5. Worth adding: a rate limit rule for `/api/usage` and for `/admin` in Vercel's Firewall. The site's own limits live in each server's memory.

The site makes its two collections (`usage_days`, `usage_macs`) and their indexes by itself, and MongoDB removes reports 13 months after their day. Until `MONGODB_URI` is set, the app's reports get a 503 and wait, for up to a week.

## Trying it on your own machine

A development build never sends, unless you point it somewhere:

```sh
cd site && MONGODB_URI=mongodb://127.0.0.1:27017 ADMIN_PASSWORD=a-long-test-password npm run dev
OUTREIN_USAGE_URL=http://localhost:3000/api/usage npm run tauri dev
```

Turn sharing on, send a message, and wait. It looks a minute after launch, and every half hour. The country is "Unknown" on your own machine, because Vercel is what adds it.
