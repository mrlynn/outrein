import { newGame, hitBrick, loseLife, speedFor } from "./game.js";

const canvas = document.getElementById("board");
const ctx = canvas.getContext("2d");
const status = document.getElementById("status");
let state = newGame();

function draw() {
  ctx.clearRect(0, 0, canvas.width, canvas.height);
  state.bricks.forEach((b) => {
    if (b.alive) ctx.fillRect(b.x * 68 + 4, b.y * 24 + 4, 60, 18);
  });
  status.textContent =
    state.status === "won" ? "You win!" : state.status === "lost" ? "Game over" : `Level ${state.level + 1} · ${state.score}`;
}

// Ball physics is left out of this fixture: clicking a brick "hits" it.
canvas.addEventListener("click", (e) => {
  const x = Math.floor((e.offsetX - 4) / 68);
  const y = Math.floor((e.offsetY - 4) / 24);
  const index = state.bricks.findIndex((b) => b.x === x && b.y === y);
  if (index >= 0) state = hitBrick(state, index);
  draw();
});
window.addEventListener("keydown", (e) => {
  if (e.key === "x") state = loseLife(state);
  draw();
});
console.log("speed", speedFor(state));
draw();
