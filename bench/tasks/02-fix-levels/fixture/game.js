import { LEVELS } from "./levels.js";

export function bricksFor(levelIndex) {
  const level = LEVELS[levelIndex];
  const bricks = [];
  level.rows.forEach((row, y) => {
    [...row].forEach((cell, x) => {
      if (cell === "1") bricks.push({ x, y, alive: true });
    });
  });
  return bricks;
}

export function newGame() {
  return { level: 0, lives: 3, score: 0, bricks: bricksFor(0), status: "playing" };
}

export function hitBrick(state, index) {
  const brick = state.bricks[index];
  if (!brick || !brick.alive) return state;
  brick.alive = false;
  state.score += 10 * (state.level + 1);
  if (state.bricks.every((b) => !b.alive)) {
    return levelCleared(state);
  }
  return state;
}

export function levelCleared(state) {
  const next = state.level + 1;
  if (next >= LEVELS.length - 1) {
    state.status = "won";
    return state;
  }
  state.level = next;
  state.bricks = bricksFor(next);
  return state;
}

export function loseLife(state) {
  state.lives -= 1;
  if (state.lives <= 0) state.status = "lost";
  return state;
}

export function speedFor(state) {
  return LEVELS[state.level].speed;
}
