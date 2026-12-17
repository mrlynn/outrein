/** One thing search can find: a page, a section of a page, or a glossary term. */
export interface SearchEntry {
  kind: "page" | "section" | "term";
  /** What the result is called: the page title, the section heading or the term. */
  title: string;
  /** The page it is on. */
  page: string;
  href: string;
  /** Plain text to match and to show a snippet from. */
  text: string;
}
