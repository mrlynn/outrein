import { useEffect, useState } from "react";
import { Button, ToggleButton, ToggleButtonGroup } from "@mui/material";
import type { RoostStarter } from "../../../src/api";
import { Limits } from "../../../src/components/RoostLimits";
import type { Card, Plan, Roost, StartJob } from "../link/link";
import { useLink } from "../link/LinkContext";
import { featherWidth } from "./AskSheet";
import { HoldFeather } from "./HoldFeather";

type Starter = NonNullable<Roost["starters"]>[number];

export const forJob: Record<StartJob, string> = { build: "", test: " to test it", review: " to review it", fix: " to fix it" };

/** Those whose limits this phone can tell. A newer Mac may know more. */
export const canShow = (all: Starter[] = []) => all.filter((s) => s.id === "claude-code" || s.id === "codex");

/** All of what would start, as the Mac wrote it, and the feather to start exactly that. */
export function StartWork({ card, job, first, starters, onClose }: { card: Card; job: StartJob; first: string; starters: Starter[]; onClose: () => void }) {
  const link = useLink();
  const [tool, setTool] = useState(() => (starters.find((s) => s.id === first) ?? starters[0]).id);
  const [plan, setPlan] = useState<Plan | null>(null);
  const [error, setError] = useState("");
  const [again, setAgain] = useState(0);
  const who = starters.find((s) => s.id === tool)?.name ?? "";

  useEffect(() => {
    let here = true;
    setPlan(null);
    link.plan(card.id, job, tool).then((p) => here && setPlan(p), (e) => here && setError(String(e)));
    return () => {
      here = false;
    };
  }, [link, card.id, job, tool, again]);

  const start = async (p: Plan) => {
    setPlan(null);
    try {
      await link.start(p);
      onClose();
    } catch (e) {
      // What would start now is shown before another yes.
      setError(String(e));
      setAgain((n) => n + 1);
    }
  };

  return (
    <>
      <small>{card.title}</small>
      <h2 id="card-title" className="oh-display">Start {who}{forJob[job]}?</h2>
      {starters.length > 1 && (
        <ToggleButtonGroup exclusive fullWidth value={tool} aria-label="Who starts" onChange={(_, to: string | null) => to && (setError(""), setTool(to))}>
          {starters.map((s) => <ToggleButton key={s.id} value={s.id}>{s.name}</ToggleButton>)}
        </ToggleButtonGroup>
      )}
      {error && <p className="ask-why" role="alert">{error}</p>}
      {!plan && !error && <p className="ask-note" role="status">Waiting for your Mac.</p>}
      {plan && (
        <>
          <ul className="roost-limits">
            <li>{plan.base ? "It works in a separate copy of the project on your Mac. Your own folder stays as it is." : "It goes on in the copy from before. Your own folder stays as it is."}</li>
            <Limits tool={tool as RoostStarter} job={job} />
            <li>It uses your {tool === "codex" ? "Codex" : "Claude"} plan. You can stop it here or on your Mac.</li>
          </ul>
          <div className="ask-detail roost-told" role="group" aria-label="What it is told">
            <b>What it is told</b>
            <p className="selectable">{plan.text}</p>
            <span>Project {plan.folder}</span>
            <span>Branch {plan.branch}{plan.base && `, from ${plan.base}`}</span>
          </div>
          <HoldFeather key={plan.id} yes={`start ${who}`} confirm={link.confirm} width={featherWidth()} onYes={() => void start(plan)} />
        </>
      )}
      <Button className="wide" variant="outlined" onClick={onClose}>Not now</Button>
    </>
  );
}
