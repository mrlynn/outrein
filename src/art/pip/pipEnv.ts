type Listener = () => void;

const listeners = new Set<Listener>();
let watching = false;
let observer: MutationObserver | null = null;

function reducedMotion() {
  return typeof window !== "undefined" && (
    !!window.matchMedia?.("(prefers-reduced-motion: reduce)").matches
    || document.documentElement.dataset.pipMotion === "reduce"
  );
}

function quiet() {
  return typeof document !== "undefined" && (
    document.hidden || document.documentElement.dataset.pipWindow === "blurred"
  );
}

function emit() {
  listeners.forEach((fn) => fn());
}

function onBlur() {
  document.documentElement.dataset.pipWindow = "blurred";
  emit();
}

function onFocus() {
  delete document.documentElement.dataset.pipWindow;
  emit();
}

function watch() {
  if (watching || typeof window === "undefined") return;
  watching = true;
  const mq = window.matchMedia?.("(prefers-reduced-motion: reduce)");
  mq?.addEventListener?.("change", emit);
  document.addEventListener("visibilitychange", emit);
  window.addEventListener("blur", onBlur);
  window.addEventListener("focus", onFocus);
  observer = new MutationObserver(emit);
  observer.observe(document.documentElement, { attributes: true, attributeFilter: ["data-pip-motion", "data-pip-window"] });
}

function unwatch() {
  if (!watching || listeners.size) return;
  watching = false;
  const mq = window.matchMedia?.("(prefers-reduced-motion: reduce)");
  mq?.removeEventListener?.("change", emit);
  document.removeEventListener("visibilitychange", emit);
  window.removeEventListener("blur", onBlur);
  window.removeEventListener("focus", onFocus);
  observer?.disconnect();
  observer = null;
}

export function pipEnv() {
  return { reducedMotion: reducedMotion(), quiet: quiet(), hidden: typeof document !== "undefined" && document.hidden };
}

export function subscribePipEnv(fn: Listener) {
  listeners.add(fn);
  watch();
  return () => {
    listeners.delete(fn);
    unwatch();
  };
}
