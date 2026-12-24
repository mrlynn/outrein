import { Box, Button, Dialog, Typography } from "@mui/material";
import { cssVar, radius, space, typeScale } from "../design/tokens";
import { GALLERY_NEW_FILE_URL, GALLERY_PR_URL } from "../recipes/gallery";

export function RecipeShareSheet({
  open,
  recipeName,
  path,
  onClose,
  onReveal,
  onOpenGithub,
}: {
  open: boolean;
  recipeName: string;
  path: string | null;
  onClose: () => void;
  onReveal?: (path: string) => void;
  onOpenGithub?: (url: string) => void;
}) {
  return (
    <Dialog open={open} onClose={onClose} maxWidth="sm" fullWidth aria-labelledby="recipe-share-title">
      <Box sx={{ p: `${space[5]}px`, display: "flex", flexDirection: "column", gap: 2 }}>
        <Box>
          <Typography id="recipe-share-title" component="h2" sx={{ fontSize: typeScale.title2, fontWeight: 600 }}>
            Share to gallery
          </Typography>
          <Typography sx={{ mt: 0.75, fontSize: typeScale.small, color: cssVar.label2, lineHeight: 1.45 }}>
            Outrein does not upload recipes. You submit yours with a pull request on GitHub.
          </Typography>
        </Box>
        <Box sx={{ p: 1.5, borderRadius: `${radius.md}px`, bgcolor: cssVar.fill }}>
          <Typography
            sx={{
              fontSize: typeScale.body,
              fontWeight: 600,
              overflow: "hidden",
              textOverflow: "ellipsis",
              whiteSpace: "nowrap",
            }}
          >
            {recipeName || "This recipe"}
          </Typography>
          <Typography
            sx={{
              fontSize: typeScale.small,
              color: cssVar.label2,
              mt: 0.4,
              lineHeight: 1.45,
              overflowWrap: "anywhere",
            }}
          >
            {path ? `Saved as ${path}` : "The recipe file is ready to add to gallery/."}
          </Typography>
        </Box>
        <Box component="ol" sx={{ m: 0, pl: 2.25, display: "flex", flexDirection: "column", gap: 0.75 }}>
          <Box component="li" sx={{ fontSize: typeScale.small, color: cssVar.label2, lineHeight: 1.45 }}>
            Unpack the `.outrein-recipe` file into `gallery/your-recipe/` so reviewers can read the JSON and Markdown.
          </Box>
          <Box component="li" sx={{ fontSize: typeScale.small, color: cssVar.label2, lineHeight: 1.45 }}>
            Run `npm run gallery:build` so the packed file and `gallery/index.json` stay in step.
          </Box>
          <Box component="li" sx={{ fontSize: typeScale.small, color: cssVar.label2, lineHeight: 1.45 }}>
            Open a pull request. Use your GitHub handle as the author. Do not invent a community name.
          </Box>
        </Box>
        <Box sx={{ display: "flex", justifyContent: "flex-end", gap: 1, flexWrap: "wrap" }}>
          <Button onClick={onClose}>Done</Button>
          {path && onReveal && <Button onClick={() => onReveal(path)}>Reveal in Finder</Button>}
          <Button onClick={() => onOpenGithub?.(GALLERY_NEW_FILE_URL)}>Add a file on GitHub</Button>
          <Button variant="contained" onClick={() => onOpenGithub?.(GALLERY_PR_URL)}>
            Open a pull request
          </Button>
        </Box>
      </Box>
    </Dialog>
  );
}
