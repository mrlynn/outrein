/** One plain message and one fix for a first-run problem. */

export type FailKind = "network" | "disk" | "interrupted" | "engine" | "other";

export interface Failure {
  kind: FailKind;
  title: string;
  body: string;
  fix: string;
}

export function classifyFailure(message: string): Failure {
  const m = message.toLowerCase();
  if ((m.includes("needs") && m.includes("gb free")) || m.includes("no space") || m.includes("not enough disk") || m.includes("more than this mac has free")) {
    return {
      kind: "disk",
      title: "Not enough free disk",
      body: "This model needs more free space than this Mac has right now.",
      fix: "Free some space, or choose a smaller model.",
    };
  }
  if (
    m.includes("could not reach") ||
    m.includes("network") ||
    m.includes("dns") ||
    m.includes("timed out") ||
    m.includes("connection refused") ||
    m.includes("error sending request") ||
    m.includes("failed to fetch")
  ) {
    return {
      kind: "network",
      title: "No network",
      body: "Outrein couldn't reach the download. Check that this Mac is online.",
      fix: "Connect to the internet, then try again.",
    };
  }
  if (m.includes("download stopped") || m.includes("broke off") || m.includes("cancelled") || m.includes("interrupted")) {
    return {
      kind: "interrupted",
      title: "Download interrupted",
      body: "The download stopped. What already came down is still here.",
      fix: "Resume the download.",
    };
  }
  if (m.includes("engine") || m.includes("llama-server") || m.includes("sidecar") || m.includes("failed to start") || m.includes("didn't start")) {
    return {
      kind: "engine",
      title: "The built-in engine didn't start",
      body: "Outrein's own engine couldn't start, so it can't run a downloaded model yet.",
      fix: "Restart the engine, or use a model server you already have.",
    };
  }
  return { kind: "other", title: "That didn't work", body: message, fix: "Try again." };
}
