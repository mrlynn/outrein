import type { PhoneAnswers } from "../api";

/** Made-up answers from a phone, for previews. */
export const ROOST_PHONES: PhoneAnswers = {
  on: true,
  said: [
    { at: Date.UTC(2026, 11, 30, 17, 42), phone: "Robin’s iPhone", who: "Claude Code", title: "Print labels for every bed", yes: true, arrived: true },
    { at: Date.UTC(2026, 11, 30, 9, 5), phone: "Robin’s iPhone", who: "Codex", title: "Sort the seed list by sowing month", yes: false, arrived: true },
  ],
};
