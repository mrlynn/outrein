/**
 * Pip's natural voice. The app downloads it and says how it goes, so Settings
 * and the conversation screen show the same.
 */
import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { api, type NaturalVoice } from "../api";
import { setChosenVoice } from "./speak";

const DECLINED_KEY = "outrein.naturalVoiceDeclined";

/** It only speaks English so far. */
export const speaksMine = (language = navigator.language) => /^en\b/i.test(language);

export const naturalVoice = {
  /** Whoever gets it wants to hear it, so an earlier choice makes way. */
  async get() {
    setChosenVoice(null);
    await api.speakNaturalGet();
  },
  declined: () => localStorage.getItem(DECLINED_KEY) === "true",
  decline: () => localStorage.setItem(DECLINED_KEY, "true"),
};

/** Where it stands, or null when there is nothing to offer here. */
export function useNaturalVoice(): NaturalVoice | null {
  const [now, setNow] = useState<NaturalVoice | null>(null);
  useEffect(() => {
    if (!speaksMine()) return;
    let news = false;
    api
      .speakNatural()
      // An event that came first is newer than this answer.
      .then((n) => !news && setNow(n))
      .catch(() => {});
    const off = listen<NaturalVoice>("speak-natural", (e) => {
      news = true;
      setNow(e.payload);
      // Outside the app there is nobody to listen to.
    }).catch(() => () => {});
    return () => void off.then((f) => f());
  }, []);
  return now?.unavailable ? null : now;
}
