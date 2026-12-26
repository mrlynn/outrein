import { PIP_FRAME0_EYE_LIST } from "./pipEyes";
import {
  PIP_BLINK_MS,
  PIP_POINTER_IDLE_MS,
  blinkLid,
  breathe,
  ease,
  lookOffset,
  nextBlink,
  type PupilOffset,
} from "./pipRigMath";

export interface RigBird {
  id: string;
  seedId: string;
  el: HTMLElement;
  svg: SVGSVGElement;
  size: number;
  step: number;
  nextAt: number;
  blinkAt: number;
  doubleLeft: number;
  pupil: PupilOffset[];
  shown: number;
}

const birds = new Map<string, RigBird>();
let raf = 0;
let listening = false;
let pointer: { x: number; y: number } | null = null;
let pointerAt = 0;
let lastTick = 0;
let frames = 0;

function reducedMotion() {
  return !!window.matchMedia?.("(prefers-reduced-motion: reduce)").matches
    || document.documentElement.dataset.pipMotion === "reduce";
}

function pageQuiet() {
  return document.hidden || document.documentElement.dataset.pipWindow === "blurred";
}

function frontIdle(el: HTMLElement) {
  const style = getComputedStyle(el);
  if (style.backgroundImage && !style.backgroundImage.includes("engraved")) return false;
  const pos = style.backgroundPosition.trim().split(/\s+/);
  const zero = (v: string | undefined) => !v || v === "0%" || v === "0px" || v === "0";
  return zero(pos[0]) && zero(pos[1] ?? pos[0]);
}

function setEye(svg: SVGSVGElement, index: number, pupil: PupilOffset, lid: number) {
  const pupilEl = svg.querySelector(`[data-pupil="${index}"]`) as SVGElement | null;
  const lidEl = svg.querySelector(`[data-lid="${index}"]`) as SVGElement | null;
  const light = svg.querySelector(`[data-light="${index}"]`) as SVGElement | null;
  if (pupilEl) pupilEl.setAttribute("transform", `translate(${pupil.x.toFixed(2)} ${pupil.y.toFixed(2)})`);
  if (light) light.setAttribute("transform", `translate(${pupil.x.toFixed(2)} ${pupil.y.toFixed(2)})`);
  if (lidEl) {
    const travel = Number(lidEl.getAttribute("data-travel") || 24);
    lidEl.setAttribute("transform", `translate(0 ${(lid * travel).toFixed(2)})`);
  }
}

function tick(now: number) {
  raf = 0;
  if (!birds.size || pageQuiet() || reducedMotion()) {
    stopLoop();
    return;
  }
  const dt = lastTick ? Math.min(48, now - lastTick) : 16;
  lastTick = now;
  frames += 1;
  const idlePointer = !pointer || now - pointerAt > PIP_POINTER_IDLE_MS;
  for (const bird of birds.values()) {
    const live = frontIdle(bird.el);
    bird.shown = ease(bird.shown, live ? 1 : 0, dt, 80);
    bird.svg.style.opacity = bird.shown.toFixed(3);
    if (bird.shown < 0.02) {
      bird.el.style.removeProperty("transform");
      continue;
    }
    if (now >= bird.nextAt && bird.blinkAt === 0) {
      bird.blinkAt = now;
      const plan = nextBlink(bird.seedId, bird.step++);
      bird.doubleLeft = plan.double ? 1 : 0;
      bird.nextAt = now + plan.wait;
    }
    let lid = document.documentElement.dataset.pipBlink === "1" ? 1 : 0;
    if (!lid && bird.blinkAt) {
      const elapsed = now - bird.blinkAt;
      lid = blinkLid(elapsed);
      if (elapsed >= PIP_BLINK_MS) {
        if (bird.doubleLeft) {
          bird.doubleLeft = 0;
          bird.blinkAt = now + 70;
        } else bird.blinkAt = 0;
      }
    }
    const box = bird.el.getBoundingClientRect();
    PIP_FRAME0_EYE_LIST.forEach((eye, i) => {
      const target = idlePointer ? { x: 0, y: 0 } : lookOffset(eye, box, pointer);
      const cur = bird.pupil[i] ?? { x: 0, y: 0 };
      bird.pupil[i] = { x: ease(cur.x, target.x, dt), y: ease(cur.y, target.y, dt) };
      setEye(bird.svg, i, bird.pupil[i], lid);
    });
    if (bird.el.classList.contains("engraved-idle") && live) {
      const breath = breathe(now);
      bird.el.style.transform = `translateY(${breath.y.toFixed(2)}%) scale(${breath.scale.toFixed(4)})`;
    } else bird.el.style.removeProperty("transform");
  }
  raf = requestAnimationFrame(tick);
}

function startLoop() {
  if (raf || !birds.size || pageQuiet() || reducedMotion()) return;
  lastTick = 0;
  raf = requestAnimationFrame(tick);
}

function stopLoop() {
  if (raf) cancelAnimationFrame(raf);
  raf = 0;
  lastTick = 0;
  for (const bird of birds.values()) {
    bird.svg.style.opacity = "0";
    bird.el.style.removeProperty("transform");
  }
}

function onPointer(event: PointerEvent) {
  pointer = { x: event.clientX, y: event.clientY };
  pointerAt = performance.now();
}

function onPointerLeave() {
  pointer = null;
}

function onVis() {
  if (pageQuiet() || reducedMotion()) stopLoop();
  else startLoop();
}

function onBlur() {
  document.documentElement.dataset.pipWindow = "blurred";
  stopLoop();
}

function onFocus() {
  delete document.documentElement.dataset.pipWindow;
  startLoop();
}

function listen() {
  if (listening) return;
  listening = true;
  window.addEventListener("pointermove", onPointer, { passive: true });
  window.addEventListener("pointerleave", onPointerLeave);
  document.addEventListener("visibilitychange", onVis);
  window.addEventListener("blur", onBlur);
  window.addEventListener("focus", onFocus);
}

function unlisten() {
  if (!listening) return;
  listening = false;
  window.removeEventListener("pointermove", onPointer);
  window.removeEventListener("pointerleave", onPointerLeave);
  document.removeEventListener("visibilitychange", onVis);
  window.removeEventListener("blur", onBlur);
  window.removeEventListener("focus", onFocus);
}

export function subscribePipRig(bird: Omit<RigBird, "step" | "nextAt" | "blinkAt" | "doubleLeft" | "pupil" | "shown">) {
  const plan = nextBlink(bird.seedId, 0);
  birds.set(bird.id, {
    ...bird,
    step: 1,
    nextAt: performance.now() + plan.wait,
    blinkAt: 0,
    doubleLeft: 0,
    pupil: PIP_FRAME0_EYE_LIST.map(() => ({ x: 0, y: 0 })),
    shown: 0,
  });
  listen();
  startLoop();
  return () => {
    birds.delete(bird.id);
    bird.el.style.removeProperty("transform");
    if (!birds.size) {
      stopLoop();
      unlisten();
    }
  };
}

export function pipRigBirdCount() {
  return birds.size;
}

export function pipRigListening() {
  return listening;
}

export function pipRigFrames() {
  return frames;
}

export function resetPipRigHub() {
  birds.clear();
  stopLoop();
  unlisten();
  pointer = null;
  frames = 0;
}
