/** A line diff between two versions of a file, for the files pane's Changes tab. */

export interface DiffLine {
  kind: "same" | "add" | "del";
  text: string;
  /** Line number in the old version, for same and del lines. */
  oldNo?: number;
  /** Line number in the new version, for same and add lines. */
  newNo?: number;
}

/** A run of changed lines with a little context around it, or a fold of unchanged lines. */
export type DiffPart = { kind: "lines"; lines: DiffLine[] } | { kind: "fold"; count: number };

/** Past this many changed lines on each side (after trimming what matches), the diff is just "all of it changed". */
const MAX_LCS = 3000;

function splitLines(text: string): string[] {
  if (text === "") return [];
  const lines = text.split("\n");
  if (lines[lines.length - 1] === "") lines.pop();
  return lines;
}

/**
 * Every line of both versions, in order, marked same, added or removed. The
 * common start and end are trimmed first, then the middle is matched by
 * longest common subsequence, which is plenty for files a chat writes.
 */
export function lineDiff(before: string, after: string): DiffLine[] {
  const a = splitLines(before);
  const b = splitLines(after);
  let start = 0;
  while (start < a.length && start < b.length && a[start] === b[start]) start++;
  let endA = a.length;
  let endB = b.length;
  while (endA > start && endB > start && a[endA - 1] === b[endB - 1]) {
    endA--;
    endB--;
  }

  const out: DiffLine[] = [];
  for (let i = 0; i < start; i++) out.push({ kind: "same", text: a[i], oldNo: i + 1, newNo: i + 1 });

  const midA = a.slice(start, endA);
  const midB = b.slice(start, endB);
  if (midA.length > MAX_LCS || midB.length > MAX_LCS || midA.length * midB.length > 4_000_000) {
    midA.forEach((text, i) => out.push({ kind: "del", text, oldNo: start + i + 1 }));
    midB.forEach((text, j) => out.push({ kind: "add", text, newNo: start + j + 1 }));
  } else {
    const n = midA.length;
    const m = midB.length;
    // lcs[i][j] = length of the LCS of midA[i..] and midB[j..], kept flat.
    const lcs = new Uint32Array((n + 1) * (m + 1));
    const at = (i: number, j: number) => i * (m + 1) + j;
    for (let i = n - 1; i >= 0; i--) {
      for (let j = m - 1; j >= 0; j--) {
        lcs[at(i, j)] = midA[i] === midB[j] ? lcs[at(i + 1, j + 1)] + 1 : Math.max(lcs[at(i + 1, j)], lcs[at(i, j + 1)]);
      }
    }
    let i = 0;
    let j = 0;
    while (i < n || j < m) {
      if (i < n && j < m && midA[i] === midB[j]) {
        out.push({ kind: "same", text: midA[i], oldNo: start + i + 1, newNo: start + j + 1 });
        i++;
        j++;
      } else if (j < m && (i >= n || lcs[at(i, j + 1)] > lcs[at(i + 1, j)])) {
        out.push({ kind: "add", text: midB[j], newNo: start + j + 1 });
        j++;
      } else {
        out.push({ kind: "del", text: midA[i], oldNo: start + i + 1 });
        i++;
      }
    }
  }

  const shift = endB - endA;
  for (let i = endA; i < a.length; i++) out.push({ kind: "same", text: a[i], oldNo: i + 1, newNo: i + shift + 1 });
  return out;
}

/** Changed lines with `context` unchanged lines either side; longer unchanged runs fold away. */
export function diffParts(lines: DiffLine[], context = 3): DiffPart[] {
  const keep = lines.map(() => false);
  lines.forEach((l, i) => {
    if (l.kind === "same") return;
    for (let k = Math.max(0, i - context); k <= Math.min(lines.length - 1, i + context); k++) keep[k] = true;
  });
  const parts: DiffPart[] = [];
  let i = 0;
  while (i < lines.length) {
    if (keep[i]) {
      const run: DiffLine[] = [];
      while (i < lines.length && keep[i]) run.push(lines[i++]);
      parts.push({ kind: "lines", lines: run });
    } else {
      let count = 0;
      while (i < lines.length && !keep[i]) {
        count++;
        i++;
      }
      parts.push({ kind: "fold", count });
    }
  }
  return parts;
}

/** How many lines were added and removed. */
export function diffStats(lines: DiffLine[]): { added: number; removed: number } {
  let added = 0;
  let removed = 0;
  for (const l of lines) {
    if (l.kind === "add") added++;
    else if (l.kind === "del") removed++;
  }
  return { added, removed };
}
