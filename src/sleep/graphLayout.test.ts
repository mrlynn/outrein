import { expect, it } from 'vitest';
import { separateGraphLabels, type GraphPoint, type LabelBox } from './graphLayout';
function expectClear(points: Record<string, GraphPoint>, boxes: LabelBox[]) {
  boxes.forEach((a, i) => boxes.slice(i + 1).forEach(b => {
    const p = points[a.id], q = points[b.id];
    const separatedX = Math.abs(p.x - q.x) >= (a.width + b.width) / 2;
    const separatedY = p.y + a.bottom <= q.y - 38 || q.y + b.bottom <= p.y - 38;
    expect(separatedX || separatedY, `${a.id} overlaps ${b.id}`).toBe(true);
  }));
}
it('separates a dense neighborhood including long captions without moving the selected node', () => {
  const boxes = Array.from({ length: 24 }, (_, i) => ({ id: String(i), width: 360, bottom: 76 + (i % 5 + 1) * 23 }));
  const input = Object.fromEntries(boxes.map((b, i) => [b.id, { x: 600 + Math.cos(i) * 300, y: 400 + Math.sin(i) * 200 }]));
  const result = separateGraphLabels(input, boxes, '0');
  expect(result['0']).toEqual(input['0']);
  expectClear(result, boxes);
  const dragged = { ...result, '1': { ...result['2'] } };
  const afterDrag = separateGraphLabels(dragged, boxes, '1');
  expect(afterDrag['1']).toEqual(dragged['1']);
  expectClear(afterDrag, boxes);
});
