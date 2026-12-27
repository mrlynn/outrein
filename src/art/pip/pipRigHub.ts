import { PIP_FRAME0_EYE_LIST, type PipEye } from "./pipEyes";
import {
  PIP_MOOD_EASE_MS,
  PIP_MOODS,
  PIP_WAKE_BLINK_MS,
  PIP_CURIOUS_MS,
  clampTilt,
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
import {
  PIP_TAIL_FLICK_MS,
  PIP_WING_RUFFLE_MS,
  fillOpacity,
  lookAmount,
  moodPartTargets,
  pipRigEyesLive,
  nextWingRuffle,
  tailFlickAngle,
  wingRuffleAllowed,
  wingRuffleAngle,
} from "./pipLayerMotion";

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
  layered: boolean;
  headTurn: number;
  headTilt: number;
  wing: number;
  tail: number;
  breath: number;
  ruffleStep: number;
  ruffleAt: number;
  ruffleStart: number;
  tailStart: number;
}

const birds = new Map<string, RigBird>();
const ruffleWatchers = new Set<(seedId: string) => void>();
let raf = 0;
let listening = false;
let pointer: { x: number; y: number } | null = null;
let pointerAt = 0;
let lastTick = 0;
let frames = 0;

function noteRuffle(seedId: string) {
  for (const watch of ruffleWatchers) watch(seedId);
}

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

/** Writes only what changed. WebKit inks the whole head again after every write, even one that says the same. */
function move(el: SVGElement | null, transform: string) {
  if (el && el.getAttribute("transform") !== transform) el.setAttribute("transform", transform);
}

function setEye(svg: SVGSVGElement, eye: PipEye, index: number, pupil: PupilOffset, lid: number, scale: number) {
  const pupilEl = svg.querySelector(`[data-pupil="${index}"]`) as SVGElement | null;
  const lidEl = svg.querySelector(`[data-lid="${index}"]`) as SVGElement | null;
  const light = svg.querySelector(`[data-light="${index}"]`) as SVGElement | null;
  move(pupilEl, `translate(${eye.cx} ${eye.cy}) scale(${scale.toFixed(3)}) translate(${-eye.cx} ${-eye.cy}) translate(${pupil.x.toFixed(2)} ${pupil.y.toFixed(2)})`);
  move(light, `translate(${pupil.x.toFixed(2)} ${pupil.y.toFixed(2)})`);
  const travel = Number(lidEl?.getAttribute("data-travel") || 24);
  move(lidEl, `translate(0 ${(lid * travel).toFixed(2)})`);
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
      restLayers(bird);
      continue;
    }
    const mood = liveMood(bird, now);
    const params = PIP_MOODS[mood];
    const hold = bird.el.hasAttribute("data-pip-hold");
    const idleDrawing = frontIdle(bird.el);
    const live = pipRigEyesLive(hold, bird.layered, idleDrawing);
    bird.shown = ease(bird.shown, live ? 1 : 0, dt, 80);
    bird.svg.style.opacity = bird.shown.toFixed(3);
    bird.svg.dataset.mood = mood;
    if (bird.shown < 0.02) {
      bird.el.style.removeProperty("transform");
      restLayers(bird);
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
    if (bird.layered) {
      bird.el.style.removeProperty("transform");
      driveLayers(bird, mood, look, now, dt, live && bird.shown > 0.2);
    } else if (live && bird.shown > 0.2) {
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
    restLayers(bird);
  }
}

function coarsePointer() {
  return !!window.matchMedia?.("(pointer: coarse)").matches;
}

function onPointer(event: PointerEvent) {
  if (event.pointerType === "touch" || coarsePointer()) return;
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

export function subscribePipRig(bird: Omit<RigBird, "step" | "nextAt" | "blinkAt" | "doubleLeft" | "pupil" | "shown" | "pupilScale" | "restLid" | "tilt" | "nearAt" | "enteredAt" | "slowBlink" | "wakeLeft" | "visible" | "eyes" | "layered" | "headTurn" | "headTilt" | "wing" | "tail" | "breath" | "ruffleStep" | "ruffleAt" | "ruffleStart" | "tailStart"> & { eyes?: readonly PipEye[]; layered?: boolean }) {
  const now = performance.now();
  const eyes = bird.eyes ?? PIP_FRAME0_EYE_LIST;
  const next: RigBird = {
    ...bird,
    eyes,
    layered: !!bird.layered,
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
    headTurn: 0,
    headTilt: 0,
    wing: 0,
    tail: 0,
    breath: 1,
    ruffleStep: 1,
    ruffleAt: now + nextWingRuffle(bird.seedId, 0),
    ruffleStart: 0,
    tailStart: bird.mood === "done" ? now : 0,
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
    restLayers(next);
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
  if (mood === "done") bird.tailStart = performance.now();
  if (!wingRuffleAllowed(mood)) {
    bird.ruffleStart = 0;
    bird.wing = 0;
  }
}

function part(bird: RigBird, name: string) {
  return bird.el.querySelector<HTMLElement>(`[data-pip-part="${name}"]`);
}

function fill(bird: RigBird, name: string) {
  return bird.el.querySelector<HTMLElement>(`[data-pip-fill="${name}"]`);
}

function restLayers(bird: RigBird) {
  if (!bird.layered) return;
  bird.el.querySelector("[data-pip-layers]")?.removeAttribute("data-pip-moving");
  for (const name of ["body", "head", "wing", "tail"]) {
    part(bird, name)?.style.removeProperty("transform");
  }
  for (const name of ["body", "wing", "tail", "head", "breath"]) {
    const node = fill(bird, name);
    if (node) node.style.opacity = "0";
  }
  bird.headTurn = 0;
  bird.headTilt = 0;
  bird.wing = 0;
  bird.tail = 0;
  bird.breath = 1;
  bird.ruffleStart = 0;
}

function driveLayers(
  bird: RigBird,
  mood: PipMood,
  look: { x: number; y: number } | null,
  now: number,
  dt: number,
  live: boolean,
) {
  if (!live) {
    restLayers(bird);
    return;
  }
  const layers = bird.el.querySelector("[data-pip-layers]");
  if (layers?.hasAttribute("data-pip-compare") && !layers.hasAttribute("data-pip-inspect")) {
    restLayers(bird);
    return;
  }
  const box = bird.el.getBoundingClientRect();
  const targets = moodPartTargets(mood, lookAmount(box, look?.x ?? null));
  bird.headTurn = ease(bird.headTurn, targets.headTurn, dt, targets.easeMs);
  bird.headTilt = ease(bird.headTilt, targets.headTilt, dt, targets.easeMs);

  const forced = bird.el.dataset.pipRuffle === "1";
  if (forced && bird.ruffleStart === 0 && wingRuffleAllowed(mood)) {
    bird.ruffleStart = now;
    bird.el.dataset.pipRuffle = "0";
    noteRuffle(bird.seedId);
  }
  if (wingRuffleAllowed(mood)) {
    if (bird.ruffleStart === 0 && now >= bird.ruffleAt) {
      bird.ruffleStart = now;
      noteRuffle(bird.seedId);
    }
    if (bird.ruffleStart) {
      const elapsed = now - bird.ruffleStart;
      bird.wing = wingRuffleAngle(elapsed);
      if (elapsed >= PIP_WING_RUFFLE_MS) {
        bird.ruffleStart = 0;
        bird.wing = 0;
        bird.ruffleAt = now + nextWingRuffle(bird.seedId, bird.ruffleStep++);
      }
    }
  } else {
    bird.ruffleStart = 0;
    bird.wing = 0;
  }

  if (bird.tailStart) {
    const elapsed = now - bird.tailStart;
    bird.tail = tailFlickAngle(elapsed);
    if (elapsed >= PIP_TAIL_FLICK_MS) {
      bird.tailStart = 0;
      bird.tail = 0;
    }
  } else bird.tail = 0;

  const breath = breathe(now, PIP_MOODS[mood].breatheMs);
  bird.breath = breath.scale;

  const body = part(bird, "body");
  const head = part(bird, "head");
  const wing = part(bird, "wing");
  const tail = part(bird, "tail");
  if (body) body.style.transform = `translateZ(0) scale(${bird.breath.toFixed(4)})`;
  if (head) {
    // Positive tilt lifts the head. Thinking looks up and away; error pulls back.
    const lift = (-bird.headTilt * 0.85).toFixed(2);
    head.style.transform = `translateZ(0) translateY(${lift}px) rotate(${(bird.headTurn + bird.headTilt * 0.35).toFixed(3)}deg)`;
  }
  if (wing) wing.style.transform = `translateZ(0) rotate(${bird.wing.toFixed(3)}deg)`;
  if (tail) tail.style.transform = `translateZ(0) rotate(${bird.tail.toFixed(3)}deg)`;
  const breathAway = Math.abs(bird.breath - 1);
  const headAway = Math.max(Math.abs(bird.headTurn), Math.abs(bird.headTilt));
  const partMoving = headAway > 0.04
    || Math.abs(bird.wing) > 0.04
    || Math.abs(bird.tail) > 0.04;
  const moving = partMoving || breathAway > 0.0012;
  bird.el.querySelector("[data-pip-layers]")?.toggleAttribute("data-pip-moving", moving);

  const bodyFill = fill(bird, "body");
  const breathFill = fill(bird, "breath");
  const wingFill = fill(bird, "wing");
  const tailFill = fill(bird, "tail");
  const headFill = fill(bird, "head");
  // Hidden plates stay off until the part that covers them moves. Breathing
  // uses an unscaled copy of the body, so a 1% scale does not open paper seams.
  if (breathFill) breathFill.style.opacity = breathAway > 0.0012 ? "1" : "0";
  if (headFill) headFill.style.opacity = fillOpacity(headAway, 0.28).toFixed(3);
  // The body plate has holes under the head and wing. Show the hatched fill
  // only when those parts move far enough to uncover a hole.
  if (bodyFill) bodyFill.style.opacity = Math.max(fillOpacity(headAway, 0.28), fillOpacity(bird.wing, 0.8)).toFixed(3);
  if (wingFill) wingFill.style.opacity = Math.max(fillOpacity(headAway, 0.7), fillOpacity(bird.wing, 0.8)).toFixed(3);
  if (tailFill) tailFill.style.opacity = fillOpacity(bird.tail, 0.8).toFixed(3);
}

export function pipRigParts(seedPrefix: string) {
  for (const bird of birds.values()) {
    if (!bird.seedId.startsWith(seedPrefix)) continue;
    return {
      layered: bird.layered,
      headTurn: bird.headTurn,
      headTilt: bird.headTilt,
      wing: bird.wing,
      tail: bird.tail,
      ruffling: bird.ruffleStart > 0,
    };
  }
  return undefined;
}

export function pipRigForceRuffle(seedPrefix: string) {
  for (const bird of birds.values()) {
    if (bird.seedId.startsWith(seedPrefix) && bird.layered && wingRuffleAllowed(bird.mood)) {
      bird.ruffleStart = performance.now();
      noteRuffle(bird.seedId);
    }
  }
}

export function subscribePipRuffle(fn: (seedId: string) => void) {
  ruffleWatchers.add(fn);
  return () => {
    ruffleWatchers.delete(fn);
  };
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
  ruffleWatchers.clear();
  stopLoop();
  unlisten();
  pointer = null;
  frames = 0;
}
