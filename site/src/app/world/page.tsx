import { Box, Link, Typography } from "@mui/material";
import { Nav } from "@/components/Nav";
import { Footer } from "@/components/Footer";
import { Section } from "@/components/Section";
import { WorldMap } from "@/components/usage/WorldMap";
import { Pip } from "@/art/pip/Pip";
import { ENOUGH, publicFacts, type Facts } from "@/lib/usage/facts";
import { isStoreReady, publicTotals } from "@/lib/usage/store";
import { countryName, plural } from "@/lib/usage/words";

const title = "Outrein around the world";
const description = "A few friendly facts from the Macs whose people chose to share how they use Outrein.";
export const metadata = {
  title: `${title} · Outrein`,
  description,
  alternates: { canonical: "/world" },
  openGraph: { title, description, url: "/world", siteName: "Outrein", images: ["/og.png"] },
};

// The numbers move slowly, so the page is made again once an hour.
export const revalidate = 3600;

async function facts(): Promise<Facts | null> {
  if (!isStoreReady()) return null;
  try {
    return publicFacts(await publicTotals(new Date()));
  } catch (e) {
    console.error("world:", e instanceof Error ? e.message : e);
    return null;
  }
}

/** Germany, Japan and Peru, and 4 more. */
function places(f: Facts): string {
  const names = f.named.map(countryName);
  const more = f.countries - names.length;
  if (names.length === 0) return "";
  if (more > 0) return `${names.join(", ")}, and ${more} more with only a few Macs so far.`;
  return `${new Intl.ListFormat("en").format(names)}.`;
}

export default async function World() {
  const f = await facts();
  return (
    <>
      <Nav />
      <Box component="main">
        <Section
          id="world"
          eyebrow="Around the world"
          title={f ? `${plural(f.macs, "Mac")} in ${plural(f.countries, "country", "countries")}.` : "The first lamps are being lit."}
          lede={
            f
              ? "Each lamp is a country where people run open models with Outrein, and chose to be counted here. From the last 30 days."
              : "When enough people choose to be counted, this map lights up with the countries where Outrein runs, and a few friendly facts."
          }
        >
          <WorldMap label="World map. A lamp marks each country named below." lit={(f?.named ?? []).map((code) => ({ code, name: countryName(code) }))} />
          {f && f.named.length > 0 && <Typography sx={{ textAlign: "center", maxWidth: 760, mx: "auto", mt: 3, color: "var(--oh-label-2)" }}>{places(f)}</Typography>}
          {f && f.facts.length > 0 && (
            <Box component="ul" sx={{ listStyle: "none", p: 0, m: 0, mt: { xs: 6, md: 9 }, display: "grid", gridTemplateColumns: { xs: "1fr", sm: "1fr 1fr", md: "repeat(3, 1fr)" }, columnGap: 5, rowGap: 5 }}>
              {f.facts.map((fact) => (
                <Box component="li" key={fact.line} sx={{ borderTop: "1px solid var(--oh-separator)", pt: 2.5 }}>
                  <Typography component="span" sx={{ display: "block", fontSize: "clamp(28px, 3.4vw, 40px)", fontWeight: 500, letterSpacing: "-0.02em", lineHeight: 1.1, color: "var(--oh-accent)" }}>
                    {fact.big}
                  </Typography>
                  <Typography component="span" sx={{ display: "block", mt: 1, fontSize: 17, color: "var(--oh-label-2)", textWrap: "pretty" }}>
                    {fact.line}
                  </Typography>
                </Box>
              ))}
            </Box>
          )}
        </Section>
        <Box component="section" aria-labelledby="light" sx={{ borderTop: "1px solid var(--oh-separator)" }}>
          <Box sx={{ maxWidth: 760, mx: "auto", px: { xs: 2.5, sm: 3 }, py: { xs: 7, md: 10 }, display: "flex", gap: 3, alignItems: "flex-start", flexDirection: { xs: "column", sm: "row" } }}>
            <Box sx={{ flexShrink: 0 }}>
              <Pip state="idle" size={72} />
            </Box>
            <Box>
              <Typography id="light" variant="h2" sx={{ fontSize: "clamp(24px, 3vw, 32px)" }}>
                Light a lamp, if you like
              </Typography>
              <Typography sx={{ mt: 1.5, color: "var(--oh-label-2)" }}>
                Outrein sends nothing about how you use it unless you turn on sharing in Settings › General. If you do, it sends counts, once or twice a day. Never your chats, files or names. Settings shows every line before you decide, and one button deletes it all.
              </Typography>
              <Typography sx={{ mt: 1.5, color: "var(--oh-label-2)" }}>
                A country is named here once {ENOUGH} Macs share from it, so nobody stands out.{" "}
                <Link href="/docs/usage-sharing" sx={{ color: "var(--oh-accent)" }}>
                  Read exactly what is shared
                </Link>
                .
              </Typography>
            </Box>
          </Box>
        </Box>
      </Box>
      <Footer weatherCredit={false} />
    </>
  );
}
