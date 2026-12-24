import { Box, Button, Typography } from "@mui/material";
import { Nav } from "@/components/Nav";
import { Footer } from "@/components/Footer";
import { SOURCE_URL } from "@/lib/links";

const title = "Contribute · Outrein";
const description =
  "Help with Outrein: read the contributing guide, pick a starter issue, share a recipe, or ask in Discussions.";

export const metadata = {
  title,
  description,
  alternates: { canonical: "/contribute" },
  openGraph: { title, description, url: "/contribute", siteName: "Outrein", images: ["/og.png"] },
};

const PATHS = [
  {
    title: "Contributing guide",
    body: "Dev setup, tests, the mac-ci label, migrations, and how to open a pull request.",
    href: `${SOURCE_URL}/blob/main/CONTRIBUTING.md`,
    action: "Read CONTRIBUTING.md",
  },
  {
    title: "Good first issues",
    body: "Scoped starter tasks with file paths and a clear finish line. Docs, the site, and a few Stop buttons.",
    href: `${SOURCE_URL}/blob/main/docs/community/good-first-issues.md`,
    action: "See starter issues",
  },
  {
    title: "Discussions",
    body: "Questions, recipes people made, and how a model behaved on a named Mac. Enable Discussions on GitHub first.",
    href: `${SOURCE_URL}/discussions`,
    action: "Open Discussions",
  },
  {
    title: "Shared recipes",
    body: "A recipe is JSON and Markdown. It never carries code. Add a folder under gallery/ and open a pull request.",
    href: "/recipes",
    action: "Browse the gallery",
  },
] as const;

export default function ContributePage() {
  return (
    <>
      <Nav />
      <Box component="main" sx={{ maxWidth: 1200, mx: "auto", px: { xs: 2.5, sm: 3 }, py: { xs: 6, md: 9 } }}>
        <Typography component="h1" variant="h1" sx={{ fontSize: "clamp(34px, 5vw, 52px)", maxWidth: 720 }}>
          Help make Outrein better.
        </Typography>
        <Typography sx={{ mt: 1.5, fontSize: 18, color: "var(--oh-label-2)", maxWidth: 640, lineHeight: 1.5 }}>
          Outrein is free and MIT licensed. Docs, recipes, and small, well-tested changes are welcome. Leave personal chats and keys out of issues and screenshots.
        </Typography>
        <Box sx={{ mt: 5, display: "grid", gridTemplateColumns: { xs: "1fr", sm: "1fr 1fr" }, gap: 2 }}>
          {PATHS.map((item) => (
            <Box
              key={item.title}
              sx={{
                p: 2.5,
                borderRadius: "16px",
                bgcolor: "var(--oh-elevated)",
                boxShadow: "var(--oh-shadow-card)",
                display: "flex",
                flexDirection: "column",
              }}
            >
              <Typography sx={{ fontSize: 20, fontWeight: 650, letterSpacing: "-0.02em" }}>{item.title}</Typography>
              <Typography sx={{ mt: 1.25, fontSize: 15, color: "var(--oh-label-2)", lineHeight: 1.45, flex: 1 }}>
                {item.body}
              </Typography>
              <Button href={item.href} sx={{ mt: 2, px: 0, alignSelf: "flex-start", textTransform: "none" }}>
                {item.action}
              </Button>
            </Box>
          ))}
        </Box>
        <Box sx={{ mt: 8, maxWidth: 640 }}>
          <Typography component="h2" variant="h2" sx={{ fontSize: 28 }}>
            A first change
          </Typography>
          <Typography sx={{ mt: 1.25, fontSize: 16, color: "var(--oh-label-2)", lineHeight: 1.5 }}>
            Clone the repository, run the tests in CONTRIBUTING.md, and pick one starter issue. UI changes need light and dark screenshots. macOS-only work needs the mac-ci label so those checks run.
          </Typography>
          <Button
            variant="contained"
            href={`${SOURCE_URL}/blob/main/CONTRIBUTING.md`}
            sx={{ mt: 3, minHeight: 44 }}
          >
            Start with the guide
          </Button>
        </Box>
      </Box>
      <Footer weatherCredit={false} />
    </>
  );
}
