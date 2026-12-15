// Links to anything outside the app open in the person's default browser.
// Without this, clicking a link in a reply (say, a dev server on
// localhost:3002) would replace the OpenHarness window with that page.
import { openUrl } from "@tauri-apps/plugin-opener";

const EXTERNAL = /^(https?|mailto|tel):/i;

/** The href to hand to the system, or null if the app should keep it. */
export function externalHref(href: string | null | undefined, base: string = window.location.href): string | null {
  if (!href || href.startsWith("#")) return null;
  let url: URL;
  try {
    url = new URL(href, base);
  } catch {
    return null;
  }
  if (!EXTERNAL.test(url.protocol)) return null;
  const here = new URL(base);
  if (url.protocol.startsWith("http") && url.origin === here.origin) return null;
  return url.href;
}

/** Sends external link clicks and window.open calls to the default browser. */
export function installExternalLinks(open: (url: string) => Promise<unknown> = openUrl): () => void {
  const onClick = (e: MouseEvent) => {
    if (e.defaultPrevented || e.button > 1) return;
    const target = e.target as Element | null;
    const a = target?.closest?.("a[href]") as HTMLAnchorElement | null;
    if (!a) return;
    const href = externalHref(a.getAttribute("href"));
    if (!href) return;
    e.preventDefault();
    void open(href).catch(() => {});
  };
  const original = window.open;
  window.open = ((url?: string | URL, ...rest: unknown[]) => {
    const href = externalHref(url == null ? null : String(url));
    if (href) {
      void open(href).catch(() => {});
      return null;
    }
    return original.call(window, url, ...(rest as [string?, string?]));
  }) as typeof window.open;
  document.addEventListener("click", onClick);
  document.addEventListener("auxclick", onClick);
  return () => {
    document.removeEventListener("click", onClick);
    document.removeEventListener("auxclick", onClick);
    window.open = original;
  };
}
