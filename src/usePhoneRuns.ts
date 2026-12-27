import { useEffect, useRef } from "react";
import { listen } from "@tauri-apps/api/event";
import type { ChatEvent } from "./api";

type PhoneRun =
  | { chat: string; is: "start" }
  | { chat: string; is: "event"; event: ChatEvent }
  | { chat: string; is: "end"; error: string | null };

type Follow = (chat: string, start: (on: (ev: ChatEvent) => void) => Promise<void>) => Promise<unknown>;

/** Shows a message sent from the person's phone as it is answered, like one sent here. */
export function usePhoneRuns(follow: Follow, changed: () => void) {
  const now = useRef({ follow, changed });
  now.current = { follow, changed };
  useEffect(() => {
    const runs = new Map<string, { on: (ev: ChatEvent) => void; end: (error: string | null) => void }>();
    const unlisten = listen<PhoneRun>("phone-run", ({ payload: run }) => {
      if (run.is === "start") {
        void now.current.follow(
          run.chat,
          (on) =>
            new Promise<void>((resolve, reject) => {
              runs.set(run.chat, { on, end: (error) => (error ? reject(error) : resolve()) });
            }),
        ).finally(() => now.current.changed());
        now.current.changed();
        return;
      }
      const going = runs.get(run.chat);
      if (run.is === "event") going?.on(run.event);
      else {
        runs.delete(run.chat);
        going?.end(run.error);
      }
    });
    // Outside the app (tests, browser preview) there is nothing to listen to.
    unlisten.catch(() => {});
    return () => {
      unlisten.then((f) => f()).catch(() => {});
    };
  }, []);
}
