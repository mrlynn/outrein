/** Plain-language pull failures. Wording matches `explain_pull_error` in ollama.rs. */

export interface PullFailure {
  message: string;
  next: string;
  raw: string;
}

const DETAILS = "\n\nDetails:\n";

export function explainPullError(raw: string): PullFailure {
  const text = raw.trim();
  const marker = text.indexOf(DETAILS);
  if (marker >= 0) {
    const head = text.slice(0, marker);
    const body = text.slice(marker + DETAILS.length);
    const [message, ...rest] = head.split("\n\n");
    return { message: message ?? "", next: rest.join("\n\n"), raw: body };
  }
  const lower = text.toLowerCase();
  const kind = classify(lower);
  return { message: kind.message, next: kind.next, raw: text };
}

function classify(lower: string): { message: string; next: string } {
  if (lower.includes("not gguf") || lower.includes("not compatible with llama.cpp")) {
    return {
      message: "This repo is not a GGUF build, so Ollama cannot install it.",
      next: "Choose a GGUF version of the model. The model page lists any that Hugging Face has.",
    };
  }
  if (lower.includes("not found") || lower.includes("404") || lower.includes("no such file")) {
    return {
      message: "Ollama could not find that model.",
      next: "Check the name, or search Hugging Face for a GGUF repo that is still published.",
    };
  }
  if (
    lower.includes("no space left") ||
    lower.includes("disk full") ||
    lower.includes("not enough space") ||
    lower.includes("enospc")
  ) {
    return {
      message: "There is not enough free disk to finish this install.",
      next: "Free some space, then try again. A smaller quantization uses less disk.",
    };
  }
  if (
    lower.includes("401") ||
    lower.includes("403") ||
    lower.includes("unauthorized") ||
    lower.includes("forbidden") ||
    lower.includes("gated") ||
    lower.includes("invalid username or password") ||
    lower.includes("authentication required") ||
    lower.includes("access is restricted") ||
    lower.includes("is restricted")
  ) {
    return {
      message: "This repo is gated, or Ollama needs a Hugging Face login.",
      next: "Accept the license on the model page, sign in to Hugging Face, and try the install again.",
    };
  }
  if (
    lower.includes("could not reach") ||
    lower.includes("connection refused") ||
    lower.includes("connection reset") ||
    lower.includes("timed out") ||
    lower.includes("timeout") ||
    lower.includes("offline") ||
    lower.includes("failed to connect") ||
    lower.includes("network is unreachable") ||
    lower.includes("dns") ||
    lower.includes("temporarily unavailable")
  ) {
    return {
      message: "OpenHarness could not reach Ollama.",
      next: "Check that Ollama is running and that this machine is online, then try again.",
    };
  }
  return {
    message: "Ollama could not install this model.",
    next: "The details below are what Ollama sent back.",
  };
}
