import { useEffect, type ReactNode } from "react";
import { Button, ButtonBase, Drawer } from "@mui/material";
import CheckRounded from "@mui/icons-material/CheckRounded";
import type { Chat, Who } from "../link/link";
import { useLink, useMac } from "../link/LinkContext";
import { tick } from "../touch";
import { Bird } from "./Bird";

/** Who answers: Pip or an assistant, and the model behind it. For one chat, or for new ones. */
export function WhoSheet({ open, chat, who, onClose }: { open: boolean; chat?: Chat; who: Who; onClose: () => void }) {
  const link = useLink();
  const { choices, mac } = useMac();
  useEffect(() => {
    if (open) link.look();
  }, [open, link]);
  const pick = (next: Who) => {
    tick();
    link.pick(chat?.id ?? null, next);
  };
  const own = who.assistant?.model;
  if (!choices)
    return (
      <Drawer anchor="bottom" open={open} onClose={onClose} slotProps={{ paper: { className: "ask-sheet", "aria-labelledby": "who-title" } }}>
        <h2 id="who-title" className="oh-display">Nobody to pick yet</h2>
        <p className="ask-why">
          {mac.awake
            ? `Update Outrein on ${mac.name} to pick an assistant or a model here. Until then, pick them on the Mac.`
            : `Your assistants and models live on ${mac.name}, and this phone can’t reach it right now. You can pick one here as soon as it answers.`}
        </p>
        <Button className="wide" variant="contained" onClick={onClose}>Close</Button>
      </Drawer>
    );
  return (
    <Drawer anchor="bottom" open={open} onClose={onClose} slotProps={{ paper: { className: "ask-sheet who-sheet", "aria-labelledby": "who-title" } }}>
      <h2 id="who-title" className="oh-display">Who should answer?</h2>
      <div role="radiogroup" aria-label="Who answers">
        <Choice on={!who.assistant} title="Pip" about="Helps with anything" bird={<Bird size={48} id="who" />} onPick={() => pick({ assistant: null, model: who.model })} />
        {choices.assistants.map((a) => (
          <Choice key={a.id} on={who.assistant?.id === a.id} title={a.name} about={a.about} bird={<Bird who={a} size={48} />} onPick={() => pick({ assistant: a, model: null })} />
        ))}
      </div>
      <h3 id="who-model">Model</h3>
      <div role="radiogroup" aria-labelledby="who-model">
        <Choice
          on={!who.model}
          title={own ?? (chat?.madeBy ? "The one this chat uses" : choices.usual || "The usual one")}
          about={own ? `${who.assistant?.name}’s own` : chat?.madeBy || "Picked on your Mac"}
          onPick={() => pick({ ...who, model: null })}
        />
        {choices.models.map((m) => (
          <Choice key={m.key} on={who.model?.key === m.key} title={m.name} about={m.on} onPick={() => pick({ ...who, model: m })} />
        ))}
      </div>
      {!mac.awake && <p className="ask-note">{mac.name} isn’t answering, so this is who it had last. Your pick goes along with your next message.</p>}
      <p className="ask-note">All of these run on {mac.name} or your own network. Cloud models can only be picked on the Mac.</p>
      <Button className="wide" variant="contained" onClick={onClose}>Done</Button>
    </Drawer>
  );
}

export function Choice({ on, title, about, bird, onPick }: { on: boolean; title: string; about: string; bird?: ReactNode; onPick: () => void }) {
  return (
    <ButtonBase role="radio" aria-checked={on} className="row choice" onClick={onPick}>
      {bird && <span className="choice-bird">{bird}</span>}
      <span className="row-words"><b>{title}</b>{about && <span>{about}</span>}</span>
      <CheckRounded aria-hidden style={{ visibility: on ? "visible" : "hidden" }} />
    </ButtonBase>
  );
}
