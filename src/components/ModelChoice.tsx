import { useEffect, useState, type ReactNode } from "react";
import { Box, Button, LinearProgress, MenuItem, Radio, Select, Typography } from "@mui/material";
import { api, modelFitTitle, modelName, type ModelEntry, type ModelTests, type Profile, type TestedModel } from "../api";
import { kitFor, roughly, scoreLine, standing, untested, useModelTest } from "../ui/modelTests";
import { formatGB } from "../ui/recommend";
import { placeLabel } from "../ui/place";
import { shortPrice, testCost } from "../ui/cloudPrice";
import { dollars } from "../ui/dollars";
import { useMoreModels } from "./MoreModels";

interface Props {
  who: Profile;
  models: ModelEntry[];
  onPick: (model: string | null) => void;
  onKit: (kit: string) => void;
  onFindModel?: () => void;
  /** For previews: results to show instead of asking the app. */
  fixture?: ModelTests;
}

/** Untested models listed before "Show all". */
const FEW = 3;
/** Tries at each job once a model is worth a closer look. */
const THOROUGH = 3;

const quiet = { fontSize: 13, lineHeight: 1.4, color: "var(--oh-label-2)", fontVariantNumeric: "tabular-nums" };

function Group({ children }: { children: ReactNode }) {
  return <Typography sx={{ ...quiet, fontWeight: 600, mt: 1.5, mb: 0.25 }}>{children}</Typography>;
}

function details(m: ModelEntry | undefined, more: (string | false | null | undefined)[] = []): string {
  return [...more, m && m.size > 0 && formatGB(m.size)].filter(Boolean).join(", ");
}

/** The model an assistant uses, with how each one here did on work like it. */
export function ModelChoice({ who, models, onPick, onKit, onFindModel, fixture }: Props) {
  const { running } = useModelTest();
  const more = useMoreModels();
  const [tests, setTests] = useState<ModelTests | null>(fixture ?? null);
  const [all, setAll] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const testing = running && `${running.model} ${running.kit}`;

  // Again when a test ends, for its result.
  useEffect(() => {
    if (fixture || testing) return;
    let live = true;
    api
      .modelTests()
      .then((t) => live && setTests(t))
      .catch((e) => live && setError(String(e)));
    return () => {
      live = false;
    };
  }, [fixture, testing]);

  const kit = kitFor(who);
  const info = tests?.kits.find((k) => k.id === kit);
  const here = (tests?.tested ?? []).filter((t) => t.kit === kit && models.some((m) => m.key === t.model));
  // Before the results are in, nobody knows which ones are untested.
  const rest = tests || error ? untested(models, here, who.useTools) : [];
  const shown = all ? rest : rest.filter((m, i) => i < FEW || m.key === who.model || (running?.kit === kit && running.model === m.key));

  const test = (model: string, repeats: number) => {
    setError(null);
    api.startModelTest(model, kit, repeats).catch((e) => setError(String(e)));
  };

  const row = (model: string | null, title: string, note: string, extra?: { badge?: string | null; action?: ReactNode; more?: string | null }) => {
    const on = (who.model || null) === model;
    const going = model && running?.model === model && running.kit === kit ? running : null;
    return (
      <Box key={model ?? "mine"} sx={{ display: "flex", alignItems: "center", gap: 1, py: 0.625, borderTop: "0.5px solid var(--oh-separator)" }}>
        <Box component="label" sx={{ display: "flex", alignItems: "center", gap: 0.5, flex: 1, minWidth: 0, cursor: "pointer" }}>
          <Radio size="small" name="assistant-model" checked={on} onChange={() => onPick(model)} sx={{ p: 0.75, ml: -0.75 }} />
          <Box sx={{ minWidth: 0, flex: 1 }}>
            <Box sx={{ display: "flex", alignItems: "baseline", gap: 1 }}>
              <Typography noWrap title={title} sx={{ fontSize: 15, lineHeight: 1.35 }}>
                {title}
              </Typography>
              {extra?.badge && (
                <Typography component="span" sx={{ fontSize: 13, fontWeight: 600, flexShrink: 0, color: extra.badge === "Best here" ? "var(--oh-accent)" : "var(--oh-label-2)" }}>
                  {extra.badge}
                </Typography>
              )}
            </Box>
            {going ? (
              <>
                <LinearProgress
                  variant={going.done ? "determinate" : "indeterminate"}
                  value={going.total ? (going.done / going.total) * 100 : undefined}
                  aria-label={`Testing ${title}`}
                  sx={{ height: 4, borderRadius: 2, my: 0.625 }}
                />
                <Typography sx={quiet}>
                  {[going.job ?? "Getting ready", going.total > 0 && `${going.done} of ${going.total} done`, going.secondsLeft !== null && `${roughly(going.secondsLeft)} left`].filter(Boolean).join(", ")}
                </Typography>
              </>
            ) : (
              note && <Typography sx={quiet}>{note}</Typography>
            )}
            {on && !going && extra?.more && <Typography sx={{ ...quiet, mt: 0.25 }}>{extra.more}</Typography>}
          </Box>
        </Box>
        {going ? (
          <Button size="small" disabled={going.stopping} onClick={() => void api.stopModelTest()} aria-label={`Stop testing ${title}`}>
            {going.stopping ? "Stopping" : "Stop"}
          </Button>
        ) : (
          extra?.action
        )}
      </Box>
    );
  };

  const button = (label: string, model: string, repeats: number) => {
    const chosen = models.find((m) => m.key === model);
    const cost = chosen && info && testCost(chosen, kit, info.jobs, repeats);
    return (
    <Button size="small" disabled={!!running || !info} onClick={() => test(model, repeats)} aria-label={`${label}: ${modelName(model)}${cost ? `, ${cost}` : ""}`} sx={{ flexShrink: 0 }}>
        {cost ? `${label}, ${cost}` : label}
      </Button>
    );
  };

  const testedAction = (t: TestedModel) => {
    if (t.outdated) return button("Test again", t.model, 1);
    if (!t.finished) return button("Carry on", t.model, Math.max(1, t.rounds));
    // Once each is quick and rough. Going round again tells luck from skill.
    return t.rounds < THOROUGH && !t.stoppedEarly ? button("Test more", t.model, THOROUGH) : null;
  };

  const testedNote = (t: TestedModel) => {
    const facts = details(models.find((m) => m.key === t.model), [t.tokensPerSecond !== null && `${Math.round(t.tokensPerSecond)} tokens a second`]);
    const score = t.finished ? scoreLine(t) : `Stopped after ${t.jobs} of ${info?.jobs ?? t.jobs} jobs, passed ${t.always}`;
    return `${t.outdated ? "From an older version. " : ""}${score}${facts && `. ${facts}`}`;
  };

  // The person should know before saving that this one isn't free.
  const paid = (m: ModelEntry | undefined) =>
    m?.price && more ? `Every message to ${who.name.trim() || "this assistant"} is paid for, up to your ${dollars(more.limit)} a month. Prices are for a million tokens.` : null;

  const gone = who.model && !models.some((m) => m.key === who.model) ? who.model : null;

  return (
    <Box role="radiogroup" aria-label="Model">
      {row(null, "Whichever I'm using", "No wait while your Mac swaps models")}
      {gone && row(gone, modelName(gone), "Not available now")}

      {models.length > 0 && tests && (
        <Box sx={{ display: "flex", alignItems: "center", flexWrap: "wrap", columnGap: 1, mt: 1.5 }}>
          <Typography component="label" id="kit-label" sx={{ fontSize: 14 }}>
            Test models on
          </Typography>
          <Select
            size="small"
            variant="standard"
            labelId="kit-label"
            value={kit}
            onChange={(e) => onKit(e.target.value)}
            sx={{ fontSize: 14, fontWeight: 600 }}
          >
            {tests.kits.map((k) => (
              <MenuItem key={k.id} value={k.id}>
                {k.title}
              </MenuItem>
            ))}
          </Select>
          {info && <Typography sx={{ ...quiet, width: "100%", mt: 0.5 }}>{info.summary}</Typography>}
        </Box>
      )}

      {here.length > 0 && <Group>Tested on this Mac</Group>}
      {here.map((t) =>
        row(t.model, modelName(t.model), testedNote(t), {
          badge: standing(t, here),
          action: testedAction(t),
          more: [paid(models.find((m) => m.key === t.model)), t.missed.length > 0 && `Didn't manage: ${t.missed.join("; ")}.`].filter(Boolean).join(" "),
        }),
      )}

      {shown.length > 0 && <Group>Not tested yet</Group>}
      {shown.map((m) =>
        row(m.key, m.name, details(m, [m.backendName, placeLabel(m), shortPrice(m), who.useTools && m.capabilities?.tools === false && "can't use tools", m.fit !== "fits" && modelFitTitle(m.fit)?.toLowerCase()]), {
          action: button("Test", m.key, 1),
          more: paid(m),
        }),
      )}
      {(shown.length < rest.length || onFindModel || more) && (
        <Box sx={{ display: "flex", flexWrap: "wrap", gap: 1, ml: -0.75, mt: 0.5 }}>
          {shown.length < rest.length && (
            <Button size="small" onClick={() => setAll(true)}>
              Show all {rest.length}
            </Button>
          )}
          {more && (
            <Button size="small" onClick={() => more.open(onPick)}>
              {more.label}
            </Button>
          )}
          {onFindModel && (
            <Button size="small" onClick={onFindModel}>
              Find another model
            </Button>
          )}
        </Box>
      )}
      {info && models.length > 0 && (
        <Typography sx={{ ...quiet, mt: 0.75 }}>
          A test gives the model {info.jobs} jobs of this kind, in folders of their own, and checks each result. It says nothing about voice: for that, talk to {who.name.trim() || "your assistant"} on the right. Chats are slower while it runs.
        </Typography>
      )}
      {error && (
        <Typography role="alert" sx={{ mt: 1, fontSize: 14, color: "var(--oh-red)" }}>
          {error}
        </Typography>
      )}
    </Box>
  );
}
