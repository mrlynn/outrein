import type { PhoneAnswers } from "../api";

/** Made-up doings of a phone, for previews. */
export const ROOST_PHONES: PhoneAnswers = {
  on: true,
  starts: true,
  said: [
    { did: "start", at: Date.UTC(2026, 11, 30, 18, 10), phone: "Robin’s iPhone", who: "Codex", title: "Show which beds need water", yes: true, arrived: true },
    { did: "", at: Date.UTC(2026, 11, 30, 17, 42), phone: "Robin’s iPhone", who: "Claude Code", title: "Print labels for every bed", yes: true, arrived: true },
    { did: "", at: Date.UTC(2026, 11, 30, 9, 5), phone: "Robin’s iPhone", who: "Codex", title: "Sort the seed list by sowing month", yes: false, arrived: true },
  ],
};
