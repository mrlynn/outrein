# Shared recipe gallery

This folder is the shared recipe gallery. GitHub hosts it. The app fetches `gallery/index.json` from `main` only when someone opens Recipes › Shared.

Each recipe is a folder of JSON and Markdown, the same shape a recipe already uses:

- `recipe.json`
- `prompts/system.md`
- `skills/*/SKILL.md`

`npm run gallery:build` validates every folder with the same checker the app uses, packs each one as a `.outrein-recipe` file, and rewrites `index.json`. CI fails if an entry is invalid or the index is stale.

## Submit a recipe

1. Make a recipe in Outrein, or write the folder by hand.
2. Give it an id that is not a built-in id. `gallery.your-name` is a good pattern.
3. Put the folder in `gallery/your-recipe/`.
4. Set `author` in `recipe.json` to your GitHub handle. Do not invent a community author.
5. Run `npm run gallery:build`.
6. Open a pull request with the folder, the packed `.outrein-recipe` file, and `index.json`.

Recipes never carry executable code. Keep the work local: no web and no shell unless the recipe truly needs them, and never with `localOnly`.

The app does not upload recipes. **Share to gallery…** exports a file and explains these steps.
