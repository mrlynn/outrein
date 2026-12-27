import { isTauri } from "@tauri-apps/api/core";
import { impactFeedback, notificationFeedback } from "@tauri-apps/plugin-haptics";

/** A tick under the thumb while a feather inks. Silent where there is no phone. */
export function tick(style: "light" | "medium" = "light") {
  if (isTauri()) void impactFeedback(style).catch(() => {});
}

export function chime() {
  if (isTauri()) void notificationFeedback("success").catch(() => {});
}
