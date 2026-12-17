export interface LabelBox { id: string; width: number; bottom: number }
export interface GraphPoint { x: number; y: number }
// Resolve the complete star-and-caption rectangle, preserving the node under the pointer.
export function separateGraphLabels(input: Record<string, GraphPoint>, boxes: LabelBox[], pinned?: string) {
  const positions = Object.fromEntries(Object.entries(input).map(([id, p]) => [id, { ...p }]));
  for (let pass = 0; pass < 240; pass++) {
    let overlaps = false;
    for (let i = 0; i < boxes.length; i++) for (let j = i + 1; j < boxes.length; j++) {
      const a = boxes[i], b = boxes[j], p = positions[a.id], q = positions[b.id];
      if (!p || !q) continue;
      const dx = q.x - p.x;
      const dy = q.y + (b.bottom - 38) / 2 - p.y - (a.bottom - 38) / 2;
      const ox = (a.width + b.width) / 2 + 16 - Math.abs(dx);
      const oy = (a.bottom + b.bottom + 76) / 2 + 16 - Math.abs(dy);
      if (ox <= .01 || oy <= .01) continue;
      overlaps = true;
      const axis = ox < oy ? 'x' : 'y';
      const move = ((axis === 'x' ? dx : dy) >= 0 ? 1 : -1) * ((axis === 'x' ? ox : oy) + .1);
      const share = a.id === pinned ? 0 : b.id === pinned ? 1 : .5;
      p[axis] -= move * share; q[axis] += move * (1 - share);
    }
    if (!overlaps) break;
  }
  return positions;
}
