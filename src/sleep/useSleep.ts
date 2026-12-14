import { useCallback, useEffect, useRef, useState } from "react";
import { isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { api, type SleepStatus } from "../api";

export const AWAKE: SleepStatus = {
  state: "awake",
  nightId: null,
  startedAt: null,
  stage: null,
  detail: null,
  n: null,
  of: null,
  hypnogram: [],
  projects: [],
  waitingFor: 0,
  lastNight: null,
  note: null,
};

/**
 * Follows the app's sleep: the status the `sleep-state` event sends, and the
 * Morning review count for the sidebar badge. `onWoke` gets the night that
 * just ended, so the app can open its journal page.
 */
export function useSleep(onWoke?: (nightId: string | null, note: string | null) => void) {
  const [status, setStatus] = useState<SleepStatus>(AWAKE);
  const [pending, setPending] = useState(0);
  const last = useRef<SleepStatus["state"]>("awake");
  const woke = useRef(onWoke);
  woke.current = onWoke;

  const refreshPending = useCallback(() => {
    if (!isTauri()) return;
    void api.sleepPendingCount().then(setPending).catch(() => {});
  }, []);

  useEffect(() => {
    if (!isTauri()) return;
    void api
      .sleepStatus()
      .then((s) => {
        last.current = s.state;
        setStatus(s);
      })
      .catch(() => {});
    refreshPending();
    const off = listen<SleepStatus>("sleep-state", (e) => {
      const before = last.current;
      last.current = e.payload.state;
      setStatus(e.payload);
      if (before !== "awake" && e.payload.state === "awake") {
        refreshPending();
        woke.current?.(e.payload.lastNight, e.payload.note);
      }
    });
    return () => {
      off.then((f) => f()).catch(() => {});
    };
  }, [refreshPending]);

  const wake = useCallback(() => {
    setStatus((s) => (s.state === "awake" ? s : { ...s, state: "waking" }));
    void api.wakeUp().catch(() => {});
  }, []);

  return { status, setStatus, pending, refreshPending, wake };
}
