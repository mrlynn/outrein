#!/usr/bin/env node
// A tiny todo list kept in todos.json next to this file, or in $TODO_FILE.
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const FILE = process.env.TODO_FILE || join(dirname(fileURLToPath(import.meta.url)), "todos.json");

function load() {
  if (!existsSync(FILE)) return [];
  return JSON.parse(readFileSync(FILE, "utf8"));
}

function save(todos) {
  writeFileSync(FILE, JSON.stringify(todos, null, 2) + "\n");
}

const [command, ...args] = process.argv.slice(2);

switch (command) {
  case "add": {
    const text = args.join(" ").trim();
    if (!text) {
      console.error("Usage: todo add <text>");
      process.exit(1);
    }
    const todos = load();
    todos.push({ text });
    save(todos);
    console.log(`Added: ${text}`);
    break;
  }
  case "list": {
    const todos = load();
    if (todos.length === 0) console.log("Nothing to do.");
    todos.forEach((todo, i) => console.log(`${i + 1}. ${todo.text}`));
    break;
  }
  default:
    console.error("Usage: todo add <text> | list");
    process.exit(1);
}
