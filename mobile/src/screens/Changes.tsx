import { useEffect, useMemo, useRef } from "react";
import { ButtonBase, Checkbox } from "@mui/material";
import ExpandMoreRounded from "@mui/icons-material/ExpandMoreRounded";
import type { FileChange } from "../link/link";

export interface Row { kind: "add" | "cut" | "same" | "gap" | "note"; text: string }

/** A diff's hunks as rows. What stands between two hunks is a gap. */
export function rows(diff: string): Row[] {
  const out: Row[] = [];
  const lines = diff.split("\n");
  if (lines[lines.length - 1] === "") lines.pop();
  for (const line of lines) {
    const hunk = /^@@ -\d+(?:,\d+)? \+(\d+)/.exec(line);
    if (hunk) {
      if (out.length || Number(hunk[1]) > 1) out.push({ kind: "gap", text: `Line ${hunk[1]}` });
    } else if (line[0] === "+") out.push({ kind: "add", text: line.slice(1) });
    else if (line[0] === "-") out.push({ kind: "cut", text: line.slice(1) });
    else if (line[0] === " ") out.push({ kind: "same", text: line.slice(1) });
    else out.push({ kind: "note", text: line.replace(/^\\ /, "") });
  }
  return out;
}

const SAYS = { add: "Added", cut: "Removed", same: "", gap: "", note: "" } as const;
const WHAT = { new: "New", changed: "", deleted: "Deleted" } as const;

function Diff({ diff }: { diff: string }) {
  const all = useMemo(() => rows(diff), [diff]);
  return (
    <div className="diff selectable">
      {all.map((r, i) => (
        <div key={i} data-kind={r.kind}>
          {SAYS[r.kind] && <span className="aloud">{SAYS[r.kind]}: </span>}
          {r.text || "\u00a0"}
        </div>
      ))}
    </div>
  );
}

/** The files Pip wants to write. Each opens to all of what would change in it. */
export function Changes({ files, open, read, chosen, onOpen, onChoose }: {
  files: FileChange[];
  open: string | null;
  /** Files that have been opened. */
  read: ReadonlySet<string>;
  /** Files to say yes to. Absent when it is all or nothing. */
  chosen?: ReadonlySet<string>;
  onOpen: (path: string | null) => void;
  onChoose?: (path: string, yes: boolean) => void;
}) {
  const list = useRef<HTMLUListElement>(null);
  // The next file starts at its first line, however far down the last one was read.
  useEffect(() => {
    const at = files.findIndex((f) => f.path === open);
    const row = list.current?.children[at] as HTMLElement | undefined;
    if (at > 0 && row) list.current!.scrollTop = row.offsetTop;
  }, [open, files]);
  return (
    <ul ref={list} className="changes" aria-label="What will change">
      {files.map((f) => {
        const at = f.path.lastIndexOf("/") + 1;
        const out = chosen && !chosen.has(f.path);
        return (
          <li key={f.path} data-out={out || undefined}>
            <div className="change-bar">
              {chosen && (
                <Checkbox
                  checked={!out}
                  onChange={(_, yes) => onChoose?.(f.path, yes)}
                  slotProps={{ input: { "aria-label": `Apply ${f.path}` } }}
                />
              )}
              <ButtonBase onClick={() => onOpen(open === f.path ? null : f.path)} aria-expanded={open === f.path}>
                <span className="change-name">
                  <b>{f.path.slice(at)}</b>
                  <small>
                    {!read.has(f.path) && !out && <em>Not read yet</em>}
                    {[WHAT[f.what], f.path.slice(0, Math.max(0, at - 1))].filter(Boolean).join(" · ")}
                  </small>
                </span>
                <span className="change-count" aria-label={`${f.added} lines added, ${f.removed} removed`}>
                  {f.added > 0 && <ins>+{f.added}</ins>}
                  {f.removed > 0 && <del>−{f.removed}</del>}
                </span>
                <ExpandMoreRounded />
              </ButtonBase>
            </div>
            {open === f.path && <Diff diff={f.diff} />}
          </li>
        );
      })}
    </ul>
  );
}
