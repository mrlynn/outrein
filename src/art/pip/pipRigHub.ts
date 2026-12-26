import { PIP_FRAME0_EYE_LIST, type PipEye } from "./pipEyes";
import {
  PIP_MOOD_EASE_MS,
  PIP_MOODS,
  PIP_WAKE_BLINK_MS,
  PIP_CURIOUS_MS,
  clampTilt,
  moodHoldsFrame,
  type PipMood,
} from "./pipMoods";
import {
  PIP_POINTER_IDLE_MS,
  blinkLid,
  breathe,
  clampPupil,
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
  mood: PipMood;
  eyes: readonly PipEye[];
  visible: boolean;
  step: number;
  nextAt: number;
  blinkAt: number;
  doubleLeft: number;
  pupil: PupilOffset[];
  shown: number;
  pupilScale: number;
  restLid: number;
  tilt: number;
  nearAt: number;
  enteredAt: number;
  slowBlink: boolean;
  wakeLeft: number;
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
  if (el.classList.contains("pip-scene") || el.dataset.scene) return true;
  const style = getComputedStyle(el);
  if (style.backgroundImage && !style.backgroundImage.includes("engraved")) return false;
  const pos = style.backgroundPosition.trim().split(/\s+/);
  const zero = (v: string | undefined) => !v || v === "0%" || v === "0px" || v === "0";
  return zero(pos[0]) && zero(pos[1] ?? pos[0]);
}

function setEye(svg: SVGSVGElement, eye: PipEye, index: number, pupil: PupilOffset, lid: number, scale: number) {
  const pupilEl = svg.querySelector(`[data-pupil="${index}"]`) as SVGElement | null;
  const lidEl = svg.querySelector(`[data-lid="${index}"]`) as SVGElement | null;
  const light = svg.querySelector(`[data-light="${index}"]`) as SVGElement | null;
  const move = `translate(${eye.cx} ${eye.cy}) scale(${scale.toFixed(3)}) translate(${-eye.cx} ${-eye.cy}) translate(${pupil.x.toFixed(2)} ${pupil.y.toFixed(2)})`;
  if (pupilEl) pupilEl.setAttribute("transform", move);
  if (light) light.setAttribute("transform", `translate(${pupil.x.toFixed(2)} ${pupil.y.toFixed(2)})`);
  if (lidEl) {
    const travel = Number(lidEl.getAttribute("data-travel") || 24);
    lidEl.setAttribute("transform", `translate(0 ${(lid * travel).toFixed(2)})`);
  }
}

function caretPoint(field: HTMLTextAreaElement) {
  const rect = field.getBoundingClientRect();
  const start = field.selectionStart ?? field.value.length;
  const before = field.value.slice(0, start);
  const lines = before.split("\n");
  const row = lines.length - 1;
  const col = lines[row]?.length ?? 0;
  const cs = getComputedStyle(field);
  const fontSize = parseFloat(cs.fontSize) || 16;
  const line = parseFloat(cs.lineHeight) || fontSize * 1.4;
  const padL = parseFloat(cs.paddingLeft) || 0;
  const padT = parseFloat(cs.paddingTop) || 0;
  const x = rect.left + padL + Math.min(col * fontSize * 0.52, Math.max(8, rect.width - 12));
  const y = rect.top + padT + row * line + line * 0.45 - field.scrollTop;
  return { x, y };
}

function gazePoint(mood: PipMood, bird: RigBird, now: number): { x: number; y: number } | null {
  const params = PIP_MOODS[mood];
  const box = bird.el.getBoundingClientRect();
  switch (params.gaze) {
    case "pointer": {
      if (!pointer || now - pointerAt > PIP_POINTER_IDLE_MS) return null;
      return pointer;
    }
    case "composer": {
      const host = document.querySelector<HTMLElement>("[data-pip-gaze='composer']");
      const field = host?.querySelector("textarea") ?? document.querySelector<HTMLTextAreaElement>("[data-pip-gaze='composer'] textarea");
      if (field) return caretPoint(field);
      if (host) {
        const r = host.getBoundingClientRect();
        return { x: r.left + r.width * 0.35, y: r.top + r.height * 0.45 };
      }
      return { x: box.left + box.width * 0.2, y: box.bottom + 36 };
    }
    case "away":
      return { x: box.left - box.width * 0.85, y: box.top - box.height * 0.95 };
    case "stream": {
      const region = document.querySelector<HTMLElement>("[data-pip-gaze='stream']");
      const driftX = Math.sin(now / 1700) * 10;
      const driftY = Math.cos(now / 2100) * 6;
      if (region) {
        const r = region.getBoundingClientRect();
        return { x: r.left + Math.min(r.width * 0.72, 220) + driftX, y: r.bottom - 10 + driftY };
      }
      return { x: box.left + box.width * 1.4 + driftX, y: box.top + box.height * 0.85 + driftY };
    }
    case "none":
      return null;
    default: {
      const exhaustive: never = params.gaze;
      return exhaustive;
    }
  }
}

function nearPointer(bird: RigBird) {
  if (!pointer) return false;
  const box = bird.el.getBoundingClientRect();
  const cx = box.left + box.width / 2;
  const cy = box.top + box.height / 2;
  const reach = Math.max(bird.size * 1.55, 72);
  return Math.hypot(pointer.x - cx, pointer.y - cy) <= reach;
}

function liveMood(bird: RigBird, now: number): PipMood {
  if (bird.mood !== "idle" && bird.mood !== "listening") {
    bird.nearAt = 0;
    return bird.mood;
  }
  if (nearPointer(bird)) {
    if (!bird.nearAt) bird.nearAt = now;
    if (now - bird.nearAt >= PIP_CURIOUS_MS) return "curious";
  } else bird.nearAt = 0;
  return bird.mood;
}

function scheduleBlink(bird: RigBird, now: number, mood: PipMood) {
  const params = PIP_MOODS[mood];
  if (params.blink <= 0) {
    bird.nextAt = now + 60_000;
    return;
  }
  const plan = nextBlink(bird.seedId, bird.step++, params.blink);
  bird.doubleLeft = plan.double ? 1 : 0;
  bird.nextAt = now + plan.wait;
}

function enterMood(bird: RigBird, mood: PipMood, now: number) {
  bird.enteredAt = now;
  bird.slowBlink = mood === "thinking";
  bird.wakeLeft = mood === "waking" ? 2 : 0;
  bird.blinkAt = 0;
  bird.doubleLeft = 0;
  if (mood === "thinking") bird.nextAt = now + 220;
  else if (mood === "waking") bird.nextAt = now + 320;
  else scheduleBlink(bird, now, mood);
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
  for (const bird of birds.values()) {
    if (!bird.visible) {
      bird.svg.style.opacity = "0";
      bird.el.style.removeProperty("transform");
      continue;
    }
    const mood = liveMood(bird, now);
    const params = PIP_MOODS[mood];
    const hold = bird.el.hasAttribute("data-pip-hold") || moodHoldsFrame(mood);
    const live = hold ? true : frontIdle(bird.el);
    bird.shown = ease(bird.shown, live && (hold || frontIdle(bird.el)) ? 1 : 0, dt, 80);
    if (hold && !frontIdle(bird.el) && moodHoldsFrame(bird.mood)) {
      bird.shown = ease(bird.shown, 1, dt, 80);
    }
    bird.svg.style.opacity = bird.shown.toFixed(3);
    bird.svg.dataset.mood = mood;
    if (bird.shown < 0.02) {
      bird.el.style.removeProperty("transform");
      continue;
    }
    const blinkMs = params.blinkMs;
    if (now >= bird.nextAt && bird.blinkAt === 0) {
      bird.blinkAt = now;
      if (bird.wakeLeft > 0) {
        bird.doubleLeft = bird.wakeLeft - 1;
        bird.wakeLeft = 0;
        bird.nextAt = now + 60_000;
      } else if (bird.slowBlink) {
        bird.slowBlink = false;
        bird.doubleLeft = 0;
        scheduleBlink(bird, now, mood);
      } else {
        const plan = nextBlink(bird.seedId, bird.step++, Math.max(params.blink, 0.01));
        bird.doubleLeft = plan.double ? 1 : 0;
        bird.nextAt = now + plan.wait;
      }
    }
    let blink = document.documentElement.dataset.pipBlink === "1" ? 1 : 0;
    if (!blink && bird.blinkAt) {
      const elapsed = now - bird.blinkAt;
      blink = blinkLid(elapsed, blinkMs);
      if (elapsed >= blinkMs) {
        if (bird.doubleLeft) {
          bird.doubleLeft -= 1;
          bird.blinkAt = now + 70;
        } else bird.blinkAt = 0;
      }
    }
    let restTarget = params.lid;
    if (mood === "waking" && bird.wakeLeft === 0 && bird.blinkAt === 0 && now - bird.enteredAt > 320 + PIP_WAKE_BLINK_MS * 2 + 90) {
      restTarget = 0;
    }
    bird.restLid = ease(bird.restLid, restTarget, dt, PIP_MOOD_EASE_MS);
    bird.pupilScale = ease(bird.pupilScale, params.pupil, dt, PIP_MOOD_EASE_MS);
    let tiltTarget = params.tilt;
    if (mood === "curious" && pointer) {
      const box = bird.el.getBoundingClientRect();
      const dx = pointer.x - (box.left + box.width / 2);
      tiltTarget = clampTilt(Math.max(-1, Math.min(1, dx / 90)) * 2.8);
    } else tiltTarget = clampTilt(tiltTarget);
    bird.tilt = ease(bird.tilt, tiltTarget, dt, PIP_MOOD_EASE_MS);
    const lid = Math.max(bird.restLid, blink);
    const box = bird.el.getBoundingClientRect();
    const look = gazePoint(mood, bird, now);
    bird.eyes.forEach((eye, i) => {
      const raw = look ? lookOffset(eye, box, look) : { x: 0, y: 0 };
      const boost = params.gaze === "pointer" || params.gaze === "none" ? 1 : 1.35;
      const target = clampPupil(raw.x * boost, raw.y * boost, eye);
      const cur = bird.pupil[i] ?? { x: 0, y: 0 };
      bird.pupil[i] = { x: ease(cur.x, target.x, dt, PIP_MOOD_EASE_MS), y: ease(cur.y, target.y, dt, PIP_MOOD_EASE_MS) };
      setEye(bird.svg, eye, i, bird.pupil[i], lid, bird.pupilScale);
    });
    if (live && bird.shown > 0.2) {
      const breath = breathe(now, params.breatheMs);
      bird.el.style.transform = `translateY(${breath.y.toFixed(2)}%) scale(${breath.scale.toFixed(4)}) rotate(${bird.tilt.toFixed(2)}deg)`;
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

export function subscribePipRig(bird: Omit<RigBird, "step" | "nextAt" | "blinkAt" | "doubleLeft" | "pupil" | "shown" | "pupilScale" | "restLid" | "tilt" | "nearAt" | "enteredAt" | "slowBlink" | "wakeLeft" | "visible" | "eyes"> & { eyes?: readonly PipEye[] }) {
  const now = performance.now();
  const eyes = bird.eyes ?? PIP_FRAME0_EYE_LIST;
  const next: RigBird = {
    ...bird,
    eyes,
    visible: true,
    step: 1,
    nextAt: now + nextBlink(bird.seedId, 0, PIP_MOODS[bird.mood].blink || 1).wait,
    blinkAt: 0,
    doubleLeft: 0,
    pupil: eyes.map(() => ({ x: 0, y: 0 })),
    shown: 0,
    pupilScale: PIP_MOODS[bird.mood].pupil,
    restLid: PIP_MOODS[bird.mood].lid,
    tilt: 0,
    nearAt: 0,
    enteredAt: now,
    slowBlink: bird.mood === "thinking",
    wakeLeft: bird.mood === "waking" ? 2 : 0,
  };
  enterMood(next, bird.mood, now);
  birds.set(bird.id, next);
  const io = typeof IntersectionObserver === "undefined" ? null : new IntersectionObserver(([entry]) => {
    const current = birds.get(bird.id);
    if (!current) return;
    current.visible = !!entry?.isIntersecting;
    if (!current.visible) {
      current.svg.style.opacity = "0";
      current.el.style.removeProperty("transform");
    }
  }, { threshold: 0.01 });
  io?.observe(bird.el);
  listen();
  startLoop();
  return () => {
    io?.disconnect();
    birds.delete(bird.id);
    bird.el.style.removeProperty("transform");
    if (!birds.size) {
      stopLoop();
      unlisten();
    }
  };
}

export function setPipRigMood(id: string, mood: PipMood) {
  const bird = birds.get(id);
  if (!bird || bird.mood === mood) return;
  bird.mood = mood;
  enterMood(bird, mood, performance.now());
}

export function pipRigBirdCount() {
  return birds.size;
}

export function pipRigOnscreenCount() {
  let n = 0;
  for (const bird of birds.values()) if (bird.visible) n += 1;
  return n;
}

export function pipRigBirdMood(seedPrefix: string): PipMood | undefined {
  for (const bird of birds.values()) {
    if (bird.seedId.startsWith(seedPrefix)) return bird.mood;
  }
  return undefined;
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
