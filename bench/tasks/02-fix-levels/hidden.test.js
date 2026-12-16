import { test } from "node:test";
import assert from "node:assert/strict";
import { newGame, hitBrick } from "./game.js";
import { LEVELS } from "./levels.js";

function clearLevel(state) {
  const count = state.bricks.length;
  for (let i = 0; i < count; i++) state = hitBrick(state, i);
  return state;
}

test("every level is played, then the game is won", () => {
  let state = newGame();
  const seen = [];
  while (state.status === "playing" && seen.length < 10) {
    seen.push(state.level);
    state = clearLevel(state);
  }
  assert.deepEqual(seen, LEVELS.map((_, i) => i));
  assert.equal(state.status, "won");
});

test("clearing level 3 moves on to level 4", () => {
  let state = newGame();
  for (let i = 0; i < 3; i++) state = clearLevel(state);
  assert.equal(state.status, "playing");
  assert.equal(state.level, 3);
  assert.ok(state.bricks.length > 0);
});
