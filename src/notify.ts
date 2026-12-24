/** macOS notifications for replies that finish while the person is elsewhere. */

const NOTIFY_KEY = "outrein.notifyWhenDone";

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

export interface NotifyTarget {
  activityId?: string;
  chatId?: string | null;
  kind?: string;
}

type OpenFn = (target: NotifyTarget) => void;
let openFromNotice: OpenFn | null = null;
let listening = false;

/** Shows a notification, asking for permission the first time. Quietly does nothing outside the app. */
export async function notify(title: string, body: string, target?: NotifyTarget): Promise<void> {
  if (!("__TAURI_INTERNALS__" in window)) return;
  try {
    const n = await import("@tauri-apps/plugin-notification");
    let granted = await n.isPermissionGranted();
    if (!granted) granted = (await n.requestPermission()) === "granted";
    if (granted) n.sendNotification({ title, body, extra: target ? { ...target } : undefined });
  } catch {
    // A notification is a nicety; never let it break a run.
  }
}

/** Opens the result when the person clicks a notification. Does not run on its own. */
export async function listenForNoticeOpen(open: OpenFn): Promise<() => void> {
  openFromNotice = open;
  if (!("__TAURI_INTERNALS__" in window) || listening) {
    return () => {
      if (openFromNotice === open) openFromNotice = null;
    };
  }
  listening = true;
  try {
    const n = await import("@tauri-apps/plugin-notification");
    const listener = await n.onAction((event) => {
      const extra = (event.notification?.extra ?? {}) as NotifyTarget;
      openFromNotice?.(extra);
    });
    return () => {
      listener.unregister();
      listening = false;
      if (openFromNotice === open) openFromNotice = null;
    };
  } catch {
    listening = false;
    return () => {};
  }
}
