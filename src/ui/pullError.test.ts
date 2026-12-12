import { describe, expect, it } from "vitest";
import { explainPullError } from "./pullError";

const RAW = 'pull model manifest: 400: {"error":"Repository is not GGUF or is not compatible with llama.cpp"}';

describe("explainPullError", () => {
  it("maps each known Ollama failure and keeps the raw text", () => {
    const cases: Array<[string, string, string]> = [
      [RAW, "not a GGUF build", "GGUF version"],
      ['pull model manifest: 404: {"error":"The requested URL returned error: 404"}', "could not find", "still published"],
      ["model 'hf.co/missing/repo' not found", "could not find", "still published"],
      ["write /Users/me/.ollama/models/blobs/sha256-abc: no space left on device", "not enough free disk", "Free some space"],
      ['pull model manifest: 401: {"error":"Invalid username or password."}', "gated", "sign in to Hugging Face"],
      [
        'pull model manifest: 403: {"error":"Access to model org/name is restricted and you are not in the authorized list."}',
        "gated",
        "sign in to Hugging Face",
      ],
      [
        "Could not reach Ollama at http://127.0.0.1:11434 to install qwen: connection refused",
        "could not reach Ollama",
        "Ollama is running",
      ],
      ["something unexpected from the server", "could not install", "what Ollama sent back"],
    ];
    for (const [raw, message, next] of cases) {
      const explained = explainPullError(raw);
      expect(explained.message.toLowerCase()).toContain(message.toLowerCase());
      expect(explained.next).toContain(next);
      expect(explained.raw).toContain(raw);
    }
  });

  it("reads a message the backend already explained", () => {
    const explained = explainPullError(RAW);
    const formatted = `${explained.message}\n\n${explained.next}\n\nDetails:\n${explained.raw}`;
    const again = explainPullError(formatted);
    expect(again.message).toBe(explained.message);
    expect(again.next).toBe(explained.next);
    expect(again.raw).toContain("not compatible with llama.cpp");
  });
});
