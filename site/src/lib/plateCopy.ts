/** Specimen captions and field-guide entries. Every line names a real Outrein capability. */

export const PLATE_SPECIMENS = [
  { feather: "primary", caption: "Memory", note: "Saved facts you can search, pin, forget, and scope." },
  { feather: "covert", caption: "Tools", note: "Writes, shell and the web ask first." },
  { feather: "tail", caption: "Assistants", note: "A name, a job, a voice, and limits." },
  { feather: "down", caption: "Dreaming", note: "Overnight it learns from your work. Nothing changes until you keep it." },
  { feather: "quill", caption: "Adaptive harness", note: "The harness adapts to the model on this Mac." },
] as const;

export const FIELD_GUIDE = [
  {
    look: "reader",
    scene: "journal",
    ink: "blue",
    name: "Reader",
    plate: "Journal",
    title: "Bird with a book",
    body: "Wren edits writing and keeps your voice.",
  },
  {
    look: "lens",
    scene: "lab",
    ink: "plum",
    name: "Lens",
    plate: "Lab",
    title: "Bird with a magnifying glass",
    body: "Rook reviews code and looks for what breaks.",
  },
  {
    look: "glasses",
    scene: "search",
    ink: "russet",
    name: "Glasses",
    plate: "Search",
    title: "Bird with binoculars",
    body: "Scout looks things up and shows the source.",
  },
  {
    look: "garden",
    scene: "memory",
    ink: "moss",
    name: "Garden",
    plate: "Memory",
    title: "Bird with a watering can",
    body: "Memory lists every saved fact, so you can search, edit, pin, forget, and scope it.",
  },
] as const;

/** Phrases that must already exist in the site or the app copy. */
export const REAL_FEATURE_PHRASES = [
  "Memory",
  "Tools",
  "Assistants",
  "Dreaming",
  "Adaptive harness",
  "Wren edits writing",
  "Rook reviews code",
  "looks for what breaks",
  "Scout looks things up",
  "saved fact",
  "watering can",
  "magnifying glass",
  "binoculars",
  "Bird with a book",
] as const;
