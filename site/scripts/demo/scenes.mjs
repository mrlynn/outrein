/**
 * The demo movie's scenes, in order. Each is a screen of the app's preview build
 * (src/preview.tsx, opened as /?preview=1#<view>) with a caption. Keep the
 * captions in step with CHAPTERS in src/components/Demo.tsx.
 */
export const SCENE_SECONDS = 6;
export const SCENES = [
  { view: "home", caption: "Home, under a living plate" },
  { view: "home", caption: "Ask in plain words", continues: true, type: "Finish the Breakout game so it plays like the arcade original" },
  { view: "agent-run", caption: "The agent works, step by step" },
  { view: "folder-ask", caption: "It asks before it acts" },
  { view: "computer-ask", caption: "It can use your Mac's apps" },
  { view: "files", caption: "Files beside the chat" },
  { view: "projects", caption: "Projects with a brief and a wiki" },
  { view: "compare", caption: "Compare models by how they behave" },
  { view: "runs", caption: "Every step, in the Runs debugger" },
  { view: "journal", caption: "It sleeps on your day" },
];
