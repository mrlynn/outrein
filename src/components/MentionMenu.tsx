import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { Box, Typography } from "@mui/material";
import FileIcon from "@mui/icons-material/DescriptionOutlined";
import FolderIcon from "@mui/icons-material/FolderOutlined";
import RecipeIcon from "@mui/icons-material/MenuBookOutlined";
import type { Attachment, MentionHit } from "../api";
import { AssistantBird } from "../art/AssistantBird";
import { aboutLine } from "../ui/assistants";
import { MAX_FILES } from "../ui/files";
import { findToken, GROUPS, mentionItems, mentionQuery, splitMentions, usedBy, type MentionItem, type MentionSource } from "../ui/mentions";

const NOTHING: MentionHit[] = [];

/** The `@` menu's state: what is offered, what is highlighted, and picking it. */
export function useMentions({
  value,
  caret,
  source,
  files,
  onFiles,
  onProblem,
  onReading,
  onText,
}: {
  value: string;
  caret: number;
  source?: MentionSource;
  files: () => Attachment[];
  onFiles?: (files: Attachment[]) => void;
  onProblem: (problem: string | null) => void;
  /** A name while it is being read, and again when it is done. */
  onReading: (name: string, on: boolean) => void;
  /** The new text, and where the caret goes. */
  onText: (text: string, caret: number) => void;
}) {
  const [hits, setHits] = useState<MentionHit[]>(NOTHING);
  const [highlight, setHighlight] = useState(0);
  const [closed, setClosed] = useState<string | null>(null);
  const typed = source ? mentionQuery(value, caret) : null;
  // A file that is already picked needs no menu when the caret comes back to it.
  const done = !!typed && files().some((f) => f.mention === `@${typed.query}`);
  const open = !!typed && !done && closed !== `${typed.start}`;
  const query = open ? typed.query : null;
  const search = useRef(source?.search);
  search.current = source?.search;
  const text = useRef(value);
  text.current = value;

  useEffect(() => {
    setHighlight(0);
    // Paths are looked up by their first word; names with spaces are matched here.
    if (query === null || /\s/.test(query)) {
      setHits(NOTHING);
      return;
    }
    let live = true;
    const timer = setTimeout(() => {
      search.current?.(query).then(
        (found) => live && setHits(found),
        () => live && setHits(NOTHING),
      );
    }, 50);
    return () => {
      live = false;
      clearTimeout(timer);
    };
  }, [query]);
  // Esc closes the menu for the mention it was pressed in, not for the next one.
  const at = typed?.start ?? null;
  useEffect(() => {
    if (at === null) setClosed(null);
  }, [at]);

  const items = useMemo(() => {
    if (query === null || !source || !typed) return [];
    const rest = value.slice(0, typed.start) + value.slice(caret);
    return mentionItems(query, source, hits, rest, aboutLine);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [query, source, hits, value, caret]);
  const active = Math.min(highlight, Math.max(0, items.length - 1));

  const pick = async (item: MentionItem) => {
    if (!typed || !source) return;
    const tail = value.slice(caret);
    const head = `${value.slice(0, typed.start)}${item.token}`;
    const gap = /^\s/.test(tail) ? "" : " ";
    onText(`${head}${gap}${tail}`, head.length + 1);
    if (item.kind === "assistant" || item.kind === "chat" || !onFiles) return;
    if (files().some((f) => f.mention === item.token)) return;
    if (files().length >= MAX_FILES) {
      onProblem(`A message can carry at most ${MAX_FILES} files.`);
      return;
    }
    onReading(item.label, true);
    try {
      const kind = item.kind === "recipe" || item.kind === "project" ? item.kind : "path";
      const file = await source.read(kind, item.id, usedBy(files()));
      // The mention may have been deleted, or the message sent, while it was read.
      if (findToken(text.current, item.token) >= 0) onFiles([...files(), file]);
      onProblem(null);
    } catch (e) {
      onProblem(String(e).replace(/^Error: /, ""));
    } finally {
      onReading(item.label, false);
    }
  };

  return {
    items,
    active,
    setHighlight,
    pick,
    close: () => setClosed(`${typed?.start}`),
  };
}

const optionId = (i: number) => `oh-mention-${i}`;

/** What to put on the field while the menu is open. */
export const mentionAria = (count: number, active: number) =>
  count > 0
    ? { role: "combobox", "aria-expanded": true, "aria-controls": "oh-mention-menu", "aria-activedescendant": optionId(active) }
    : {};

function itemIcon(item: MentionItem): ReactNode {
  if (item.kind === "assistant") return <AssistantBird who={item.who ?? null} size={24} />;
  const Icon = item.kind === "folder" ? FolderIcon : item.kind === "recipe" ? RecipeIcon : FileIcon;
  return <Icon sx={{ fontSize: 18 }} />;
}

/** The list over the message box while an `@` is being typed. */
export function MentionMenu({
  items,
  active,
  onHighlight,
  onPick,
}: {
  items: MentionItem[];
  active: number;
  onHighlight: (i: number) => void;
  onPick: (item: MentionItem) => void;
}) {
  const list = useRef<HTMLDivElement>(null);
  useEffect(() => {
    list.current?.querySelector('[aria-selected="true"]')?.scrollIntoView?.({ block: "nearest" });
  }, [active, items]);
  if (!items.length) return null;
  return (
    <Box
      ref={list}
      role="listbox"
      id="oh-mention-menu"
      aria-label="Add to your message"
      sx={{ px: 0.75, pt: 0.75, maxHeight: 340, overflowY: "auto" }}
    >
      {GROUPS.map(({ kinds, label }) => {
        const rows = items.map((item, i) => ({ item, i })).filter(({ item }) => kinds.includes(item.kind));
        if (!rows.length) return null;
        return (
          <Box key={label} role="group" aria-label={label} sx={{ pb: 0.5 }}>
            <Typography aria-hidden sx={{ px: 1, pt: 0.25, pb: 0.25, fontSize: 12, color: "var(--oh-label-3)" }}>
              {label}
            </Typography>
            {rows.map(({ item, i }) => (
              <Box
                key={`${item.kind}-${item.id}`}
                role="option"
                id={optionId(i)}
                aria-selected={i === active}
                onMouseDown={(e) => {
                  e.preventDefault();
                  onPick(item);
                }}
                onMouseMove={() => i !== active && onHighlight(i)}
                sx={{
                  display: "flex",
                  alignItems: "center",
                  gap: 1,
                  px: 1,
                  height: 32,
                  borderRadius: "7px",
                  cursor: "pointer",
                  bgcolor: i === active ? "var(--oh-accent-soft)" : "transparent",
                }}
              >
                <Box sx={{ width: 24, display: "grid", placeItems: "center", flexShrink: 0, color: i === active ? "var(--oh-accent)" : "var(--oh-label-2)" }}>
                  {itemIcon(item)}
                </Box>
                <Typography noWrap sx={{ fontSize: 14, lineHeight: "20px", fontWeight: 600, flexShrink: 0, maxWidth: "60%", color: i === active ? "var(--oh-accent)" : "var(--oh-label)" }}>
                  {item.label}
                </Typography>
                <Typography noWrap sx={{ fontSize: 13, lineHeight: "20px", color: "var(--oh-label-2)", flex: 1, minWidth: 0 }}>
                  {item.detail}
                </Typography>
              </Box>
            ))}
          </Box>
        );
      })}
    </Box>
  );
}

const mark = {
  borderRadius: "4px",
  bgcolor: "var(--oh-accent-soft)",
  boxShadow: "0 0 0 2px var(--oh-accent-soft)",
};

/** Text with its mentions tinted. */
export function MentionText({ text, tokens }: { text: string; tokens: string[] }) {
  if (!tokens.length) return <>{text}</>;
  return (
    <>
      {splitMentions(text, tokens).map((part, i) =>
        part.mention ? (
          <Box key={i} component="span" data-mention sx={mark}>
            {part.text}
          </Box>
        ) : (
          <span key={i}>{part.text}</span>
        ),
      )}
    </>
  );
}
