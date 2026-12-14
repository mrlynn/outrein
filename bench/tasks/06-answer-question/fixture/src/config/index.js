import { readFileSync } from "node:fs";
import { ENV_PREFIX } from "./constants.js";

const defaults = JSON.parse(readFileSync(new URL("./defaults.json", import.meta.url), "utf8"));

function envNumber(env, name, fallback) {
  const raw = env[ENV_PREFIX + name];
  const n = Number.parseInt(raw ?? "", 10);
  return Number.isFinite(n) ? n : fallback;
}

export function loadConfig(env) {
  return {
    http: {
      port: envNumber(env, "HTTP_PORT", defaults.http.port),
      host: env[ENV_PREFIX + "HTTP_HOST"] ?? defaults.http.host,
    },
    // PORT is the metrics exporter's port, not the HTTP server's.
    metrics: { port: envNumber(env, "METRICS_PORT", defaults.metrics.port) },
  };
}
