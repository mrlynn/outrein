import { useCallback, useEffect, useState } from "react";
import { Box, Button, Divider, FormControlLabel, Link, MenuItem, Select, Stack, Switch, TextField, Typography } from "@mui/material";
import { api, type ImageBackend, type ImageEngineStatus, type ImageGenSettings, type ModelEntry } from "../api";
import { builtinReady, ImageEngineSection } from "./ImageEngineSection";
import { chatModels } from "../ui/place";

export const IMAGE_GEN_DEFAULTS: ImageGenSettings = {
  provider: "off",
  url: "",
  model: "",
  apiKey: "",
  width: 1024,
  height: 1024,
  steps: 0,
  workflow: "",
  editWorkflow: "",
  review: false,
  reviewModel: "",
  reviewRetries: 2,
  engineModel: "",
  idleMinutes: 10,
  editModel: "",
};

/** Where each backend usually listens, filled in when the user picks it. */
const DEFAULT_URL: Record<ImageBackend, string> = {
  off: "",
  builtin: "",
  openai: "http://localhost:8080",
  drawthings: "http://127.0.0.1:7860",
  comfyui: "http://127.0.0.1:8188",
};

const mono = { fontFamily: "var(--oh-mono, ui-monospace, Menlo, monospace)", fontSize: 13 };

interface Props {
  /** Fixed settings for the preview and tests. Skips loading from the backend. */
  fixture?: ImageGenSettings;
  /** Fixed transform_image switch for the preview and tests. */
  transformFixture?: boolean;
  /** Fixed model list for the review picker in the preview and tests. */
  modelsFixture?: ModelEntry[];
  /** Fixed built-in engine status for the preview and tests. */
  engineFixture?: ImageEngineStatus;
  /** Fixed setup progress for the preview. */
  engineProgressFixture?: { label: string; done: number | null; total: number | null; bytesPerSec: number | null };
}

/** Status line: which tools the agent gets with these settings. */
export function offeredTools(s: ImageGenSettings, engine: ImageEngineStatus | null = null): string[] {
  if (s.provider === "builtin") {
    if (!builtinReady(s, engine)) return [];
    const canEdit = engine?.models.some((m) => m.id === s.engineModel && m.edit);
    return canEdit ? ["image_generate", "image_edit"] : ["image_generate"];
  }
  if (s.provider === "off" || !s.url.trim()) return [];
  const tools: string[] = [];
  const generate =
    s.provider === "drawthings" || (s.provider === "openai" && !!s.model.trim()) || (s.provider === "comfyui" && !!s.workflow.trim());
  if (generate) tools.push("image_generate");
  if (
    s.provider === "drawthings" ||
    (s.provider === "comfyui" && !!s.editWorkflow.trim()) ||
    (s.provider === "openai" && !!s.editModel.trim())
  )
    tools.push("image_edit");
  return tools;
}

/** Settings → Images: the local backend behind image_generate and image_edit. */
export function ImageGenSection({ fixture, transformFixture, modelsFixture, engineFixture, engineProgressFixture }: Props) {
  const [engine, setEngine] = useState<ImageEngineStatus | null>(engineFixture ?? null);
  const onEngineStatus = useCallback((status: ImageEngineStatus) => setEngine(status), []);
  const [models, setModels] = useState<ModelEntry[]>(modelsFixture ?? []);

  useEffect(() => {
    if (modelsFixture) return;
    api
      .listModels()
      .then((list) => setModels(chatModels(list.models)))
      .catch(() => setModels([]));
  }, [modelsFixture]);
  const [settings, setSettings] = useState<ImageGenSettings>(fixture ?? IMAGE_GEN_DEFAULTS);
  const [transformOn, setTransformOn] = useState(transformFixture ?? true);

  useEffect(() => {
    if (transformFixture !== undefined) return;
    api.getTransformEnabled().then(setTransformOn).catch(() => {});
  }, [transformFixture]);
  const [dirty, setDirty] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [savedNote, setSavedNote] = useState<string | null>(null);
  const [checking, setChecking] = useState(false);
  const [checkResult, setCheckResult] = useState<{ ok: boolean; text: string } | null>(null);

  const runCheck = async () => {
    setChecking(true);
    setCheckResult(null);
    try {
      setCheckResult({ ok: true, text: await api.checkImageGen(settings) });
    } catch (err) {
      setCheckResult({ ok: false, text: String(err) });
    } finally {
      setChecking(false);
    }
  };

  useEffect(() => {
    if (fixture) return;
    api.getImageGen().then(setSettings).catch(() => setSettings(IMAGE_GEN_DEFAULTS));
  }, [fixture]);

  const update = (patch: Partial<ImageGenSettings>) => {
    setSettings((s) => ({ ...s, ...patch }));
    setDirty(true);
    setError(null);
    setSavedNote(null);
    setCheckResult(null);
  };

  const pick = (provider: ImageBackend) => {
    const keepUrl = settings.url.trim() && settings.url !== DEFAULT_URL[settings.provider];
    update({ provider, url: keepUrl ? settings.url : DEFAULT_URL[provider] });
  };

  const save = async () => {
    setError(null);
    try {
      const saved = await api.setImageGen(settings);
      setSettings(saved);
      setDirty(false);
      const tools = offeredTools(saved, engine);
      setSavedNote(tools.length ? `Saved. The agent gets ${tools.join(" and ")}.` : "Saved. The agent gets no image tools.");
    } catch (err) {
      setError(String(err));
    }
  };

  const { provider } = settings;
  const tools = offeredTools(settings, engine);
  const builtin = provider === "builtin";

  return (
    <Box sx={{ pt: 1 }}>
      <FormControlLabel
        sx={{ alignItems: "flex-start", mb: 1 }}
        control={
          <Switch
            checked={transformOn}
            onChange={async (e) => {
              const next = e.target.checked;
              setTransformOn(next);
              try {
                await api.setTransformEnabled(next);
              } catch (err) {
                setTransformOn(!next);
                setError(String(err));
              }
            }}
          />
        }
        label={
          <Box>
            <Typography variant="body2">Offer transform_image</Typography>
            <Typography variant="body2" color="text.secondary" sx={{ maxWidth: 620 }}>
              Resize, crop, rotate, flip, convert and annotate with boxes, arrows and labels. Needs no image model, so any model that
              can call tools can use it. Turn it off to save a small model about 400 tokens of context.
            </Typography>
          </Box>
        }
      />
      <Divider sx={{ mb: 2 }} />
      <Typography variant="subtitle2" sx={{ mb: 0.5 }}>
        Image backend
      </Typography>
      <Typography variant="body2" color="text.secondary" sx={{ mb: 1.5, maxWidth: 680 }}>
        Gives the agent image_generate and, where the backend can edit, image_edit. Images are saved under{" "}
        <Box component="code" sx={mono}>
          images/
        </Box>{" "}
        in the chat's workspace and shown in the chat. Both tools start at Ask; change that under Tools.
      </Typography>
      <Stack direction="row" sx={{ alignItems: "flex-start", flexWrap: "wrap", gap: 1.5 }}>
        <Select
          size="small"
          value={provider}
          onChange={(e) => pick(e.target.value as ImageBackend)}
          inputProps={{ "aria-label": "Image backend" }}
          sx={{ minWidth: 220 }}
        >
          <MenuItem value="off">Off</MenuItem>
          <MenuItem value="builtin">Built-in (this Mac)</MenuItem>
          <MenuItem value="openai">OpenAI-compatible server</MenuItem>
          <MenuItem value="drawthings">Draw Things</MenuItem>
          <MenuItem value="comfyui">ComfyUI</MenuItem>
        </Select>
        {provider !== "off" && !builtin && (
          <TextField
            size="small"
            label="Address"
            value={settings.url}
            onChange={(e) => update({ url: e.target.value })}
            sx={{ minWidth: 240 }}
          />
        )}
        {provider === "openai" && (
          <TextField
            size="small"
            label="Model"
            placeholder="sd-turbo"
            value={settings.model}
            onChange={(e) => update({ model: e.target.value })}
            sx={{ minWidth: 200 }}
          />
        )}
        {provider === "drawthings" && (
          <TextField
            size="small"
            type="number"
            label="Steps"
            helperText="0 uses Draw Things' own"
            value={settings.steps}
            onChange={(e) => update({ steps: Number(e.target.value) || 0 })}
            sx={{ width: 150 }}
          />
        )}
        {provider !== "off" && (
          <>
            <TextField
              size="small"
              type="number"
              label="Width"
              value={settings.width}
              onChange={(e) => update({ width: Number(e.target.value) || 1024 })}
              sx={{ width: 100 }}
            />
            <TextField
              size="small"
              type="number"
              label="Height"
              value={settings.height}
              onChange={(e) => update({ height: Number(e.target.value) || 1024 })}
              sx={{ width: 100 }}
            />
          </>
        )}
      </Stack>
      {provider === "openai" && (
        <>
          <TextField
            size="small"
            label="Edit model (optional)"
            placeholder="flux2-klein-edit-4b"
            value={settings.editModel}
            onChange={(e) => update({ editModel: e.target.value })}
            sx={{ mt: 1.5, mr: 1.5, minWidth: 220 }}
          />
          <TextField
            size="small"
            type="password"
            label="API key (optional)"
            value={settings.apiKey}
            onChange={(e) => update({ apiKey: e.target.value })}
            sx={{ mt: 1.5, minWidth: 260 }}
          />
          {/:11434\b/.test(settings.url) && (
            <Typography variant="body2" sx={{ mt: 1, maxWidth: 680, color: "var(--oh-orange, #c77700)" }}>
              That looks like Ollama. Ollama removed its experimental image generation in 0.32.6, so it can't make images here. Use
              Draw Things or ComfyUI instead.
            </Typography>
          )}
          <Typography variant="body2" color="text.secondary" sx={{ mt: 1, maxWidth: 680 }}>
            Any server with <Box component="code" sx={mono}>/v1/images/generations</Box>, such as LocalAI or stable-diffusion.cpp's
            sd-server. With an edit model, image_edit uses{" "}
            <Box component="code" sx={mono}>/v1/images/edits</Box> on the same server, as mlx-openai-server offers.
          </Typography>
        </>
      )}
      {builtin && (
        <ImageEngineSection
          settings={settings}
          update={update}
          onSaved={(saved) => {
            setSettings((s) => ({ ...saved, idleMinutes: dirty ? s.idleMinutes : saved.idleMinutes }));
            setSavedNote(null);
          }}
          onStatus={onEngineStatus}
          fixture={engineFixture}
          progressFixture={engineProgressFixture}
        />
      )}
      {provider === "drawthings" && (
        <Typography variant="body2" color="text.secondary" sx={{ mt: 1, maxWidth: 680 }}>
          In Draw Things, turn on the HTTP API server (Settings → API Server). It uses whatever model is loaded there, so pick an edit
          model such as Qwen-Image-Edit or FLUX Kontext when you want image_edit to follow instructions closely.
        </Typography>
      )}
      {provider === "comfyui" && (
        <Box sx={{ mt: 1.5 }}>
          <Typography variant="body2" color="text.secondary" sx={{ mb: 1, maxWidth: 680 }}>
            Paste workflows exported with Workflow → Export (API). Put{" "}
            <Box component="code" sx={mono}>{"{{prompt}}"}</Box>,{" "}
            <Box component="code" sx={mono}>{"{{negative}}"}</Box>,{" "}
            <Box component="code" sx={mono}>{"{{seed}}"}</Box>,{" "}
            <Box component="code" sx={mono}>{"{{width}}"}</Box> and{" "}
            <Box component="code" sx={mono}>{"{{height}}"}</Box> where those values go. The edit workflow also needs{" "}
            <Box component="code" sx={mono}>{"{{image}}"}</Box> in its LoadImage node, and can use{" "}
            <Box component="code" sx={mono}>{"{{strength}}"}</Box>.{" "}
            <Link href="https://docs.comfy.org" target="_blank" rel="noreferrer">
              ComfyUI docs
            </Link>
          </Typography>
          <Stack direction="row" sx={{ gap: 1.5, flexWrap: "wrap" }}>
            <TextField
              label="Generate workflow (API JSON)"
              multiline
              minRows={5}
              maxRows={12}
              value={settings.workflow}
              onChange={(e) => update({ workflow: e.target.value })}
              sx={{ flex: 1, minWidth: 280 }}
              slotProps={{ htmlInput: { style: mono, spellCheck: false } }}
            />
            <TextField
              label="Edit workflow (optional)"
              multiline
              minRows={5}
              maxRows={12}
              value={settings.editWorkflow}
              onChange={(e) => update({ editWorkflow: e.target.value })}
              sx={{ flex: 1, minWidth: 280 }}
              slotProps={{ htmlInput: { style: mono, spellCheck: false } }}
            />
          </Stack>
        </Box>
      )}
      {provider !== "off" && (
        <Box sx={{ mt: 2.5 }}>
          <Divider sx={{ mb: 2 }} />
          <FormControlLabel
            sx={{ alignItems: "flex-start" }}
            control={<Switch checked={settings.review} onChange={(e) => update({ review: e.target.checked })} />}
            label={
              <Box>
                <Typography variant="body2">Review each image with a vision model</Typography>
                <Typography variant="body2" color="text.secondary" sx={{ maxWidth: 620 }}>
                  After image_generate or image_edit, a model that can see answers PASS or REDO with fixes. The verdict goes back to the
                  agent, which can try again with a better prompt. Works even when the chat model can't see.
                </Typography>
              </Box>
            }
          />
          {settings.review && (
            <Stack direction="row" sx={{ gap: 1.5, flexWrap: "wrap", mt: 1.5, ml: 6 }}>
              <Select
                size="small"
                value={settings.reviewModel}
                displayEmpty
                onChange={(e) => update({ reviewModel: e.target.value })}
                inputProps={{ "aria-label": "Review model" }}
                sx={{ minWidth: 260 }}
              >
                <MenuItem value="">The chat's model</MenuItem>
                {settings.reviewModel && !models.some((m) => m.key === settings.reviewModel) && (
                  <MenuItem value={settings.reviewModel}>{settings.reviewModel}</MenuItem>
                )}
                {models.map((m) => (
                  <MenuItem key={m.key} value={m.key}>
                    {m.name}
                    <Box component="span" sx={{ ml: 1, color: "text.secondary", fontSize: 13 }}>
                      {m.backendName}
                    </Box>
                  </MenuItem>
                ))}
              </Select>
              <TextField
                size="small"
                type="number"
                label="Redos per turn"
                value={settings.reviewRetries}
                onChange={(e) => update({ reviewRetries: Math.max(0, Math.min(5, Number(e.target.value) || 0)) })}
                sx={{ width: 140 }}
              />
            </Stack>
          )}
        </Box>
      )}
      <Stack direction="row" sx={{ alignItems: "center", gap: 1.5, mt: 2 }}>
        <Button variant="contained" size="small" onClick={save} disabled={!dirty}>
          Save
        </Button>
        {provider !== "off" && (
          <Button size="small" onClick={runCheck} disabled={checking || (!builtin && !settings.url.trim())}>
            {checking ? "Checking…" : "Check"}
          </Button>
        )}
        <Typography variant="body2" color="text.secondary">
          {savedNote ??
            (provider === "off"
              ? ""
              : tools.length
                ? `Offers ${tools.join(" and ")}.`
                : builtin
                  ? "Offers image tools once setup finishes."
                  : "Fill in the fields above to offer image tools.")}
        </Typography>
      </Stack>
      {checkResult && (
        <Typography
          variant="body2"
          role="status"
          sx={{ mt: 1, maxWidth: 680, whiteSpace: "pre-wrap", color: checkResult.ok ? "var(--oh-green, #2e7d32)" : "error.main" }}
        >
          {checkResult.text}
        </Typography>
      )}
      {error && (
        <Typography color="error" variant="body2" sx={{ mt: 1 }}>
          {error}
        </Typography>
      )}
    </Box>
  );
}
