/** Human labels for recipe tools. One map, used everywhere a tool id is shown. */
const TOOL_LABELS: Record<string, string> = {
  load_skill: "Load a stage's instructions",
  save_stage_result: "Save this stage's result",
  skip_stage: "Skip ahead",
  list_dir: "List files",
  glob: "Find files",
  grep: "Search file contents",
  search_code: "Search code by meaning",
  read_file: "Read a file",
  search_replace: "Edit a file",
  write_file: "Write a file",
  run_shell: "Run a shell command",
  fetch_url: "Fetch a web page",
  web_search: "Search the web",
  remember: "Save a memory",
  delegate: "Hand work to another assistant",
  image_generate: "Make an image",
  image_edit: "Edit an image",
  transform_image: "Transform an image",
  set_poem_intent: "Set the poem's intent",
  set_poem_form: "Set the poem's form",
  analyze_meter: "Check the meter",
  build_stanza_map: "Build the stanza map",
  propose_arc_edits: "Propose arc edits",
  apply_edit: "Apply an edit",
  export_poem: "Export the poem",
};

export function toolLabel(id: string): string {
  const known = TOOL_LABELS[id];
  if (known) return known;
  if (id.includes("__")) {
    const name = id.split("__").pop() ?? id;
    return name.replace(/[_-]+/g, " ");
  }
  return id.replace(/[_-]+/g, " ");
}

export function toolLabels(ids: string[]): string[] {
  return ids.map(toolLabel);
}

export function toolsLine(ids: string[]): string {
  if (!ids.length) return "This recipe uses no extra tools.";
  return toolLabels(ids).join(", ");
}
