/**
 * Turns a title into a URL slug.
 *
 * - Lowercases, and drops accents ("Café" -> "cafe").
 * - Replaces "&" with "and".
 * - Any run of characters other than a-z and 0-9 becomes one "-".
 * - No "-" at the start or end.
 * - Cut to at most `maxLength` characters (default 60) without ending in "-".
 */
export function slugify(title, maxLength = 60) {
  if (typeof title !== "string") throw new TypeError("title must be a string");
  const slug = title
    .normalize("NFKD")
    .replace(/[̀-ͯ]/g, "")
    .toLowerCase()
    .replace(/&/g, " and ")
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "");
  return slug.slice(0, maxLength).replace(/-+$/, "");
}
