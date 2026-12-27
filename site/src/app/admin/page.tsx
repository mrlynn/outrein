import type { Metadata } from "next";
import { Box, Button, Link, Typography } from "@mui/material";
import { BrandIcon } from "@/components/BrandIcon";
import { BarList, DayBars, type Bar } from "@/components/usage/Charts";
import { WorldMap } from "@/components/usage/WorldMap";
import { isAdminReady, isSignedIn } from "@/lib/usage/auth";
import { modelTitle } from "@/lib/usage/facts";
import { dashboard, isStoreReady, type Dashboard, type Row } from "@/lib/usage/store";
import { brief, countryName, dayName, plural } from "@/lib/usage/words";
import { signOut } from "./actions";
import { SignIn } from "./SignIn";

export const metadata: Metadata = { title: "Usage · Outrein", description: "", robots: { index: false, follow: false } };
export const dynamic = "force-dynamic";

const WINDOWS = [7, 30, 90];

const card = { bgcolor: "var(--oh-elevated)", boxShadow: "var(--oh-shadow-card)", borderRadius: "16px", p: { xs: 2, md: 3 }, minWidth: 0 } as const;
const quiet = { fontSize: 13, color: "var(--oh-label-2)" } as const;
const across = (n: number) => ({ display: "grid", gap: 2, gridTemplateColumns: { xs: "minmax(0, 1fr)", sm: "repeat(2, minmax(0, 1fr))", lg: `repeat(${n}, minmax(0, 1fr))` } });

const SPELLED: Record<string, string> = { mlx: "MLX", omlx: "oMLX", "lm studio": "LM Studio" };
const title = (name: string) => SPELLED[name] ?? name[0].toUpperCase() + name.slice(1);
const speed = (n: number | null) => (n ? `${Math.round(n)} tok/s` : undefined);

function Stat({ label, value, note }: { label: string; value: string; note: string }) {
  return (
    <Box sx={card}>
      <Typography sx={quiet}>{label}</Typography>
      <Typography sx={{ fontSize: 32, fontWeight: 500, letterSpacing: "-0.02em", lineHeight: 1.2 }}>{value}</Typography>
      <Typography sx={quiet}>{note}</Typography>
    </Box>
  );
}

/** Bars by how many Macs, with how often beside it. */
const macBars = (rows: Row[], unit?: string): Bar[] => rows.map((r) => ({ key: r.name, name: title(r.name), n: r.macs, note: unit && plural(r.count, unit) }));

export default async function Admin({ searchParams }: { searchParams: Promise<Record<string, string | string[] | undefined>> }) {
  if (!(await isSignedIn())) return <SignIn ready={isAdminReady()} />;

  const query = await searchParams;
  const days = WINDOWS.find((w) => String(w) === query.days) ?? 30;
  const country = typeof query.country === "string" && /^[A-Z]{2}$/.test(query.country) ? query.country : null;
  const link = (d: number, c: string | null) => `/admin?days=${d}${c ? `&country=${c}` : ""}`;

  let data: Dashboard | null = null;
  let problem = "";
  if (!isStoreReady()) problem = "No database is connected. Set MONGODB_URI in the site's environment variables, and deploy again.";
  else {
    try {
      data = await dashboard(new Date(), days, country);
    } catch (e) {
      console.error("admin:", e instanceof Error ? e.message : e);
      problem = "The database didn't answer. Check MONGODB_URI, and that the database lets Vercel connect.";
    }
  }

  return (
    <Box sx={{ maxWidth: 1320, mx: "auto", px: { xs: 2, sm: 3 }, py: 3 }}>
      <Box component="header" sx={{ display: "flex", flexWrap: "wrap", alignItems: "center", gap: 2, mb: 3 }}>
        <Link href="/" aria-label="Outrein home" sx={{ display: "flex" }}>
          <BrandIcon size={32} />
        </Link>
        <Typography component="h1" sx={{ fontSize: 26, fontWeight: 500, letterSpacing: "-0.015em", mr: "auto" }}>
          {country ? `Usage in ${countryName(country)}` : "Usage around the world"}
        </Typography>
        {country && (
          <Link href={link(days, null)} sx={{ color: "var(--oh-accent)", fontSize: 14 }}>
            All countries
          </Link>
        )}
        <Box component="nav" aria-label="Period" sx={{ display: "flex", gap: 0.5, bgcolor: "var(--oh-fill)", borderRadius: "10px", p: 0.5 }}>
          {WINDOWS.map((w) => (
            <Link
              key={w}
              href={link(w, country)}
              underline="none"
              aria-current={w === days ? "page" : undefined}
              sx={{ px: 1.5, py: 0.5, fontSize: 14, borderRadius: "8px", color: "var(--oh-label)", ...(w === days && { bgcolor: "var(--oh-elevated)", boxShadow: "var(--oh-shadow-card)", fontWeight: 600 }) }}
            >
              {w} days
            </Link>
          ))}
        </Box>
        <form action={signOut}>
          <Button type="submit" size="small" sx={{ minHeight: 34, fontSize: 14 }}>
            Sign out
          </Button>
        </form>
      </Box>
      {problem && (
        <Typography role="alert" sx={card}>
          {problem}
        </Typography>
      )}
      {data && <Board data={data} days={days} country={country} link={link} />}
    </Box>
  );
}

function Board({ data, days, country, link }: { data: Dashboard; days: number; country: string | null; link: (d: number, c: string | null) => string }) {
  const { window: w } = data;
  const most = Math.max(1, ...data.countries.map((c) => c.macs));
  const share = (n: number, of: number) => (of ? `${Math.round((n / of) * 100)}%` : "0%");
  return (
    <Box component="main" sx={{ display: "grid", gap: 2 }}>
      <Box sx={across(5)}>
        <Stat label={`Macs, last ${days} days`} value={brief(w.macs)} note={`${brief(data.fresh)} new · ${brief(data.known)} on file`} />
        <Stat label="Active today, week, month" value={`${brief(data.active.day)} · ${brief(data.active.week)} · ${brief(data.active.month)}`} note={`${share(data.active.week, data.active.month)} of the month's Macs came this week`} />
        <Stat label="Messages" value={brief(w.messages)} note={`${brief(w.macs ? w.messages / w.macs : 0)} a Mac · ${plural(w.chats, "new chat")}`} />
        <Stat label="Tokens written" value={brief(w.tokens)} note={`${brief(w.messages ? w.tokens / w.messages : 0)} a message`} />
        <Stat label="Tool calls" value={brief(w.toolCalls)} note={`${share(w.toolErrors, w.toolCalls)} failed`} />
      </Box>

      <Box sx={{ ...card, display: "grid", gap: 4, gridTemplateColumns: { xs: "minmax(0, 1fr)", lg: "minmax(0, 1fr) 260px" }, alignItems: "center" }}>
        <WorldMap
          label={`World map of Macs that shared in the last ${days} days`}
          picked={country}
          lit={data.countries.map((c) => ({
            code: c.code,
            name: countryName(c.code),
            weight: c.macs / most,
            detail: `${plural(c.macs, "Mac")}, ${plural(c.messages, "message")}`,
            href: link(days, country === c.code ? null : c.code),
          }))}
        />
        <BarList
          title="Countries"
          hint="Macs. Choose one to look closer."
          bars={data.countries.map((c) => ({ key: c.code, name: countryName(c.code), n: c.macs, href: link(days, country === c.code ? null : c.code), current: country === c.code }))}
        />
      </Box>

      <Box sx={across(3)}>
        <Box sx={card}>
          <DayBars title="Macs in use" unit="Mac" days={data.daily.map((d) => ({ day: d.day, n: d.macs }))} />
        </Box>
        <Box sx={card}>
          <DayBars title="Messages" unit="message" days={data.daily.map((d) => ({ day: d.day, n: d.messages }))} />
        </Box>
        <Box sx={card}>
          <DayBars title="Tokens written" unit="token" days={data.daily.map((d) => ({ day: d.day, n: d.tokens }))} />
        </Box>
      </Box>

      <Box sx={across(3)}>
        <Box sx={card}>
          <BarList title="Models" hint="Macs, and the average writing speed" bars={data.models.map((m) => ({ key: m.name, name: modelTitle(m.name), n: m.macs, note: speed(m.speed) }))} />
        </Box>
        <Box sx={card}>
          <BarList title="Features" hint="Macs, and how often" bars={macBars(data.features, "time")} />
        </Box>
        <Box sx={card}>
          <BarList title="Tools" hint="Macs, and calls" bars={macBars(data.tools, "call")} />
        </Box>
        <Box sx={card}>
          <BarList title="Chips" hint="Macs, and the average writing speed" bars={data.chips.map((c) => ({ key: c.name, name: title(c.name), n: c.macs, note: speed(c.speed) }))} />
        </Box>
        <Box sx={card}>
          <BarList title="Memory" hint="Macs, by size" most={12} bars={data.memory.map((m) => ({ key: String(m.gb), name: m.gb ? `${m.gb} GB` : "Unknown", n: m.macs }))} />
        </Box>
        <Box sx={{ ...card, display: "grid", gap: 4, alignContent: "start" }}>
          <BarList title="Model servers" hint="Macs" bars={macBars(data.servers)} />
          <BarList title="Outrein version" hint="Macs" most={4} bars={data.versions.map((v) => ({ key: v.name, name: v.name, n: v.macs }))} />
          <BarList title="macOS version" hint="Macs" most={4} bars={data.macos.map((v) => ({ key: v.name, name: v.name === "other" ? "Other" : `macOS ${v.name}`, n: v.macs }))} />
        </Box>
      </Box>

      <Cohorts rows={data.cohorts} />
      <Macs data={data} />
    </Box>
  );
}

const tableSx = {
  borderCollapse: "collapse",
  width: "100%",
  fontSize: 14,
  fontVariantNumeric: "tabular-nums",
  "& th": { textAlign: "left", fontWeight: 600, fontSize: 13, color: "var(--oh-label-2)", whiteSpace: "nowrap" },
  "& th, & td": { py: 0.9, pr: 2.5, borderBottom: "1px solid var(--oh-separator)", whiteSpace: "nowrap" },
  "& tr:last-child td": { borderBottom: 0 },
  "& .n": { textAlign: "right" },
} as const;

function Cohorts({ rows }: { rows: Dashboard["cohorts"] }) {
  const weeks = Math.max(0, ...rows.map((r) => r.back.length));
  return (
    <Box component="section" sx={card}>
      <Typography component="h2" sx={{ fontSize: 15, fontWeight: 600 }}>
        Who comes back
      </Typography>
      <Typography sx={quiet}>Macs by the week they began sharing, and the part of them in use each week after.</Typography>
      {weeks === 0 ? (
        <Typography sx={{ ...quiet, mt: 1.5 }}>This needs two weeks of reports.</Typography>
      ) : (
        <Box sx={{ overflowX: "auto", mt: 1.5 }}>
          <Box component="table" sx={tableSx}>
            <thead>
              <tr>
                <th>Week of</th>
                <th className="n">Macs</th>
                {Array.from({ length: weeks }, (_, i) => (
                  <th key={i} className="n">{`+${i + 1} wk`}</th>
                ))}
              </tr>
            </thead>
            <tbody>
              {rows.map((r) => (
                <tr key={r.week}>
                  <td>{dayName(r.week)}</td>
                  <td className="n">{r.macs}</td>
                  {Array.from({ length: weeks }, (_, i) => {
                    const part = r.back[i] === undefined ? null : r.back[i] / r.macs;
                    return (
                      <Box component="td" key={i} className="n" sx={{ backgroundColor: part ? `color-mix(in srgb, var(--oh-accent) ${Math.round(part * 45)}%, transparent)` : undefined }}>
                        {part === null ? "" : `${Math.round(part * 100)}%`}
                      </Box>
                    );
                  })}
                </tr>
              ))}
            </tbody>
          </Box>
        </Box>
      )}
    </Box>
  );
}

function Macs({ data }: { data: Dashboard }) {
  return (
    <Box component="section" sx={card}>
      <Typography component="h2" sx={{ fontSize: 15, fontWeight: 600 }}>
        Macs
      </Typography>
      <Typography sx={quiet}>The {data.recent.length === 50 ? "50 " : ""}most recently used. The code is a fingerprint of each Mac&apos;s random number.</Typography>
      <Box sx={{ overflowX: "auto", mt: 1.5 }}>
        <Box component="table" sx={tableSx}>
          <thead>
            <tr>
              {["Mac", "Country", "Chip", "Memory", "macOS", "Outrein", "Most used model", "Since", "Last"].map((h) => (
                <th key={h}>{h}</th>
              ))}
              {["Days", "Messages", "Tokens"].map((h) => (
                <th key={h} className="n">{h}</th>
              ))}
            </tr>
          </thead>
          <tbody>
            {data.recent.map((m) => (
              <tr key={m.id}>
                <td>
                  <code>{m.id}</code>
                </td>
                <td>{countryName(m.country)}</td>
                <td>{title(m.chip)}</td>
                <td>{m.memoryGb ? `${m.memoryGb} GB` : ""}</td>
                <td>{title(m.macos)}</td>
                <td>{m.app}</td>
                <td>{m.model ? modelTitle(m.model) : ""}</td>
                <td>{dayName(m.first)}</td>
                <td>{dayName(m.last)}</td>
                <td className="n">{m.days}</td>
                <td className="n">{brief(m.messages)}</td>
                <td className="n">{brief(m.tokens)}</td>
              </tr>
            ))}
          </tbody>
        </Box>
      </Box>
    </Box>
  );
}
