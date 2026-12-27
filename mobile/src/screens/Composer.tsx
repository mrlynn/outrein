import { useState } from "react";
import { ButtonBase, InputBase } from "@mui/material";
import StopRounded from "@mui/icons-material/StopRounded";
import { Feather } from "../art/Feather";
import { tick } from "../touch";

export function Composer({ placeholder, onSend, onTyping, busy, onStop }: {
  placeholder: string;
  onSend: (text: string) => void;
  onTyping?: (typing: boolean) => void;
  busy?: boolean;
  onStop?: () => void;
}) {
  const [text, setText] = useState("");
  const ready = !!text.trim();
  const stop = busy && !ready && onStop;
  const change = (next: string) => {
    setText(next);
    onTyping?.(!!next.trim());
  };
  return (
    <form
      className="composer"
      onSubmit={(e) => {
        e.preventDefault();
        if (!ready) return;
        tick();
        onSend(text.trim());
        change("");
      }}
    >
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
