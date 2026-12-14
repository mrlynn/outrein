# PRD — Vision & Image Generation for OpenHarness

**Branch target:** `spike/vision-imagegen` (off `main`)
**Status:** Draft v1
**Owner:** michael.lynn

---

## 1. Problem

OpenHarness is a local-first harness for studying and running coding agents. Today it is
text-only in both directions:

- **Input:** the agent cannot see. It can't verify what its own UI changes look like, can't
  interpret screenshots, and can't close the "did the change actually render correctly?" loop.
- **Output:** the agent cannot create images. Card art, mockups, and diagrams must be produced
  by hand and dropped in.

Both gaps share one piece of plumbing: a multimodal/image backend adapter and a tool surface.

## 2. Goals

1. **Vision input (priority):** user can paste/drag an image into the composer; the agent can
   capture and inspect screenshots of the running app. This makes the verify loop *self-verifying*.
2. **Image generation (secondary):** the agent can generate images with an open model into the
   workspace, rendered inline in chat.
3. Local-first: every capability has a zero-network path (Ollama or Apple-native).
4. No new permission machinery — reuse the existing approval flow for writes.

## 3. Non-goals

- Fine-tuning or training image models.
- Image editing models (inpainting/outpainting UI) — v2.
- Video or audio modalities.
- Cloud-only backends as a requirement (cloud APIs are allowed as an *option*).

## 4. Users & use cases

| User | Use case |
|---|---|
| Agent author | Paste a screenshot of a competitor's harness UI and ask the agent to replicate a pattern |
| Agent (autonomous) | After a UI edit: run the app, screenshot, compare to the request, iterate — "screenshot as definition of done" |
| Card designer | "Generate concept art for the Recall Map card" — output lands in the card library |
| Triage user | Screenshot of a failing run in another tool, pasted in for diagnosis |

## 5. Requirements

### 5.1 Vision input (P0)

- R1: Composer accepts pasted and dragged images (PNG/JPEG), shows a thumbnail chip, and
  includes them in the next message as base64 data URLs.
- R2: Messages with images render in `MessageBubble`; images are lazily decoded and can be
  opened full-size.
- R3: A new backend capability flag `vision: true`. Models with vision (e.g. `qwen2.5vl`,
  `llama3.2-vision` via Ollama) receive images; non-vision models get an explicit
  "[image omitted: model has no vision]" marker rather than silent failure.
- R4: New tool `capture_screenshot(window | region, path)` — a *write* to a workspace path,
  gated by the existing approval flow. Implementation may shell out to macOS `screencapture`
  or use a Tauri window-capture API; the spike picks whichever works on macOS 14+.
- R5: Tool results of image type render inline in the message stream (reuse the PNG rendering
  path in `src/cards/png.ts`).

### 5.2 Image generation (P1)

- R6: New module `src-tauri/src/imagegen.rs` with a `ImagegenBackend` trait:
  `generate(prompt, opts { width, height, seed }) -> PngBytes`.
- R7: Two backends:
  - **`OllamaImagegen`** — via Ollama's image API with a pullable open model
    (candidates: `qwen-image`, `flux`, `sd3`, depending on what is pullable on the dev
    machine; the spike confirms availability and disk footprint first).
  - **`MlxImagegen`** — Apple-native via `mlx-diffusion` running FLUX.1-schnell or
    SDXL-Turbo on Metal. Shells out to a small bundled helper; the helper process is
    spawned only with approval, like other local processes.
- R8: Optional third-party: OpenAI-compatible image endpoints (Repro/FAL/Together serving
  FLUX/SDXL) behind a settings field. Must be explicitly enabled; never auto-on.
- R9: New tool `generate_image(prompt, filename)`. Output path must be inside the workspace
  (reject `..` and absolute outside paths — same guard style as skill/script path checks).
  Gated as a write.
- R10: Generated images are stored under `<workspace>/.openharness/generated/` and are
  gitignore-suggestable, not silently committed.
- R11: The model card pill / profile shows which backend generated an image (provenance).

### 5.3 Cross-cutting (P0)

- R12: `ChatEvent::ToolCall` variants carry image attachments; the run timeline and Run
  Debugger show them.
- R13: All image data persisted to SQLite as file paths + metadata, never raw blobs
  (keep the DB small; blobs live in the workspace or app-data dir).
- R14: Config lives in the existing profiles system: per-profile `vision_model` and
  `imagegen_backend` fields.
- R15: Everything degrades gracefully when no backend is installed: tools return a clear
  actionable error ("pull a vision model: `ollama pull qwen2.5vl`") — never a crash.

## 6. Design notes

- **Why vision input first:** it converts the harness's core thesis (measure agent behavior)
  into a loop the agent can close itself. Generation is delightful; vision is load-bearing.
- **Security line:** screenshots and generations are writes. We add no new approval classes;
  we reuse the existing per-session grant UI. The screenshot helper is the only new
  subprocess type and is named in the approval dialog.
- **Cost control:** vision models are large; default to on-demand attachment, and let the
  system prompt inject the vision model name only when an image is actually present
  (progressive disclosure, same philosophy as skills).

## 7. Milestones

### Spike (this branch) — 1–2 days
- [ ] Inventory: `ollama list`, disk headroom, which image/vision models are pullable.
- [ ] `ImagegenBackend` trait + `OllamaImagegen` proof: text → PNG end-to-end in a test.
- [ ] Composer paste → base64 → model round-trip with `qwen2.5vl` (or nearest installed).
- [ ] Decision memo in this doc: which generation backend ships in Phase 1.

### Phase 1 — Vision input
- R1–R5, R12, R15. Acceptance: agent can screenshot its own UI change, describe a
  regression from an image, and cite the screenshot in its answer.

### Phase 2 — Image generation
- R6–R11, R13–R14. Acceptance: "generate concept art for X" produces an inline image,
  saved to the workspace, provenance recorded, and the Lab can diff runs with/without it.

### Phase 3 — Verify-loop integration
- Wire screenshots into `verify.rs` as a loop condition option: "keep iterating until the
  screenshot matches the spec" (vision model judges pass/fail with a written rationale,
  surfaced in the Run Debugger).

## 8. Risks & mitigations

| Risk | Mitigation |
|---|---|
| Open image models are weak at text rendering (gibberish labels) | Scope generation to non-text art; use UI-mock requests only as experiments |
| Apple Silicon memory pressure with 20B models | Prefer schnell-class quantized models; make model choice a settings field, not a default |
| `screencapture` permissions on macOS (Screen Recording TCC) | Detect and instruct on first use; fall back to Tauri window capture API |
| DB bloat from base64 images | R13: paths only, never blobs |
| Scope creep into image editing | Non-goal §3; revisit in v2 |

## 9. Open questions

1. Which generation backend is primary: Ollama (simpler, already integrated) vs MLX
   (faster, Metal-native, needs a helper process)? Spike decides.
2. Do we want vision models in the *bakeoff* (head-to-head comparison), or just in chat?
   Affects whether vision is a backend capability or a per-profile setting. (Leaning: both —
   capability flag + profile override.)
3. Should screenshots of the app be auto-captured on verify failures even before the agent
   asks? (Cheaper diagnosis, more subprocess surface.)

## 10. Success metrics

- Agent completes a UI-change task with ≥1 self-verification screenshot where text-only
  runs did not (measurable via the Lab probes).
- Time from paste to vision-annotated answer < 30s on an M-series Mac with a local model.
- Zero new approval classes introduced (verified by code review of the permission surface).