/** Shared prompt-fill math for the chat model pill and the Runs context meter. */

export function fillPercent(count: number, window: number): number {
  if (!Number.isFinite(count) || !Number.isFinite(window) || window <= 0) return 0;
  return Math.min(100, Math.max(0, (count / window) * 100));
}

/** Ollama truncated the prompt when the counted prompt tokens fill `num_ctx`. */
export function promptWasTruncated(promptEvalCount: number | null | undefined, numCtx: number): boolean {
  return promptEvalCount != null && numCtx > 0 && promptEvalCount >= numCtx;
}
