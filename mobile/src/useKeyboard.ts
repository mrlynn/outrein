import { useEffect } from "react";

/**
 * Keeps the app exactly as tall as the part of the screen the keyboard leaves.
 * iOS slides the whole page up instead of making it smaller, so we follow the
 * visual viewport and put the page back (tauri-apps/tauri#9907).
 */
export function useKeyboard() {
  useEffect(() => {
    const view = window.visualViewport;
    const root = document.documentElement;
    const fit = () => {
      const height = view?.height ?? window.innerHeight;
      root.style.setProperty("--app-h", `${height}px`);
      root.style.setProperty("--app-y", `${view?.offsetTop ?? 0}px`);
      root.toggleAttribute("data-typing", window.innerHeight - height > 120);
      if (window.scrollY) window.scrollTo(0, 0);
    };
    fit();
    view?.addEventListener("resize", fit);
    view?.addEventListener("scroll", fit);
    window.addEventListener("resize", fit);
    return () => {
      view?.removeEventListener("resize", fit);
      view?.removeEventListener("scroll", fit);
      window.removeEventListener("resize", fit);
    };
  }, []);
}
