import { PipScene } from "../art/PipScene";
import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { Box, Dialog, InputBase, Typography } from "@mui/material";
import SearchIcon from "@mui/icons-material/SearchRounded";

export interface Command {
  id: string;
  title: string;
  section: string;
  icon?: ReactNode;
  /** Shown on the right, e.g. a shortcut or a detail. */
  hint?: string;
  keywords?: string;
  run: () => void;
}

interface Props {
  open: boolean;
  onClose: () => void;
  commands: Command[];
}

function score(c: Command, q: string): number {
  if (!q) return 1;
  const hay = `${c.title} ${c.keywords ?? ""} ${c.section}`.toLowerCase();
  const title = c.title.toLowerCase();
  if (title.startsWith(q)) return 3;
  if (title.includes(q)) return 2;
  // every query character appears in order
  let i = 0;
  for (const ch of hay) if (ch === q[i]) i++;
  return i === q.length ? 1 : 0;
}

/** ⌘K: one field to reach every action, model and chat. */
export function CommandPalette({ open, onClose, commands }: Props) {
  const [q, setQ] = useState("");
  const [active, setActive] = useState(0);
  const listRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (open) {
      setQ("");
      setActive(0);
    }
  }, [open]);

  const results = useMemo(() => {
    const query = q.trim().toLowerCase();
    return commands
      .map((c, i) => ({ c, s: score(c, query), i }))
      .filter((x) => x.s > 0)
      .sort((a, b) => (query ? b.s - a.s : 0) || a.i - b.i)
      .slice(0, 40)
      .map((x) => x.c);
  }, [commands, q]);

  useEffect(() => {
    listRef.current?.querySelector(`[data-index="${active}"]`)?.scrollIntoView({ block: "nearest" });
  }, [active]);

  const run = (c: Command | undefined) => {
    if (!c) return;
    onClose();
    // let the dialog close before the action opens anything else
    setTimeout(c.run, 0);
  };

  let lastSection = "";
  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth={false}
      slotProps={{
        paper: {
          sx: {
            width: 620,
            maxWidth: "calc(100vw - 48px)",
            position: "absolute",
            top: "14vh",
            m: 0,
            borderRadius: "14px",
            bgcolor: "var(--oh-menu)",
            backdropFilter: "blur(40px) saturate(180%)",
            WebkitBackdropFilter: "blur(40px) saturate(180%)",
            overflow: "hidden",
          },
        },
        backdrop: { sx: { bgcolor: "transparent" } },
      }}
    >
      <Box sx={{ display: "flex", alignItems: "center", gap: 1.25, px: 2, height: 52 }}>
        <SearchIcon sx={{ color: "var(--oh-label-2)", fontSize: 24 }} />
        <InputBase
          autoFocus
          fullWidth
          value={q}
          placeholder="Search actions, models and chats"
          onChange={(e) => {
            setQ(e.target.value);
            setActive(0);
          }}
          onKeyDown={(e) => {
            if (e.key === "ArrowDown") {
              e.preventDefault();
              setActive((a) => Math.min(a + 1, results.length - 1));
            } else if (e.key === "ArrowUp") {
              e.preventDefault();
              setActive((a) => Math.max(a - 1, 0));
            } else if (e.key === "Enter") {
              e.preventDefault();
              run(results[active]);
            }
          }}
          inputProps={{ "aria-label": "Command" }}
          sx={{ fontSize: 22, fontWeight: 300 }}
        />
      </Box>
      {results.length > 0 && (
        <Box
          ref={listRef}
          role="listbox"
          sx={{ maxHeight: 380, overflowY: "auto", borderTop: "0.5px solid var(--oh-separator)", p: 0.75 }}
        >
          {results.map((c, i) => {
            const header = c.section !== lastSection ? c.section : null;
            lastSection = c.section;
            return (
              <Box key={c.id}>
                {header && (
                  <Typography sx={{ px: 1.25, pt: i === 0 ? 0.5 : 1.25, pb: 0.5, fontSize: 12, fontWeight: 600, color: "var(--oh-label-2)" }}>
                    {header}
                  </Typography>
                )}
                <Box
                  role="option"
                  aria-selected={i === active}
                  data-index={i}
                  onMouseMove={() => setActive(i)}
                  onClick={() => run(c)}
                  sx={{
                    display: "flex",
                    alignItems: "center",
                    gap: 1.25,
                    px: 1.25,
                    height: 34,
                    borderRadius: "7px",
                    color: i === active ? "var(--oh-on-accent)" : "var(--oh-label)",
                    bgcolor: i === active ? "var(--oh-accent)" : "transparent",
                    "& svg": { fontSize: 19, opacity: i === active ? 1 : 0.6 },
                  }}
                >
                  {c.icon}
                  <Typography noWrap sx={{ fontSize: 15, flex: 1, color: "inherit" }}>
                    {c.title}
                  </Typography>
                  {c.hint && (
                    <Typography sx={{ fontSize: 13, color: i === active ? "rgba(255,255,255,0.8)" : "var(--oh-label-3)" }}>
                      {c.hint}
                    </Typography>
                  )}
                </Box>
              </Box>
            );
          })}
        </Box>
      )}
      {results.length === 0 && (
        <Typography sx={{ px: 2, py: 2, fontSize: 15, color: "var(--oh-label-2)", borderTop: "0.5px solid var(--oh-separator)" }}>
          <PipScene scene="search" size={48} />{" "}
          Nothing matches “{q}”.
        </Typography>
      )}
    </Dialog>
  );
}
