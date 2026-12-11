/** Next index for a tab list or listbox. Returns null when the key is not a move. */
export function rovingIndex(current: number, count: number, key: string): number | null {
  if (count <= 0) return null;
  const index = current < 0 ? 0 : current;
  switch (key) {
    case "ArrowRight":
    case "ArrowDown":
      return (index + 1) % count;
    case "ArrowLeft":
    case "ArrowUp":
      return (index - 1 + count) % count;
    case "Home":
      return 0;
    case "End":
      return count - 1;
    default:
      return null;
  }
}

/** Enter and Space both activate a control, matching native buttons. */
export function isActivateKey(key: string): boolean {
  return key === "Enter" || key === " ";
}
