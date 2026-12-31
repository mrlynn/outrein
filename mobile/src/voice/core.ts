import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

/** What the phone tells while its microphone is open. `Heard` in mobile/src-tauri/src/voice.rs. */
export type Heard = { is: "words"; text: string } | { is: "level"; level: number } | { is: "over"; why: string | null };

/** The phone's microphone and its sound. A browser and a test have their own. */
export interface Voice {
  /** Whether this phone can do any of it. */
  can(): Promise<boolean>;
  /** Opens the microphone. Throws the reason when it can't. */
  listen(): Promise<void>;
  /** Closes it, and gives back the words. */
  done(): Promise<string>;
  cancel(): Promise<void>;
  hear(heard: (h: Heard) => void): Promise<unknown>;
  /** Has the Mac make the sound of a sentence. */
  fetch(id: string, text: string, voice: string): Promise<void>;
  /** Plays it, until it is over or was stopped. */
  play(id: string): Promise<void>;
  /** The phone's own voice, likewise. */
  speak(text: string, language: string): Promise<void>;
  quiet(): Promise<void>;
}

const phone: Voice = {
  can: () => invoke("voice_can"),
  listen: () => invoke("voice_listen"),
  done: () => invoke("voice_done"),
  cancel: () => invoke("voice_cancel"),
  hear: (heard) => listen<Heard>("voice", (e) => heard(e.payload)),
  fetch: (id, text, voice) => invoke("voice_fetch", { id, text, voice }),
  play: (id) => invoke("voice_play", { id }),
  speak: (text, language) => invoke("voice_speak", { text, language }),
  quiet: () => invoke("voice_quiet"),
};

const SAID = "Can you plan the south bed for March, and tell me what goes in first?".split(" ");

/** Nobody listens in a browser. It shows how it looks. */
function paper(): Voice {
  let heard: (h: Heard) => void = () => {};
  let timer = 0;
  let words = 0;
  let hush = () => {};
  const text = () => SAID.slice(0, words).join(" ");
  const say = (what: string) =>
    new Promise<void>((over) => {
      hush();
      const t = window.setTimeout(over, what.length * 60);
      hush = () => (clearTimeout(t), over());
    });
  return {
    can: async () => true,
    async listen() {
      let n = (words = 0);
      timer = window.setInterval(() => {
        const on = words < SAID.length;
        heard({ is: "level", level: on ? 0.35 + 0.6 * Math.abs(Math.sin(++n * 0.9)) : 0.04 });
        if (on && n % 3 === 0) heard({ is: "words", text: (words++, text()) });
      }, 100);
    },
    async done() {
      clearInterval(timer);
      return text();
    },
    async cancel() {
      clearInterval(timer);
    },
    hear: async (f) => (heard = f),
    fetch: async () => {
      throw new Error("no Mac");
    },
    play: async () => {},
    speak: say,
    quiet: async () => hush(),
  };
}

export const voice: Voice = isTauri() ? phone : paper();
