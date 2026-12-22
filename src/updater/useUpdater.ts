import { useCallback, useEffect, useRef, useState } from "react";
import { isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { api } from "../api";
import { friendlyError, restartBlock, type CheckResult } from "./logic";

const IDLE: CheckResult = {
  status: "upToDate",
  currentVersion: "",
  version: null,
  notes: null,
  downloaded: false,
  message: null,
};

/** Window-side update state. Headless never mounts this. */
export function useUpdater(agentBusy: boolean) {
  const [result, setResult] = useState<CheckResult>(IDLE);
  const [sheetOpen, setSheetOpen] = useState(false);
  const [notice, setNotice] = useState<{ title: string; message: string } | null>(null);
  const [busyMessage, setBusyMessage] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [working, setWorking] = useState(false);
  const agentBusyRef = useRef(agentBusy);
  agentBusyRef.current = agentBusy;

  const apply = useCallback((next: CheckResult) => {
    setResult(next);
    if (next.status === "ready" || next.status === "available") setError(null);
  }, []);

  useEffect(() => {
    if (!isTauri()) return;
    const unlisten = listen<CheckResult>("updater", (e) => apply(e.payload));
    return () => {
      unlisten.then((f) => f()).catch(() => {});
    };
  }, [apply]);

  const check = useCallback(
    async (manual: boolean) => {
      if (!isTauri()) {
        if (manual) setNotice({ title: "Check for Updates", message: "Updates are checked in the Mac app." });
        return;
      }
      setWorking(true);
      setError(null);
      try {
        const next = await api.checkForUpdate(manual);
        apply(next);
        if (!manual) return;
        if (next.status === "upToDate") {
          setNotice({ title: "You're up to date", message: next.message ?? `Outrein ${next.currentVersion} is the latest version.` });
        } else if (next.status === "available" || next.status === "ready") {
          setSheetOpen(true);
        } else {
          setNotice({
            title: "Couldn't check for updates",
            message: next.message ?? friendlyError("check failed"),
          });
        }
      } catch (e) {
        const message = friendlyError(String(e));
        if (manual) setNotice({ title: "Couldn't check for updates", message });
      } finally {
        setWorking(false);
      }
    },
    [apply],
  );

  const download = useCallback(async () => {
    if (!isTauri()) return;
    setWorking(true);
    setError(null);
    try {
      apply(await api.downloadUpdate());
    } catch (e) {
      setError(friendlyError(String(e)));
    } finally {
      setWorking(false);
    }
  }, [apply]);

  const restart = useCallback(async () => {
    if (!isTauri()) return;
    setWorking(true);
    setError(null);
    try {
      if (agentBusyRef.current) {
        setBusyMessage(restartBlock({ agent: true, download: false, ratchet: false }));
        return;
      }
      const remote = await api.updaterBusy();
      if (remote.busy) {
        setBusyMessage(remote.message ?? "Outrein is still working. Restart when it finishes.");
        return;
      }
      setBusyMessage(null);
      await api.installUpdate();
    } catch (e) {
      const text = String(e);
      if (/reply|downloading|Ratchet/i.test(text)) setBusyMessage(text.replace(/^Error:\s*/, ""));
      else setError(friendlyError(text));
    } finally {
      setWorking(false);
    }
  }, []);

  return {
    result,
    sheetOpen,
    setSheetOpen,
    notice,
    setNotice,
    busyMessage,
    error,
    working,
    check,
    download,
    restart,
    indicator:
      result.status === "ready" || result.downloaded
        ? "Update ready"
        : result.status === "available"
          ? "Update available"
          : null,
  };
}
