import { useMemo, useState } from "react";
import { Box, Typography } from "@mui/material";
import { CARD_SX } from "../ui/surfaces";
import { MeterDot } from "./MeterStrip";
import { stanzaMeter, stanzaOpening, type StanzaMap } from "../recipes/types";

export function StoryMap({ map }: { map: StanzaMap }) {
  const stanzas = map.stanzas ?? [];
  const movements = map.movements ?? [];
  const threads = map.threads ?? [];
  const [focus, setFocus] = useState<string | null>(null);
  const visible = focus ? stanzas.filter((s) => (s.movement_id ?? s.movementId) === focus) : stanzas;

  const counts = useMemo(() => {
    const m = new Map<string, number>();
    for (const s of stanzas) {
      const id = s.movement_id ?? s.movementId ?? "m";
      m.set(id, (m.get(id) ?? 0) + 1);
    }
    return m;
  }, [stanzas]);

  return (
    <Box sx={{ display: "flex", flexDirection: "column", gap: 1.5 }}>
      <Box>
        <Typography sx={{ fontSize: 12, fontWeight: 600, letterSpacing: "0.12em", textTransform: "uppercase", color: "var(--oh-label-2)", mb: 0.75 }}>
          Movements
        </Typography>
        <Box sx={{ display: "flex", gap: 0.75, minHeight: 44 }}>
          {(movements.length ? movements : [{ id: "m", label: "Poem" }]).map((mv) => {
            const n = counts.get(mv.id) ?? 0;
            const active = focus === mv.id;
            return (
              <Box
                key={mv.id}
                component="button"
                type="button"
                onClick={() => setFocus(active ? null : mv.id)}
                sx={{
                  flex: Math.max(n, 1),
                  border: 0,
                  cursor: "pointer",
                  borderRadius: "12px",
                  px: 1.25,
                  py: 1,
                  textAlign: "left",
                  bgcolor: active ? "var(--oh-accent-soft)" : "var(--oh-fill)",
                  color: "var(--oh-label)",
                  minWidth: 0,
                }}
              >
                <Typography sx={{ fontSize: 13, fontWeight: 600, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                  {mv.label}
                </Typography>
              </Box>
            );
          })}
        </Box>
      </Box>

      {threads.length > 0 && stanzas.length > 0 && (
        <Box sx={{ overflowX: "auto" }}>
          <Typography sx={{ fontSize: 12, fontWeight: 600, letterSpacing: "0.12em", textTransform: "uppercase", color: "var(--oh-label-2)", mb: 0.75 }}>
            Threads
          </Typography>
          <Box
            sx={{
              display: "grid",
              gridTemplateColumns: `minmax(88px, 120px) repeat(${stanzas.length}, minmax(18px, 1fr))`,
              gap: "4px",
              alignItems: "center",
            }}
          >
            <Box />
            {stanzas.map((s) => (
              <Typography key={s.index} sx={{ fontSize: 10, color: "var(--oh-label-3)", textAlign: "center" }}>
                {s.index + 1}
              </Typography>
            ))}
            {threads.map((thread) => (
              <Box key={thread} sx={{ display: "contents" }}>
                <Typography sx={{ fontSize: 12, color: "var(--oh-label-2)", overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                  {thread}
                </Typography>
                {stanzas.map((s) => {
                  const on = (s.threads ?? []).includes(thread);
                  return (
                    <Box
                      key={`${thread}-${s.index}`}
                      title={on ? `${thread} in this stanza` : `${thread} is quiet here`}
                      sx={{
                        height: 16,
                        borderRadius: "4px",
                        bgcolor: on ? "var(--oh-accent)" : "var(--oh-fill)",
                        opacity: on ? 0.85 : 1,
                      }}
                    />
                  );
                })}
              </Box>
            ))}
          </Box>
        </Box>
      )}

      <Box sx={{ ...CARD_SX, p: 0, overflow: "hidden" }}>
        {visible.map((s) => {
          const meter = stanzaMeter(s);
          const movement = movements.find((m) => m.id === (s.movement_id ?? s.movementId));
          return (
            <Box
              key={s.index}
              sx={{
                display: "grid",
                gridTemplateColumns: "28px minmax(0, 1fr) auto",
                gap: 1,
                px: 1.5,
                py: 1.1,
                borderBottom: "1px solid var(--oh-separator)",
                alignItems: "start",
              }}
            >
              <Typography sx={{ fontSize: 12, color: "var(--oh-label-3)", pt: 0.2 }}>{s.index + 1}</Typography>
              <Box sx={{ minWidth: 0 }}>
                <Typography sx={{ fontSize: 14, fontWeight: 600, lineHeight: 1.3 }}>{stanzaOpening(s)}</Typography>
                <Typography sx={{ fontSize: 12.5, color: "var(--oh-label-2)", mt: 0.25 }}>
                  {movement?.label ?? "Stanza"}
                  {s.what_it_says || s.whatItSays ? ` · ${s.what_it_says ?? s.whatItSays}` : ""}
                </Typography>
                <Box sx={{ display: "flex", gap: 0.5, flexWrap: "wrap", mt: 0.6 }}>
                  {(s.threads ?? []).map((t) => (
                    <Box key={t} sx={{ fontSize: 11, px: 0.75, py: 0.15, borderRadius: "999px", bgcolor: "var(--oh-fill)", color: "var(--oh-label-2)" }}>
                      {t}
                    </Box>
                  ))}
                </Box>
              </Box>
              <MeterDot status={meter?.overall ?? "ok"} hint={meter?.hint} />
            </Box>
          );
        })}
      </Box>
    </Box>
  );
}
