import { readFileSync } from "node:fs";
import { join } from "node:path";
import { Box, Button, Typography } from "@mui/material";
import { Nav } from "@/components/Nav";
import { Footer } from "@/components/Footer";
import { SOURCE_URL } from "@/lib/links";

type GalleryEntry = {
  id: string;
  name: string;
  promise: string;
  duration: string;
  stageCount: number;
  privacy: string;
  author: string;
  file: string;
};

type GalleryIndex = {
  recipes: GalleryEntry[];
};

const title = "Shared recipes · Outrein";
const description = "Browse recipes people made for Outrein, and add one in the app. The gallery is hosted on GitHub.";

export const metadata = {
  title,
  description,
  alternates: { canonical: "/recipes" },
  openGraph: { title, description, url: "/recipes", siteName: "Outrein", images: ["/og.png"] },
};

function loadIndex(): GalleryIndex {
  const path = join(process.cwd(), "..", "gallery", "index.json");
  return JSON.parse(readFileSync(path, "utf8")) as GalleryIndex;
}

export default function RecipesPage() {
  const index = loadIndex();
  return (
    <>
      <Nav />
      <Box component="main" sx={{ maxWidth: 1200, mx: "auto", px: { xs: 2.5, sm: 3 }, py: { xs: 6, md: 9 } }}>
        <Typography component="h1" variant="h1" sx={{ fontSize: "clamp(34px, 5vw, 52px)" }}>
          Shared recipes
        </Typography>
        <Typography sx={{ mt: 1.5, fontSize: 18, color: "var(--oh-label-2)", maxWidth: 640, lineHeight: 1.5 }}>
          Guided projects people made for Outrein. Download a file, or open Recipes › Shared in the app. The list is read from GitHub when this page is built.
        </Typography>
        <Box sx={{ mt: 5, display: "grid", gridTemplateColumns: { xs: "1fr", sm: "1fr 1fr" }, gap: 2 }}>
          {index.recipes.map((recipe) => (
            <Box
              key={recipe.id}
              sx={{
                p: 2.5,
                borderRadius: "16px",
                bgcolor: "var(--oh-elevated)",
                boxShadow: "var(--oh-shadow-card)",
              }}
            >
              <Typography sx={{ fontSize: 20, fontWeight: 650, letterSpacing: "-0.02em" }}>{recipe.name}</Typography>
              <Typography sx={{ mt: 0.4, fontSize: 13, color: "var(--oh-label-3)" }}>
                {recipe.author} · {recipe.duration} · {recipe.stageCount} stages
              </Typography>
              <Typography sx={{ mt: 1.25, fontSize: 15, color: "var(--oh-label-2)", lineHeight: 1.45 }}>{recipe.promise}</Typography>
              <Typography sx={{ mt: 1.25, fontSize: 13, color: "var(--oh-label-3)", lineHeight: 1.45 }}>{recipe.privacy}</Typography>
              <Button href={`${SOURCE_URL}/raw/main/gallery/${recipe.file}`} sx={{ mt: 2, px: 0, textTransform: "none" }}>
                Download recipe
              </Button>
            </Box>
          ))}
        </Box>
        <Box sx={{ mt: 8, maxWidth: 640 }}>
          <Typography component="h2" variant="h2" sx={{ fontSize: 28 }}>
            Submit yours
          </Typography>
          <Typography sx={{ mt: 1.25, fontSize: 16, color: "var(--oh-label-2)", lineHeight: 1.5 }}>
            Add a recipe folder under gallery/ and open a pull request. Run npm run gallery:build so the packed file and index stay in step. Use your GitHub handle as the author. The notes are in{" "}
            <Box component="a" href={`${SOURCE_URL}/blob/main/gallery/README.md`} sx={{ color: "var(--oh-accent)" }}>
              gallery/README.md
            </Box>
            . More ways to help are on the{" "}
            <Box component="a" href="/contribute" sx={{ color: "var(--oh-accent)" }}>
              Contribute
            </Box>{" "}
            page.
          </Typography>
        </Box>
      </Box>
      <Footer weatherCredit={false} />
    </>
  );
}
