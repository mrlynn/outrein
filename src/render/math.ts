/**
 * Models write math as $…$, $$…$$, \(…\) or \[…\]. remark-math reads the
 * dollar forms only, so the bracket forms are rewritten. A dollar sign in
 * front of an amount ("$5", "$1,200.50") is escaped so prices stay text.
 * Code (fenced blocks and `inline code`) is left alone.
 */
export function prepareMath(markdown: string): string {
  if (!/[$\\]/.test(markdown)) return markdown;
  // Odd indexes are code: fenced blocks (closed or still streaming) and inline spans.
  const parts = markdown.split(/(```[\s\S]*?(?:```|$)|~~~[\s\S]*?(?:~~~|$)|`[^`\n]*`)/g);
  return parts
    .map((part, i) => {
      if (i % 2 === 1) return part;
      return part
        .replace(/\\\[([\s\S]+?)\\\]/g, (_, body: string) => `\n$$\n${body.trim()}\n$$\n`)
        .replace(/\\\(([\s\S]+?)\\\)/g, (_, body: string) => `$${body.trim()}$`)
        .replace(/(^|[^\\$])\$(?=\d[\d,]*(?:\.\d+)?(?:[kKmMbB]\b)?(?:[\s.,;:!?)%]|$))/gm, "$1\\$");
    })
    .join("");
}
