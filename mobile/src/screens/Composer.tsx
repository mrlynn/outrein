import { useRef, useState } from "react";
import { ButtonBase, InputBase } from "@mui/material";
import AddRounded from "@mui/icons-material/AddRounded";
import StopRounded from "@mui/icons-material/StopRounded";
import { Feather } from "../art/Feather";
import { gather } from "../link/bring";
import type { Draft } from "../link/link";
import { tick } from "../touch";
import { Drafts } from "./Files";

export function Composer({ placeholder, onSend, onTyping, busy, onStop }: {
  placeholder: string;
  onSend: (text: string, files: Draft[]) => void;
  onTyping?: (typing: boolean) => void;
  busy?: boolean;
  onStop?: () => void;
}) {
  const [text, setText] = useState("");
  const [drafts, setDrafts] = useState<Draft[]>([]);
  const [problem, setProblem] = useState("");
  /** Photos take a moment to make smaller. */
  const [opening, setOpening] = useState(false);
  const picker = useRef<HTMLInputElement>(null);
  const ready = (!!text.trim() || drafts.length > 0) && !opening;
  const stop = busy && !ready && onStop;
  const change = (next: string) => {
    setText(next);
    onTyping?.(!!next.trim());
  };
  async function add(files: File[]) {
    setOpening(true);
    const next = await gather(drafts, files);
    setDrafts(next.drafts);
    setProblem(next.problem);
    setOpening(false);
  }
  return (
    <form
      className="composer"
      onSubmit={(e) => {
        e.preventDefault();
        if (!ready) return;
        tick();
        onSend(text.trim(), drafts);
        change("");
        setDrafts([]);
        setProblem("");
      }}
    >
      {drafts.length > 0 && (
        <Drafts
          drafts={drafts}
          onDrop={(d) => {
            if (d.url) URL.revokeObjectURL(d.url);
            setDrafts(drafts.filter((x) => x !== d));
            setProblem("");
          }}
        />
      )}
      <p className="composer-problem" role="status">{opening ? "Opening" : problem}</p>
      <input
        ref={picker}
        type="file"
        multiple
        hidden
        onChange={(e) => {
          const files = [...(e.target.files ?? [])];
          // So the same one can be picked again.
          e.target.value = "";
          if (files.length) void add(files);
        }}
      />
      <ButtonBase className="add" type="button" aria-label="Add photos or files" disabled={opening} onClick={() => picker.current?.click()}><AddRounded /></ButtonBase>
      <InputBase
        multiline
        maxRows={6}
        fullWidth
        value={text}
        placeholder={placeholder}
        onChange={(e) => change(e.target.value)}
        inputProps={{ "aria-label": placeholder, enterKeyHint: "enter" }}
      />
      {stop ? (
        <ButtonBase className="send" type="button" aria-label="Stop" onClick={onStop}><StopRounded /></ButtonBase>
      ) : (
        <ButtonBase className="send" type="submit" disabled={!ready} aria-label="Send">
          <Feather width={34} style={{ transform: "rotate(-38deg)" }} />
        </ButtonBase>
      )}
    </form>
  );
}
