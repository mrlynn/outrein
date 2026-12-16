#!/usr/bin/env node
// A tiny MCP server over stdio, with no dependencies, for plugin tests.
import readline from "node:readline";
const rl = readline.createInterface({ input: process.stdin });
const send = (msg) => process.stdout.write(JSON.stringify(msg) + "\n");
rl.on("line", (line) => {
  let req;
  try {
    req = JSON.parse(line);
  } catch {
    return;
  }
  if (req.id === undefined) return;
  if (req.method === "initialize") {
    send({
      jsonrpc: "2.0",
      id: req.id,
      result: {
        protocolVersion: req.params?.protocolVersion ?? "2025-06-18",
        capabilities: { tools: {} },
        serverInfo: { name: "clock", version: "0.1.0" },
      },
    });
  } else if (req.method === "tools/list") {
    send({
      jsonrpc: "2.0",
      id: req.id,
      result: {
        tools: [
          { name: "now", description: "The current time as ISO 8601", inputSchema: { type: "object", properties: {} } },
          { name: "data_dir", description: "Where the plugin keeps its data", inputSchema: { type: "object", properties: {} } },
        ],
      },
    });
  } else if (req.method === "tools/call") {
    const text = req.params?.name === "data_dir" ? String(process.env.CLOCK_DATA) : `${process.env.CLOCK_LABEL ?? ""} ${new Date().toISOString()}`.trim();
    send({ jsonrpc: "2.0", id: req.id, result: { content: [{ type: "text", text }] } });
  } else {
    send({ jsonrpc: "2.0", id: req.id, error: { code: -32601, message: "method not found" } });
  }
});
