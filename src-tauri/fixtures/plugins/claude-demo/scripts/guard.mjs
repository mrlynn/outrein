#!/usr/bin/env node
// A Claude Code PreToolUse hook: refuses `rm -rf`, asks before `git push`.
let input = "";
process.stdin.on("data", (c) => (input += c));
process.stdin.on("end", () => {
  const { tool_input } = JSON.parse(input);
  const command = String(tool_input?.command ?? "");
  if (/\brm\s+-rf\b/.test(command)) {
    process.stderr.write("claude-demo refuses rm -rf");
    process.exit(2);
  }
  if (/\bgit\s+push\b/.test(command)) {
    process.stdout.write(
      JSON.stringify({
        hookSpecificOutput: {
          hookEventName: "PreToolUse",
          permissionDecision: "ask",
          permissionDecisionReason: "Pushing leaves this Mac",
        },
      }),
    );
  }
  process.exit(0);
});
