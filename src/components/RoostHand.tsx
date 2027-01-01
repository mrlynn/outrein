import { useEffect, useState } from "react";
import { Box, Button, Dialog, DialogActions, DialogContent, DialogTitle, Typography } from "@mui/material";
import { api, type RoostCard, type RoostCloud } from "../api";
import { cssVar, radius, typeScale } from "../design/tokens";
import { CLOUD, GROK_ALWAYS, handLink, handText } from "../ui/roostHand";
import { ErrorState, SectionHeader } from "./design";
import { RoostToken } from "./RoostToken";

const NOTE = { fontSize: typeScale.small, lineHeight: 1.45, color: cssVar.label2 } as const;
const plain = (e: unknown) => String(e).replace(/^Error: /, "");

/** Shows every word that leaves the Mac and where it goes, and hands it over only after a yes. */
export function RoostHand({ card, to, fixture, onLink, onHanded, onClose }: { card: RoostCard; to: RoostCloud; fixture?: boolean; onLink: (url: string) => void; onHanded: () => void; onClose: () => void }) {
  // The words stay as they were shown, also when the card changes meanwhile.
  const [text] = useState(() => handText(card, to));
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const { name, company, how, page } = CLOUD[to];
  const hand = async () => {
    if (fixture) return;
    setBusy(true);
    setError(null);
    try {
      await navigator.clipboard.writeText(text).catch(() => Promise.reject(new Error("Couldn't copy the words, so nothing was handed over.")));
      await api.roostHand(card.id, to);
    } catch (e) {
      setError(plain(e));
      setBusy(false);
      return;
    }
    const url = handLink(card, to, text);
    if (url) onLink(url);
    onHanded();
  };
  return (
    <Dialog open onClose={() => !busy && onClose()} maxWidth="sm" fullWidth aria-labelledby="hand-title">
      <DialogTitle id="hand-title" sx={{ fontSize: typeScale.title2, fontWeight: 600, pb: 1.25 }}>
        Hand it to {name}?
      </DialogTitle>
      <DialogContent sx={{ display: "flex", flexDirection: "column", gap: 2 }}>
        {error && <ErrorState>{error}</ErrorState>}
        <Box component="ul" sx={{ m: 0, pl: 2.5, fontSize: typeScale.body, lineHeight: 1.5, "& li + li": { mt: 0.5 } }}>
          <li>The words below leave your Mac and go to {company}. Nothing else does.</li>
          <li>It works in its own cloud on {card.repo}, with the access you gave it there. Everyone who can see that repository can see the work.</li>
          <li>{how}</li>
          <li>Roost can't stop it or answer it. You do that in its own app.</li>
        </Box>
        <Box>
          <Typography sx={{ ...NOTE, mb: 0.5 }}>What it is told</Typography>
          <Box tabIndex={0} role="region" aria-label="What it is told" sx={{ maxHeight: 260, overflowY: "auto", p: 1.5, borderRadius: `${radius.md}px`, bgcolor: cssVar.fill, fontSize: typeScale.small, lineHeight: 1.5, whiteSpace: "pre-wrap", overflowWrap: "anywhere" }}>
            {text}
          </Box>
        </Box>
      </DialogContent>
      <DialogActions sx={{ px: 3, pb: 2.5 }}>
        <Button autoFocus disabled={busy} onClick={onClose}>
          Cancel
        </Button>
        <Button variant="contained" disabled={busy} onClick={() => void hand()}>
          {page ? `Copy and open ${name}` : `Copy for ${name}`}
        </Button>
      </DialogActions>
    </Dialog>
  );
}

const SETUP: Record<RoostCloud, string> = {
  claude: "Sign in at claude.ai/code and connect GitHub. Keep the Default environment, which limits its internet access.",
  chatgpt: "Connect GitHub in ChatGPT, and make a cloud environment with only the repositories it should work in.",
  "grok-bot": "Keep its GitHub access read-only, and set commands on your computer to Never allow. Then paste it the instructions.",
};

/** The assistants in the cloud that cards can be handed to, each off until the person turns it on. */
export function RoostClouds({ fixture, github }: { fixture?: RoostCloud[]; github: boolean }) {
  const [on, setOn] = useState<RoostCloud[] | null>(fixture ?? null);
  const [said, setSaid] = useState("");
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    if (!fixture) api.roostHands().then((all) => setOn(all.filter((c) => c.on).map((c) => c.id)), (e) => setError(plain(e)));
  }, [fixture]);
  const choose = async (id: RoostCloud, next: boolean) => {
    try {
      if (!fixture) await api.roostSetHand(id, next);
      setOn((was) => [...(was ?? []).filter((o) => o !== id), ...(next ? [id] : [])]);
      setError(null);
    } catch (e) {
      setError(plain(e));
    }
  };
  const copy = () => navigator.clipboard.writeText(GROK_ALWAYS).then(() => setSaid("Copied. Paste it to Grok Bot."), () => setSaid("Couldn't copy it."));
  return (
    <Box component="section" aria-label="In the cloud">
      <SectionHeader>In the cloud</SectionHeader>
      <Typography sx={{ ...NOTE, maxWidth: 620, mb: 1.5 }}>
        Hand a card to an assistant that works on its own computers. Roost shows you every word first, and follows the work on GitHub. Nothing there can reach this Mac through Roost.
        {!github && " Show GitHub above first."}
      </Typography>
      {error && <ErrorState>{error}</ErrorState>}
      <Box component="ul" sx={{ listStyle: "none", m: 0, p: 0, borderRadius: `${radius.lg}px`, bgcolor: cssVar.elevated, boxShadow: cssVar.shadowCard }}>
        {(Object.keys(CLOUD) as RoostCloud[]).map((id) => (
          <Box key={id} component="li" aria-label={CLOUD[id].name} sx={{ display: "flex", gap: 2, p: 2, "& + &": { borderTop: `1px solid ${cssVar.separator}` } }}>
            <RoostToken app={CLOUD[id].name} who={null} size={34} />
            <Box sx={{ flex: 1, minWidth: 0 }}>
              <Box sx={{ display: "flex", alignItems: "center", gap: 1 }}>
                <Typography sx={{ flex: 1, fontSize: typeScale.body, fontWeight: 600 }}>{CLOUD[id].name}</Typography>
                <Button size="small" disabled={!on} aria-label={`Turn ${on?.includes(id) ? "off" : "on"} handing cards to ${CLOUD[id].name}`} onClick={() => void choose(id, !on?.includes(id))}>
                  Turn {on?.includes(id) ? "off" : "on"}
                </Button>
              </Box>
              <Typography sx={{ fontSize: typeScale.small, lineHeight: 1.45 }}>{on?.includes(id) ? "You can hand cards to it." : "Off. No card offers it."}</Typography>
              <Typography sx={NOTE}>{SETUP[id]}</Typography>
              {id === "grok-bot" && (
                <Box sx={{ display: "flex", alignItems: "center", gap: 1 }}>
                  <Button size="small" aria-label="Copy the instructions for Grok Bot" onClick={() => void copy()} sx={{ ml: -1, px: 1 }}>
                    Copy the instructions
                  </Button>
                  <Typography role="status" sx={NOTE}>
                    {said}
                  </Typography>
                </Box>
              )}
            </Box>
          </Box>
        ))}
      </Box>
    </Box>
  );
}
