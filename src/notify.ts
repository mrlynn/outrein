/** macOS notifications for replies that finish while the person is elsewhere. */

const NOTIFY_KEY = "openharness.notifyWhenDone";

export function notifyEnabled(): boolean {
  return localStorage.getItem(NOTIFY_KEY) !== "false";
}

export function setNotifyEnabled(on: boolean) {
  localStorage.setItem(NOTIFY_KEY, String(on));
}

/** The first line of a reply, cut to fit a notification. */
export function notificationBody(reply: string): string {
  const text = reply
    .replace(/<think>[\s\S]*?(<\/think>|$)/g, "")
    .replace(/[`*_#>]/g, "")
    .replace(/\s+/g, " ")
    .trim();
  return text.length > 140 ? `${text.slice(0, 139)}…` : text;
}

/** Shows a notification, asking for permission the first time. Quietly does nothing outside the app. */
export async function notify(title: string, body: string): Promise<void> {
  if (!("__TAURI_INTERNALS__" in window)) return;
  try {
    const n = await import("@tauri-apps/plugin-notification");
    let granted = await n.isPermissionGranted();
    if (!granted) granted = (await n.requestPermission()) === "granted";
    if (granted) n.sendNotification({ title, body });
  } catch {
    // A notification is a nicety; never let it break a run.
  }
}
