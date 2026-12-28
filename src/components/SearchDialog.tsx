import { PipScene } from "../art/PipScene";
import { useEffect, useMemo, useRef, useState } from "react";
import { Box, Dialog, InputBase, Typography } from "@mui/material";
import SearchIcon from "@mui/icons-material/SearchRounded";
import ChatIcon from "@mui/icons-material/ChatBubbleOutlineRounded";
import ArchiveIcon from "@mui/icons-material/Inventory2Outlined";
import PinIcon from "@mui/icons-material/PushPinOutlined";
import WaveIcon from "@mui/icons-material/GraphicEqRounded";
import { api, type Conversation, type MeetingFound, type SearchHit } from "../api";
import { stamp } from "../ui/listen";
import { Snippet } from "./Snippet";

interface Props {
  open: boolean;
  onClose: () => void;
  conversations: Conversation[];
  /** Opens a chat, and the message to scroll to when the match was in one. */
  onOpen: (conversationId: string, messageId?: string) => void;
  /** Searches messages. The app's search by default; tests and the preview pass their own. */
  searchMessages?: (query: string) => Promise<SearchHit[]>;
  /** Opens a call at the moment the words were said. Without it calls aren't searched. */
  onOpenMeeting?: (conversationId: string, at: number) => void;
  searchMeetings?: (query: string) => Promise<MeetingFound[]>;
}

interface Result {
  key: string;
  conv: Conversation;
  messageId?: string;
  role?: string;
  snippet?: string;
  /** In a call: when the words were said, and by whom. */
  said?: { at: number; who: string };
}

function when(iso: string): string {
  const d = new Date(iso);
  const sameYear = d.getFullYear() === new Date().getFullYear();
  return d.toLocaleDateString(undefined, sameYear ? { month: "short", day: "numeric" } : { month: "short", day: "numeric", year: "numeric" });
}

/** ⇧⌘F: search every chat, archived ones too, by title and by what was written. */
export function SearchDialog({ open, onClose, conversations, onOpen, searchMessages = api.searchChats, onOpenMeeting, searchMeetings = api.searchMeetings }: Props) {
  const [q, setQ] = useState("");
  const [hits, setHits] = useState<SearchHit[]>([]);
  const [calls, setCalls] = useState<MeetingFound[]>([]);
  const inCalls = !!onOpenMeeting;
  const [active, setActive] = useState(0);
  const listRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (open) {
      setQ("");
      setHits([]);
      setCalls([]);
      setActive(0);
    }
  }, [open]);

  useEffect(() => {
    const query = q.trim();
    if (!query) {
      setHits([]);
      setCalls([]);
      return;
    }
    let live = true;
    const t = setTimeout(() => {
      searchMessages(query)
        .then((h) => live && setHits(h))
        .catch(() => live && setHits([]));
      if (!inCalls) return;
      searchMeetings(query)
        .then((c) => live && setCalls(c))
        .catch(() => live && setCalls([]));
    }, 120);
    return () => {
      live = false;
      clearTimeout(t);
    };
  }, [q, searchMessages, searchMeetings, inCalls]);

  const byId = useMemo(() => new Map(conversations.map((c) => [c.id, c])), [conversations]);

  const results = useMemo(() => {
    const query = q.trim().toLowerCase();
    if (!query) {
      // Before typing: pinned chats, then the most recent ones.
      const pinned = conversations.filter((c) => c.pinnedAt && !c.archivedAt);
      const recent = conversations.filter((c) => !c.pinnedAt && !c.archivedAt).slice(0, 8);
      return {
        titles: [...pinned, ...recent].map((c) => ({ key: c.id, conv: c })),
        messages: [] as Result[],
        said: [] as Result[],
      };
    }
    const titles: Result[] = conversations
      .filter((c) => c.title.toLowerCase().includes(query))
      .slice(0, 8)
      .map((c) => ({ key: c.id, conv: c }));
    const messages: Result[] = [];
    for (const h of hits) {
      const conv = byId.get(h.conversationId);
      if (!conv) continue;
      messages.push({ key: `${h.conversationId}:${h.messageId}`, conv, messageId: h.messageId, role: h.role, snippet: h.snippet });
    }
    const said: Result[] = calls.flatMap((f) => {
      const conv = byId.get(f.conversationId);
      const line = f.lines[0];
      return conv && line ? [{ key: `said:${f.conversationId}`, conv, snippet: line.snippet, said: { at: line.start, who: line.who } }] : [];
    });
    return { titles, messages, said };
  }, [q, hits, calls, conversations, byId]);

  const flat = [...results.titles, ...results.messages, ...results.said];

  useEffect(() => {
    listRef.current?.querySelector(`[data-index="${active}"]`)?.scrollIntoView?.({ block: "nearest" });
  }, [active]);

  const choose = (r: Result | undefined) => {
    if (!r) return;
    onClose();
    setTimeout(() => (r.said && onOpenMeeting ? onOpenMeeting(r.conv.id, r.said.at) : onOpen(r.conv.id, r.messageId)), 0);
  };

  const section = (label: string) => (
    <Typography sx={{ px: 1.25, pt: 1, pb: 0.5, fontSize: 12, fontWeight: 600, color: "var(--oh-label-2)" }}>{label}</Typography>
  );

  const row = (r: Result, i: number) => {
    const on = i === active;
    const Icon = r.conv.archivedAt ? ArchiveIcon : r.conv.pinnedAt ? PinIcon : r.conv.meeting ? WaveIcon : ChatIcon;
    return (
      <Box
        key={r.key}
        role="option"
        aria-selected={on}
        data-index={i}
        onMouseMove={() => setActive(i)}
        onClick={() => choose(r)}
        sx={{
          display: "flex",
          alignItems: "flex-start",
          gap: 1.25,
          px: 1.25,
          py: 0.75,
          borderRadius: "10px",
          cursor: "default",
          color: "var(--oh-label)",
          bgcolor: on ? "var(--oh-accent-soft)" : "transparent",
        }}
      >
        <Icon sx={{ fontSize: 18, mt: "2px", color: on ? "var(--oh-accent)" : "var(--oh-label-2)" }} />
        <Box sx={{ flex: 1, minWidth: 0 }}>
          <Box sx={{ display: "flex", alignItems: "baseline", gap: 1 }}>
            <Typography noWrap sx={{ fontSize: 15, fontWeight: r.snippet ? 500 : 400, flex: 1, color: "inherit" }}>
              {r.conv.title}
            </Typography>
            {r.conv.archivedAt && (
              <Typography sx={{ fontSize: 12, color: "var(--oh-label-3)" }}>Archived</Typography>
            )}
            <Typography sx={{ fontSize: 12, color: "var(--oh-label-3)", flexShrink: 0 }}>
              {when(r.conv.updatedAt)}
            </Typography>
          </Box>
          {r.snippet && (
            <Typography
              sx={{
                fontSize: 13,
                lineHeight: 1.45,
                color: "var(--oh-label-2)",
                display: "-webkit-box",
                WebkitLineClamp: 2,
                WebkitBoxOrient: "vertical",
                overflow: "hidden",
              }}
            >
              <Box component="span" sx={{ fontWeight: 600 }}>
                {r.said ? `${stamp(r.said.at)} ${r.said.who}: ` : r.role === "user" ? "You: " : ""}
              </Box>
              <Snippet snippet={r.snippet} />
            </Typography>
          )}
        </Box>
      </Box>
    );
  };

  const query = q.trim();
  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth={false}
      aria-label="Search chats"
      slotProps={{
        paper: {
          sx: {
            width: 640,
            maxWidth: "calc(100vw - 48px)",
            position: "absolute",
            top: "12vh",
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
          placeholder="Search all chats"
          onChange={(e) => {
            setQ(e.target.value);
            setActive(0);
          }}
          onKeyDown={(e) => {
            if (e.key === "ArrowDown") {
              e.preventDefault();
              setActive((a) => Math.min(a + 1, flat.length - 1));
            } else if (e.key === "ArrowUp") {
              e.preventDefault();
              setActive((a) => Math.max(a - 1, 0));
            } else if (e.key === "Enter") {
              e.preventDefault();
              choose(flat[active]);
            }
          }}
          inputProps={{ "aria-label": "Search all chats" }}
          sx={{ fontSize: 22, fontWeight: 300 }}
        />
      </Box>
      {flat.length > 0 && (
        <Box ref={listRef} role="listbox" sx={{ maxHeight: 440, overflowY: "auto", borderTop: "0.5px solid var(--oh-separator)", p: 0.75 }}>
          {results.titles.length > 0 && section(query ? "Chats" : "Recent")}
          {results.titles.map((r, i) => row(r, i))}
          {results.messages.length > 0 && section("Messages")}
          {results.messages.map((r, i) => row(r, results.titles.length + i))}
          {results.said.length > 0 && section("Said in meetings")}
          {results.said.map((r, i) => row(r, results.titles.length + results.messages.length + i))}
        </Box>
      )}
      {flat.length === 0 && query && (
        <Typography sx={{ px: 2, py: 2, fontSize: 15, color: "var(--oh-label-2)", borderTop: "0.5px solid var(--oh-separator)" }}>
          <PipScene scene="search" size={48} />{" "}
          Nothing matches “{query}”.
        </Typography>
      )}
    </Dialog>
  );
}
