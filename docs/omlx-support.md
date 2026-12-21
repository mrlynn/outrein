# First-class OMLX support

## Setup

Open **Settings → Models**, enable **OMLX**, and enter the server URL and API key from OMLX's security settings. The preset URL is `http://localhost:8000/v1`. Leave the key blank only when the server allows unauthenticated access. **Test connection** checks the edited fields without saving or enabling the server. Save settings to apply them.

OMLX is added as a disabled preset to new and existing configurations. Existing backend IDs, URLs, credentials and enablement are retained, including a custom backend already using the `omlx` ID. Existing generic MLX at port 8080 stays separate. Credentials use Outrein's existing local backend settings storage and masked UI; they are not imported automatically from OMLX.

## Implementation and boundaries

The existing OpenAI-compatible transport still handles chat, tools and authentication. OMLX adds discovery through `/v1/models/status`, joined by exact model ID to `/v1/models`. Generic servers need only `/models`; a custom server advertising `owned_by: omlx` also receives OMLX discovery without changing its saved configuration.

- Known LLM/VLM models are eligible for chat. Known audio-only, embedding and reranking models are excluded. Unrecognized model types stay unknown rather than being treated as supported or unsupported.
- Reported VLM support reaches the existing image-input guard. Explicit server metadata overrides model-name guesses; user overrides still take precedence. Tool support is not inferred from an LLM label.
- Context length is the smallest positive advertised `max_model_len`, `max_context_window` and `model_context_length`. Output-only `max_tokens` is not a context limit. Automatic context uses this limit, capped by Outrein's existing 131,072-token ceiling. Manual preferences above the limit are clamped for execution, without rewriting the saved value; smaller preferences remain effective.
- Context metadata is cached for one minute, refreshed with the model catalog and invalidated when backend settings are saved. Successful discovery with unknown limits is also cached; failed discovery can retry. Unknown limits retain the existing 8,192-token fallback.
- Missing, rejected or malformed optional OMLX status metadata keeps ordinary discovery working and returns a warning shown by Test connection. Authentication failures on the main model list produce credential guidance without echoing response bodies or keys. Discovery requests are bounded; a whole backend-list operation has a 12-second backstop.

### What already existed

Backend settings storage, masked API-key entry, OpenAI bearer authentication, model selection, per-model context preferences, image-input guards and the refined settings components are reused. No second inference transport or separate credential store is introduced.

### Not in scope

Model downloads/management, embedding-provider independence, reasoning-event normalization and output-budget/model-quality tuning remain separate work. This change does not qualify a model for agentic tasks or claim live vision support without a VLM installed.

## Verification map

```text
Existing settings -> add disabled preset -> preserve IDs / credentials [Rust migration test]
Edited settings -> test without saving -> success / auth error / empty catalog [UI tests]
                         |-> credential edits invalidate stale response [UI test]
/models -> generic catalog [HTTP fixture]
        -> OMLX /models/status -> LLM / VLM / audio / embedding / reranker / unknown [HTTP fixture]
                             -> 404 / 403 / malformed -> unknown + warning [HTTP fixture + UI]
Metadata -> context cache -> auto / manual clamp / lower manual preference [runtime integration]
                        -> catalog refresh -> smaller limit [runtime integration]
         -> vision guard -> server "no" overrides vision-like name [runtime integration]
Real OMLX server -> new binary -> filtered catalog + context + chat [isolated live smoke]
```

The UI is checked in a temporary browser preview using the app's theme and production backend settings component. That check covers layout and interaction, not a full native Tauri UI session. Live checks use a private temporary database and do not modify personal Outrein settings.

## Results

- Frontend: **470 tests passed**, including four new setup/connection tests; TypeScript and production build passed. Existing canvas-test and bundle warnings remain.
- Rust: **870 tests passed, 0 failed, 6 ignored**, including discovery/authentication, migration, context/vision integration and the stalled-server deadline.
- Fresh CLI build passed. The black-box diagnostic harness passes **19/22**, including the new OMLX modality/context contract. The remaining three are the existing separate-reasoning cases (both transports) and generic modality filtering without metadata. The latter remains unknown by design rather than adding audio-name guesses. All previously passing contracts remain green.
- Live installed OMLX: only `Qwen3-1.7B-4bit` appears in the chat catalog; the three installed speech models are excluded. Its advertised **40,960-token** limit reaches runtime context events. Invalid credentials produce actionable guidance without echoing the key. The existing custom OpenAI configuration also discovers the same capabilities. A tool-free chat returns `READY.` (test-only thinking disabled and 64-token output cap).
- Light/dark browser previews at normal and compact window widths show the production component using existing theme/layout conventions, with no console errors. No new native UI interaction claim is made.

[Sanitized live and contract evidence](omlx-support-evidence.json) includes the candidate binary hash. Personal Outrein settings were not changed. The temporary preview server and files were removed.

```sh
cargo test --manifest-path src-tauri/Cargo.toml --lib
npm test
npm run build
cargo build --manifest-path src-tauri/Cargo.toml --bin outrein
python3 bench/backend-contracts.py --bin src-tauri/target/debug/outrein --case omlx-model-modalities --out /tmp/omlx-contract.json
```

Running the full diagnostic harness intentionally returns exit 1 until its three outstanding cases are resolved; the focused OMLX contract returns exit 0.

For the subsequent Qwen3-8B qualification, budget experiments and completion/verification changes, see [Model qualification](model-qualification.md). The measurements above describe the earlier 1.7B support baseline.
