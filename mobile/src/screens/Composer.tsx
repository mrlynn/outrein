import { useRef, useState } from "react";
import { ButtonBase, InputBase } from "@mui/material";
import AddRounded from "@mui/icons-material/AddRounded";
import MicNoneRounded from "@mui/icons-material/MicNoneRounded";
import StopRounded from "@mui/icons-material/StopRounded";
import { Feather } from "../art/Feather";
import { gather } from "../link/bring";
import type { Draft } from "../link/link";
import { tick, visit } from "../touch";
import { after, useEars } from "../voice/ears";
import { Drafts } from "./Files";
import { Listening } from "./Listening";

export function Composer({ placeholder, onSend, onTyping, busy, onStop }: {
  placeholder: string;
  /** `spoken` when some of it was dictated. */
  onSend: (text: string, files: Draft[], spoken: boolean) => void;
  onTyping?: (typing: boolean) => void;
  busy?: boolean;
  onStop?: () => void;
}) {
  const [text, setText] = useState("");
  const [drafts, setDrafts] = useState<Draft[]>([]);
  const [problem, setProblem] = useState("");
  /** Photos take a moment to make smaller. */
  const [opening, setOpening] = useState(false);
  const [spoken, setSpoken] = useState(false);
  const ears = useEars();
  const picker = useRef<HTMLInputElement>(null);
  const ready = (!!text.trim() || drafts.length > 0) && !opening;
  const stop = busy && !ready && onStop;
  const change = (next: string) => {
    setText(next);
    onTyping?.(!!next.trim());
    if (!next.trim()) setSpoken(false);
  };
  /** The latest text, for words that come when it ends by itself. */
  const typed = useRef(text);
  typed.current = text;
  const take = (words: string) => {
    if (!words) return void onTyping?.(!!typed.current.trim());
    change(after(typed.current, words));
    setSpoken(true);
  };
  const send = (what: string, aloud: boolean) => {
    onSend(what.trim(), drafts, aloud);
    change("");
    setDrafts([]);
    setProblem("");
    ears.clear();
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
      data-listening={ears.now ? "" : undefined}
      onSubmit={(e) => {
        e.preventDefault();
        if (!ready) return;
        tick();
        send(text, spoken);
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
      <p className="composer-problem" role="status">{opening ? "Opening" : problem || ears.problem?.text}</p>
      {ears.problem?.settings && !problem && (
        <ButtonBase className="composer-fix" type="button" onClick={() => visit("app-settings:")}>Open settings</ButtonBase>
      )}
      {ears.now && (
        <Listening
          ears={ears.now}
          typed={text}
          onCancel={() => {
            ears.cancel();
            onTyping?.(!!text.trim());
          }}
          onDone={() => {
            tick();
            void ears.done().then((words) => words !== null && take(words));
          }}
          onSend={busy ? undefined : () => {
            tick();
            void ears.done().then((words) => {
              if (words === null) return;
              const all = after(typed.current, words);
              if (all.trim() || drafts.length) send(all, !!words);
              else take("");
            });
          }}
        />
      )}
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
      {ears.can && (
        <ButtonBase
          className="add"
          type="button"
          aria-label="Dictate"
          onClick={() => {
            tick();
            onTyping?.(true);
            void ears.start(take).then((open) => !open && onTyping?.(!!typed.current.trim()));
          }}
        >
          <MicNoneRounded />
        </ButtonBase>
      )}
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
