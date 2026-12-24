/**
 * The demo movie's scenes, in order. Each is a screen of the app's preview build
 * (src/preview.tsx, opened as /?preview=1#<view>) with a caption. Keep the
 * captions in step with CHAPTERS in src/components/Demo.tsx.
 *
 * A scene may set `query` for extra preview params, such as `who=1`.
 */
export const SCENE_SECONDS = 6;
export const SCENES = [
  { view: "welcome-empty", caption: "First run picks a model for this Mac" },
  { view: "welcome-chat", caption: "Then a chat, with a few starters" },
  { view: "home", caption: "Ask in plain words", type: "Help me write a short note about moving our weekly meeting" },
  { view: "chat", caption: "A chat that stays on this Mac" },
  { view: "modes", query: "who=1", caption: "An assistant, with a name and a job" },
  { view: "import-preview", caption: "Bring chats from ChatGPT or Claude" },
  { view: "listen-live", caption: "Listen writes the call down here" },
  { view: "journal", caption: "Overnight, dreaming files what it learned" },
  { view: "self-check", caption: "The harness checks and adapts" },
  { view: "prove-score", caption: "Before and after, in a plain sentence" },
  { view: "recipes", caption: "Recipes, with starters to begin" },
  { view: "runs-read", caption: "Runs, drawn as a landscape" },
];
