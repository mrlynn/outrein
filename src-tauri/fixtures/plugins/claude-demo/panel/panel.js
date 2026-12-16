// The Clock panel: asks this plugin's own `now` tool for the time and can put
// it in the message box. `openharness` is the bridge the app adds to the page.
const time = document.getElementById("time");
const where = document.getElementById("where");
const error = document.getElementById("error");
const ask = document.getElementById("ask");
const insert = document.getElementById("insert");

openharness.workspace().then((folder) => {
  where.textContent = folder ? `Chat folder: ${folder}` : "This chat has no folder.";
});

ask.addEventListener("click", async () => {
  error.hidden = true;
  ask.disabled = true;
  try {
    const result = await openharness.callTool("now", {});
    if (!result.ok) throw new Error(result.output || "The tool failed.");
    time.textContent = result.output;
    insert.disabled = false;
  } catch (e) {
    error.textContent = String(e.message || e);
    error.hidden = false;
  } finally {
    ask.disabled = false;
  }
});

insert.addEventListener("click", () => openharness.insertText(`The time is ${time.textContent}.`));
