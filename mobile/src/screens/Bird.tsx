import { AssistantBird } from "../../../src/art/AssistantBird";
import { Pip, type PipState } from "../../../src/art/pip/Pip";
import type { Assistant } from "../link/link";

/** Pip, or the assistant that answers instead. */
export function Bird({ who, size, state, id }: { who?: Assistant | null; size: number; state?: PipState; id?: string }) {
  return who
    ? <AssistantBird who={{ ...who, look: who.look ?? undefined, icon: who.icon ?? undefined }} size={size} mood={state} />
    : <Pip size={size} state={state} id={id} still={size < 60} />;
}
