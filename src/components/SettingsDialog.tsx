import type { DataFlow } from "../backup/types";
import { useEffect, useState } from "react";
import TuneIcon from "@mui/icons-material/TuneRounded";
import { GeneralSection } from "./GeneralSection";
import {
  Box,
  Button,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  FormControlLabel,
  MenuItem,
  Select,
  Stack,
  Switch,
  Table,
  TextField,
  TableBody,
  TableCell,
  TableHead,
  TableRow,
  Tooltip,
  Typography,
} from "@mui/material";
import DnsIcon from "@mui/icons-material/DnsOutlined";
import BuildIcon from "@mui/icons-material/HandymanOutlined";
import ExtensionIcon from "@mui/icons-material/ExtensionOutlined";
import CableIcon from "@mui/icons-material/CableOutlined";
import HookIcon from "@mui/icons-material/WebhookOutlined";
import { api, type BackendConfig, type IndexStatus, type Permission, type PriceTable, type RuntimeSettings, type ToolSetting } from "../api";
import { rovingIndex } from "../ui/keys";
import { ReleaseSourcesSection } from "../discover/ReleaseSourcesSection";
import { CloudSection } from "./CloudSection";
import { BackendsSection } from "./BackendsSection";
import { LlamaEngineSection } from "./LlamaEngineSection";
import { ModelsLocationSection } from "./ModelsLocationSection";
import { CommandRulesSection } from "./CommandRulesSection";
import { GitSection } from "./GitSection";
import { PhoneSection } from "./PhoneSection";
import { ComputerUseSection } from "./ComputerUseSection";
import { HooksSection } from "./HooksSection";
import { MemorySection } from "./MemorySection";
import PhoneTabIcon from "@mui/icons-material/PhoneIphoneRounded";
import MemoryTabIcon from "@mui/icons-material/PsychologyOutlined";
import { SubagentsSection } from "./SubagentsSection";
import { SkillsSection } from "./SkillsSection";
import { WebSearchSection } from "./WebSearchSection";
import ImageIcon from "@mui/icons-material/ImageOutlined";
import SleepTabIcon from "@mui/icons-material/BedtimeOutlined";
import { SleepSection } from "./SleepSection";
import { ImageGenSection } from "./ImageGenSection";
import { ScratchSection } from "./ScratchSection";
import { HandoffSection } from "./HandoffSection";
import { StepLimitSection } from "./StepLimitSection";
import { FoldersSection } from "./FoldersSection";
import { McpServersSection } from "./McpServersSection";
import { PluginsSection } from "./PluginsSection";
import type { CliStatus } from "../cli/status";

interface Props {
  open: boolean;
  onClose: (changed: boolean) => void;
  workspace: string | null;
  /** The page to open on. General when left out. */
  initialTab?: SettingsTab;
  onCliInstalled?: (status: CliStatus) => void;
  onShowWelcome?: () => void;
  onImport?: () => void;
  onData?: (flow: DataFlow) => void;
  /** Opens the list of every model on this Mac. */
  onManageModels?: () => void;
  onModelsChanged?: () => void;
}

const VRAM_PRESETS = ["auto", "8", "12", "16", "24", "32", "48", "64"] as const;
const KEEP_ALIVE = [
  { value: "5m", label: "5 minutes" },
  { value: "10m", label: "10 minutes" },
  { value: "15m", label: "15 minutes" },
  { value: "30m", label: "30 minutes" },
  { value: "1h", label: "1 hour" },
  { value: "-1", label: "Keep loaded" },
] as const;

const tabs = [
  { id: "general", label: "General", Icon: TuneIcon },
  { id: "memory", label: "Memory", Icon: MemoryTabIcon },
  { id: "models", label: "Models", Icon: DnsIcon },
  { id: "tools", label: "Agent & Tools", Icon: BuildIcon },
  { id: "mcp", label: "Servers", name: "Servers & Search", Icon: CableIcon },
  { id: "plugins", label: "Plugins", Icon: ExtensionIcon },
  { id: "images", label: "Images", Icon: ImageIcon },
  { id: "sleep", label: "Sleep", Icon: SleepTabIcon },
  { id: "phone", label: "Phone", Icon: PhoneTabIcon },
  { id: "advanced", label: "Advanced", Icon: HookIcon },
] as const;

export type SettingsTab = (typeof tabs)[number]["id"];

/** A heading for one of several sections on a settings page. */
function SectionHeading({ id, children, first }: { id: string; children: string; first?: boolean }) {
  const rule = first ? {} : { mt: 4, pt: 2.5, borderTop: "0.5px solid var(--oh-separator)" };
  return (
    <Typography id={id} component="h3" sx={{ fontSize: 17, fontWeight: 700, mb: 1, ...rule }}>
      {children}
    </Typography>
  );
}

export function SettingsDialog({ open, onClose, workspace, initialTab, onCliInstalled, onShowWelcome, onImport, onData, onManageModels, onModelsChanged }: Props) {
  const [backends, setBackends] = useState<BackendConfig[]>([]);
  const [saveError, setSaveError] = useState<string | null>(null);
  const [tools, setTools] = useState<ToolSetting[]>([]);
  const [tab, setTab] = useState<SettingsTab>(initialTab ?? "general");
  useEffect(() => {
    if (open && initialTab) setTab(initialTab);
  }, [open, initialTab]);
  const [powerWatts, setPowerWatts] = useState("");
  const [usdPerKwh, setUsdPerKwh] = useState("0.16");
  const [prices, setPrices] = useState<PriceTable | null>(null);
  const [powerDetail, setPowerDetail] = useState("");
  const [powerSource, setPowerSource] = useState("estimated");
  const [effectiveWatts, setEffectiveWatts] = useState<number | null>(null);
  const [pricesCustom, setPricesCustom] = useState(false);
  const [sampling, setSampling] = useState(false);
  const [costReady, setCostReady] = useState(false);
  const [vramBudget, setVramBudget] = useState("auto");
  const [keepAlive, setKeepAlive] = useState("15m");
  const [detectedGb, setDetectedGb] = useState<number | null>(null);
  const [embeddingModel, setEmbeddingModel] = useState("");
  const [embeddingChoices, setEmbeddingChoices] = useState<string[]>([]);
  const [shellSandbox, setShellSandbox] = useState(false);
  const [shellNote, setShellNote] = useState("");
  const [tokenLens, setTokenLens] = useState(true);
  const [indexStatus, setIndexStatus] = useState<IndexStatus | null>(null);
  const [indexing, setIndexing] = useState(false);

  useEffect(() => {
    if (!open) return;
    api.listBackends().then(setBackends);
    setSaveError(null);
    api.listToolSettings().then(setTools);
    api
      .getRuntimeSettings()
      .then((settings) => {
        setVramBudget(settings.vramBudget);
        setKeepAlive(settings.keepAlive);
        setDetectedGb(settings.detectedVramGb);
        setEmbeddingModel(settings.embeddingModel);
        setShellSandbox(settings.shellSandbox);
        setShellNote(settings.shellSandboxNote);
        setTokenLens(settings.tokenLens);
        applyCost(settings);
      })
      .catch(() => {});
    api.listEmbeddingModels().then(setEmbeddingChoices).catch(() => setEmbeddingChoices([]));
    if (workspace) {
      api.indexStatus(workspace).then(setIndexStatus).catch(() => setIndexStatus(null));
    } else {
      setIndexStatus(null);
    }
  }, [open, workspace]);

  const reloadTools = () => {
    api.listToolSettings().then(setTools);
  };

  const changePermission = async (name: string, permission: Permission) => {
    await api.setToolPermission(name, permission);
    setTools((ts) => ts.map((t) => (t.name === name ? { ...t, permission } : t)));
  };

  const budgetChoice = (VRAM_PRESETS as readonly string[]).includes(vramBudget) ? vramBudget : "custom";
  const embeddingOptions = embeddingModel && !embeddingChoices.includes(embeddingModel)
    ? [embeddingModel, ...embeddingChoices]
    : embeddingChoices;

  const indexNow = async () => {
    if (!workspace) {
      setSaveError("Choose a workspace folder before indexing.");
      return;
    }
    setIndexing(true);
    setSaveError(null);
    try {
      await api.saveBackends(backends);
      await api.setRuntimeSettings(vramBudget.trim(), keepAlive, embeddingModel.trim(), shellSandbox, tokenLens);
      setIndexStatus(await api.indexWorkspace(workspace));
    } catch (e) {
      setSaveError(String(e));
    } finally {
      setIndexing(false);
    }
  };

  const applyCost = (settings: RuntimeSettings) => {
    setPowerWatts(settings.powerWatts ?? "");
    setUsdPerKwh(String(settings.usdPerKwh ?? 0.16));
    setPrices(settings.prices ?? null);
    setPowerDetail(settings.powerDetail ?? "");
    setPowerSource(settings.powerSource ?? "estimated");
    setEffectiveWatts(settings.powerWattsEffective ?? null);
    setPricesCustom(Boolean(settings.pricesCustom));
    setCostReady(Boolean(settings.prices));
  };

  const save = async () => {
    try {
      await api.saveBackends(backends);
      await api.setRuntimeSettings(vramBudget.trim(), keepAlive, embeddingModel.trim(), shellSandbox, tokenLens);
      if (costReady && prices) {
        await api.setCostSettings(powerWatts.trim(), usdPerKwh.trim(), JSON.stringify(prices));
      }
      onClose(true);
    } catch (e) {
      setSaveError(String(e));
    }
  };

  const samplePower = async () => {
    setSampling(true);
    setSaveError(null);
    try {
      applyCost(await api.refreshPowerReading());
    } catch (e) {
      setSaveError(String(e));
    } finally {
      setSampling(false);
    }
  };

  const resetCost = async () => {
    setSaveError(null);
    try {
      applyCost(await api.setCostSettings("", "0.16", ""));
    } catch (e) {
      setSaveError(String(e));
    }
  };

  return (
    <Dialog open={open} onClose={() => onClose(false)} maxWidth="md" fullWidth>
      <DialogTitle sx={{ textAlign: "center", pb: 0.5 }}>Settings</DialogTitle>
      <Box
        role="tablist"
        aria-label="Settings"
        onKeyDown={(event) => {
          const index = tabs.findIndex((item) => item.id === tab);
          const next = rovingIndex(index, tabs.length, event.key);
          if (next == null) return;
          event.preventDefault();
          setTab(tabs[next].id);
        }}
        sx={{
          display: "flex",
          justifyContent: "center",
          flexWrap: "wrap",
          gap: 0.75,
          px: 2,
          pb: 1.5,
          borderBottom: "0.5px solid var(--oh-separator)",
        }}
      >
        {tabs.map((item) => {
          const accessible = "name" in item ? item.name : item.label;
          const button = (
            <Box
              key={item.id}
              component="button"
              type="button"
              role="tab"
              aria-label={accessible}
              aria-selected={tab === item.id}
              tabIndex={tab === item.id ? 0 : -1}
              onClick={() => setTab(item.id)}
              sx={{
                all: "unset",
                display: "flex",
                flexDirection: "column",
                alignItems: "center",
                gap: 0.25,
                minWidth: 76,
                px: 0.75,
                py: 0.85,
                borderRadius: "10px",
                fontSize: 13,
                whiteSpace: "nowrap",
                color: tab === item.id ? "var(--oh-accent)" : "var(--oh-label-2)",
                bgcolor: tab === item.id ? "var(--oh-fill)" : "transparent",
                "&:hover": { bgcolor: "var(--oh-fill)" },
                "&:focus-visible": { outline: "3px solid var(--oh-accent-ring)" },
              }}
            >
              <item.Icon sx={{ fontSize: 20 }} />
              {item.label}
            </Box>
          );
          return accessible === item.label ? (
            button
          ) : (
            <Tooltip key={item.id} title={accessible}>
              {button}
            </Tooltip>
          );
        })}
      </Box>
      <DialogContent sx={{ minHeight: 360, pt: "16px !important" }}>
        {tab === "general" && <GeneralSection onCliInstalled={onCliInstalled} onShowWelcome={onShowWelcome} onImport={onImport} onData={onData} />}
        {tab === "memory" && <MemorySection />}
        {tab === "models" && (
          <>
            <Typography variant="body2" color="text.secondary" sx={{ mb: 1.5 }}>
              Ollama compares each model's size with this budget, and keeps the model loaded between steps of a run so
              it does not reload when the fast and heavy models trade off.
            </Typography>
            <Stack direction={{ xs: "column", sm: "row" }} spacing={1.5} sx={{ mb: 1 }}>
              <TextField
                select
                size="small"
                label="VRAM budget"
                value={budgetChoice}
                onChange={(e) => {
                  const next = e.target.value;
                  if (next === "custom") {
                    setVramBudget(detectedGb ? String(Math.round(detectedGb)) : "16");
                  } else {
                    setVramBudget(next);
                  }
                }}
                sx={{ flex: 1 }}
              >
                <MenuItem value="auto">
                  Auto{detectedGb ? ` (${detectedGb} GB detected)` : ""}
                </MenuItem>
                {VRAM_PRESETS.filter((preset) => preset !== "auto").map((preset) => (
                  <MenuItem key={preset} value={preset}>
                    {preset} GB
                  </MenuItem>
                ))}
                <MenuItem value="custom">Custom</MenuItem>
              </TextField>
              <TextField
                select
                size="small"
                label="Keep models loaded"
                value={KEEP_ALIVE.some((option) => option.value === keepAlive) ? keepAlive : "15m"}
                onChange={(e) => setKeepAlive(e.target.value)}
                sx={{ flex: 1 }}
              >
                {KEEP_ALIVE.map((option) => (
                  <MenuItem key={option.value} value={option.value}>
                    {option.label}
                  </MenuItem>
                ))}
              </TextField>
            </Stack>
            <FormControlLabel
              sx={{ mt: 1, alignItems: "flex-start" }}
              control={<Switch checked={tokenLens} onChange={(event) => setTokenLens(event.target.checked)} />}
              label={
                <Box>
                  <Typography variant="body2">Token lens</Typography>
                  <Typography variant="caption" color="text.secondary">
                    Ask the model server for the probability of each token. Ollama sends these from version 0.12.11.
                    A server that does not support them still answers, and the reply explains why the lens is empty.
                    Only the first 512 tokens of a reply are stored.
                  </Typography>
                </Box>
              }
            />
            {budgetChoice === "custom" && (
              <TextField
                size="small"
                type="number"
                label="VRAM budget (GB)"
                value={vramBudget}
                onChange={(e) => setVramBudget(e.target.value)}
                slotProps={{ htmlInput: { min: 0.5, max: 512, step: 0.5 } }}
                sx={{ mb: 1, maxWidth: 220 }}
              />
            )}
            <Typography variant="body2" color="text.secondary" sx={{ mb: 2 }}>
              {vramBudget === "auto"
                ? detectedGb
                  ? `Auto is using about ${detectedGb} GB. A model near or over that may spill layers to CPU.`
                  : "Auto couldn't see a GPU. Pick a budget to show whether a model fits."
                : "Fits, tight, and may spill show on Ollama models in the picker. Other servers are unchanged."}
            </Typography>
            {embeddingOptions.length > 0 ? (
              <TextField
                select
                size="small"
                label="Embedding model"
                value={embeddingOptions.includes(embeddingModel) ? embeddingModel : ""}
                onChange={(e) => setEmbeddingModel(e.target.value)}
                helperText="Used by search_code. Auto uses the only embedding model Ollama has installed."
                sx={{ mb: 1.5, maxWidth: 420 }}
              >
                <MenuItem value="">Auto</MenuItem>
                {embeddingOptions.map((name) => (
                  <MenuItem key={name} value={name}>
                    {name}
                  </MenuItem>
                ))}
              </TextField>
            ) : (
              <TextField
                size="small"
                label="Embedding model"
                placeholder="nomic-embed-text"
                value={embeddingModel}
                onChange={(e) => setEmbeddingModel(e.target.value)}
                helperText="Used by search_code. Ollama didn't report an embedding model, so type one such as nomic-embed-text."
                sx={{ mb: 1.5, maxWidth: 420 }}
              />
            )}
            <Stack direction="row" spacing={1} sx={{ alignItems: "center", mb: 2 }}>
              <Button variant="outlined" size="small" onClick={indexNow} disabled={indexing || !workspace}>
                {indexing ? "Indexing…" : "Index workspace"}
              </Button>
              <Typography variant="body2" color="text.secondary">
                {!workspace
                  ? "Choose a workspace folder to index it."
                  : indexStatus && indexStatus.fileCount > 0
                    ? `${indexStatus.fileCount} files, ${indexStatus.chunkCount} chunks${
                        indexStatus.indexedModel ? ` · ${indexStatus.indexedModel}` : ""
                      }${indexStatus.truncated ? " (truncated)" : ""}`
                    : "Not indexed yet."}
              </Typography>
            </Stack>
            <ModelsLocationSection onModelsChanged={onModelsChanged} />
            <LlamaEngineSection onManage={onManageModels} onModelsChanged={onModelsChanged} />
            <BackendsSection backends={backends} onChange={setBackends} />
            <Box sx={{ mt: 3 }}>
              <CloudSection onChange={onModelsChanged} />
            </Box>
            <ReleaseSourcesSection />
            {saveError && (
              <Typography color="error" variant="body2" sx={{ mt: 1 }}>
                {saveError}
              </Typography>
            )}
          </>
        )}
        {tab === "tools" && (
          <>
            <Typography variant="body2" color="text.secondary" sx={{ mb: 1.5 }}>
              Allow runs a tool without asking, Ask pauses for your approval each time, and Deny blocks it. Changes save
              immediately.
            </Typography>
            <StepLimitSection />
            <HandoffSection />
            <FormControlLabel
              sx={{ mb: 0.5, alignItems: "flex-start" }}
              control={
                <Switch
                  checked={shellSandbox}
                  onChange={async (e) => {
                    const next = e.target.checked;
                    setShellSandbox(next);
                    try {
                      const settings = await api.setShellSandbox(next);
                      setShellNote(settings.shellSandboxNote);
                      reloadTools();
                    } catch (err) {
                      setSaveError(String(err));
                    }
                  }}
                />
              }
              label={
                <Box>
                  <Typography variant="body2">Sandbox shell commands</Typography>
                  <Typography variant="body2" color="text.secondary">
                    {shellNote ||
                      "On macOS, Seatbelt lets a command read the system and write only inside the workspace, /tmp, and /dev/null."}
                  </Typography>
                </Box>
              }
            />
            <Table size="small">
              <TableHead>
                <TableRow>
                  <TableCell>Tool</TableCell>
                  <TableCell>Source</TableCell>
                  <TableCell>What it can do</TableCell>
                  <TableCell width={140}>Permission</TableCell>
                </TableRow>
              </TableHead>
              <TableBody>
                {tools.map((t) => (
                  <TableRow key={t.name}>
                    <TableCell sx={{ fontFamily: "ui-monospace, Menlo, monospace" }}>{t.name}</TableCell>
                    <TableCell>{t.source}</TableCell>
                    <TableCell>{t.risk}</TableCell>
                    <TableCell>
                      <Select
                        size="small"
                        fullWidth
                        value={t.permission}
                        onChange={(e) => changePermission(t.name, e.target.value as Permission)}
                        aria-label={`Permission for ${t.name}`}
                      >
                        <MenuItem value="allow">Allow</MenuItem>
                        <MenuItem value="ask">Ask</MenuItem>
                        <MenuItem value="deny">Deny</MenuItem>
                      </Select>
                    </TableCell>
                  </TableRow>
                ))}
              </TableBody>
            </Table>
            <CommandRulesSection />
            <SectionHeading id="settings-git">Git</SectionHeading>
            <GitSection />
            <SectionHeading id="settings-computer">Computer use</SectionHeading>
            <ComputerUseSection />
            <ScratchSection />
            <FoldersSection />
            <SectionHeading id="settings-skills">Skills</SectionHeading>
            <SkillsSection workspace={workspace} />
            <SectionHeading id="settings-subagents">Subagents</SectionHeading>
            <SubagentsSection toolNames={tools.length ? tools.map((t) => t.name).filter((name) => name !== "delegate" && name !== "load_skill") : undefined} />
          </>
        )}
        {tab === "mcp" && (
          <>
            <Typography component="h2" sx={{ fontSize: 17, fontWeight: 700, mb: 0.75 }}>
              Servers & Search
            </Typography>
            <Typography variant="body2" color="text.secondary" sx={{ mb: 1.5 }}>
              MCP servers and web search. Calendar, Reminders and other apps are on Connect apps.
            </Typography>
            <McpServersSection onToolsChanged={reloadTools} />
            <SectionHeading id="settings-web">Web search</SectionHeading>
            <WebSearchSection onSaved={reloadTools} />
          </>
        )}
        {tab === "plugins" && <PluginsSection onToolsChanged={reloadTools} onOpenTab={(t) => setTab(t)} />}
        {tab === "images" && <ImageGenSection />}
        {tab === "sleep" && <SleepSection />}
        {tab === "phone" && <PhoneSection />}
        {tab === "advanced" && (
          <>
            <SectionHeading id="settings-hooks" first>
              Hooks
            </SectionHeading>
            <HooksSection workspace={workspace} />
            <SectionHeading id="settings-cost">Cost and energy</SectionHeading>
          </>
        )}
        {tab === "advanced" && (
          <Stack spacing={2} sx={{ pt: 2 }}>
            <Typography sx={{ fontSize: 16, lineHeight: 1.5, maxWidth: 640 }}>
              Energy is duration times a wattage. The wattage is a powermetrics sample when that tool can run without administrator rights, otherwise a per-chip default you can replace. Hosted prices are a local table. Nothing here is fetched.
            </Typography>
            <TextField
              label="Watts for this machine"
              value={powerWatts}
              placeholder={effectiveWatts == null ? "Automatic" : `Automatic, about ${effectiveWatts}`}
              onChange={(event) => setPowerWatts(event.target.value)}
              helperText="Leave this empty to use the automatic choice. A number you type is always an estimate."
              fullWidth
            />
            <TextField
              label="Electricity, $ per kWh"
              value={usdPerKwh}
              onChange={(event) => setUsdPerKwh(event.target.value)}
              fullWidth
            />
            <Typography sx={{ fontSize: 15, color: "var(--oh-label-2)", lineHeight: 1.45 }}>
              {powerSource === "measured" ? "Measured" : "Estimated"}
              {effectiveWatts != null ? ` · ${effectiveWatts} W` : ""}. {powerDetail}
            </Typography>
            <Stack direction="row" spacing={1}>
              <Button variant="outlined" onClick={() => void samplePower()} disabled={sampling}>
                {sampling ? "Sampling…" : "Sample this Mac"}
              </Button>
              <Button variant="text" onClick={() => void resetCost()}>
                Use the built-in tables
              </Button>
            </Stack>
            <Typography sx={{ fontSize: 15, fontWeight: 650 }}>
              Hosted prices {prices ? `as of ${prices.asOf}` : ""}
              {pricesCustom ? " · your edits" : " · built in"}
            </Typography>
            {prices && (
              <Table size="small">
                <TableHead>
                  <TableRow>
                    <TableCell>Model</TableCell>
                    <TableCell>Input / million</TableCell>
                    <TableCell>Output / million</TableCell>
                  </TableRow>
                </TableHead>
                <TableBody>
                  {prices.models.map((row) => (
                    <TableRow key={row.id}>
                      <TableCell>
                        {row.name}
                        <Typography sx={{ fontSize: 12, color: "var(--oh-label-2)" }}>{row.asOf}</Typography>
                      </TableCell>
                      <TableCell>
                        <TextField
                          size="small"
                          type="number"
                          value={row.inputPerMillionUsd}
                          aria-label={`${row.name} input price`}
                          onChange={(event) => {
                            const value = Number(event.target.value);
                            setPrices({
                              ...prices,
                              models: prices.models.map((item) =>
                                item.id === row.id ? { ...item, inputPerMillionUsd: value } : item,
                              ),
                            });
                          }}
                        />
                      </TableCell>
                      <TableCell>
                        <TextField
                          size="small"
                          type="number"
                          value={row.outputPerMillionUsd}
                          aria-label={`${row.name} output price`}
                          onChange={(event) => {
                            const value = Number(event.target.value);
                            setPrices({
                              ...prices,
                              models: prices.models.map((item) =>
                                item.id === row.id ? { ...item, outputPerMillionUsd: value } : item,
                              ),
                            });
                          }}
                        />
                      </TableCell>
                    </TableRow>
                  ))}
                </TableBody>
              </Table>
            )}
            {prices && (
              <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)", lineHeight: 1.45 }}>{prices.note}</Typography>
            )}
          </Stack>
        )}
      </DialogContent>
      <DialogActions>
        <Button variant="outlined" onClick={() => onClose(false)}>
          Cancel
        </Button>
        <Button variant="contained" onClick={save}>
          Save
        </Button>
      </DialogActions>
    </Dialog>
  );
}
