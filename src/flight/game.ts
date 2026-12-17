export const code = ["ArrowUp","ArrowUp","ArrowDown","ArrowDown","ArrowLeft","ArrowRight","ArrowLeft","ArrowRight","b","a"];

export function sequence() {
  let keys: string[] = [], last = 0;
  return (key: string, now: number) => {
    if (now - last > 1800) keys = [];
    last = now;
    keys = [...keys, key].slice(-code.length);
    return code.every((k,i) => keys[i] === k);
  };
}

export function start() {
  return { y: 200, velocity: 0, score: 0, time: 0, lost: false,
    gates: [630, 920, 1210].map((x,i) => ({
      x, y: [200, 145, 238][i], gap: 92, caught: false, passed: false,
    })) };
}
export type Flight = ReturnType<typeof start>;
export const birdX = 158;
export const bugY = (time: number, y: number) => y + 10 * Math.sin(time * 4 + y);
export function flap(f: Flight) { f.velocity = -225; }

// Coordinates are in an 800 × 400 viewBox. Call with at most 1/60 second.
export function tick(f: Flight, dt: number) {
  f.time += dt;
  f.velocity = Math.min(380, f.velocity + 820 * dt);
  f.y += f.velocity * dt;
  if (f.y < 15 || f.y > 385) f.lost = true;
  const distance = dt * Math.min(245, 148 + f.time * 2);
  for (const g of f.gates) {
    g.x -= distance;
    const dx = g.x - birdX;
    if (Math.abs(dx) < 32 && Math.abs(f.y - g.y) > g.gap - 14) f.lost = true;
    if (!g.caught && Math.hypot(dx - 8, f.y - bugY(f.time,g.y)) < 33) {
      g.caught = true;
      f.score += 3;
    }
    if (!g.passed && dx < -32) {
      g.passed = true;
      f.score++;
    }
    if (g.x < -40) {
      g.x += 870;
      g.y = 125 + Math.random() * 150;
      g.gap = Math.max(68, 92 - f.time * .5);
      g.caught = g.passed = false;
    }
  }
}
