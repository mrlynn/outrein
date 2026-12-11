export type MarkShape = "circle" | "square" | "triangle" | "diamond";

export interface ModelMark {
  color: string;
  shape: MarkShape;
  index: number;
}

const MARKS: { color: string; shape: MarkShape }[] = [
  { color: "#0a84ff", shape: "circle" },
  { color: "#ff9f0a", shape: "square" },
  { color: "#30d158", shape: "triangle" },
  { color: "#bf5af2", shape: "diamond" },
];

const assigned = new Map<string, number>();

function hash(id: string): number {
  let value = 2166136261;
  for (let i = 0; i < id.length; i += 1) {
    value ^= id.charCodeAt(i);
    value = Math.imul(value, 16777619);
  }
  return value >>> 0;
}

/** Stable colour and shape for a model, distinct from models already shown. */
export function modelMark(id: string): ModelMark {
  const known = assigned.get(id);
  if (known != null) return { ...MARKS[known], index: known };
  const used = new Set(assigned.values());
  let index = hash(id) % MARKS.length;
  if (used.has(index)) {
    const free = MARKS.findIndex((_, i) => !used.has(i));
    index = free >= 0 ? free : assigned.size % MARKS.length;
  }
  assigned.set(id, index);
  return { ...MARKS[index], index };
}

export function resetModelMarks() {
  assigned.clear();
}

/** Marks for the models on screen, stable once a model has been seen. */
export function marksInOrder(ids: string[]): ModelMark[] {
  return ids.map((id) => modelMark(id));
}
