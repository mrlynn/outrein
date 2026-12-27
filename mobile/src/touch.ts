import { isTauri } from "@tauri-apps/api/core";
import { openUrl } from "@tauri-apps/plugin-opener";
import { impactFeedback, notificationFeedback } from "@tauri-apps/plugin-haptics";

/** A tick under the thumb while a feather inks. Silent where there is no phone. */
export function tick(style: "light" | "medium" = "light") {
  if (isTauri()) void impactFeedback(style).catch(() => {});
}

/** A page outside the app, in the phone's browser. */
export function visit(url: string) {
  if (isTauri()) void openUrl(url).catch(() => {});
  else window.open(url, "_blank", "noreferrer");
}

export function chime() {
  if (isTauri()) void notificationFeedback("success").catch(() => {});
}
