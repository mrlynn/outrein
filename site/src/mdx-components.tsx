import type { MDXComponents } from "mdx/types";
import NextLink from "next/link";
import { Callout, Card, Cards, CodeBlock, Figure, Kbd, Picture, Steps, Term } from "@/components/docs/mdx";

/** A heading with a # link to itself. rehype-slug gives it the id. */
function heading(Tag: "h2" | "h3" | "h4") {
  return function Heading({ id, children }: React.ComponentProps<"h2">) {
    return (
      <Tag id={id} className="oh-doc-heading">
        {children}
        {id && (
          <a href={`#${id}`} className="oh-anchor" aria-label="Link to this section">
            #
          </a>
        )}
      </Tag>
    );
  };
}

function Anchor({ href = "", children, ...rest }: React.ComponentProps<"a">) {
  if (href.startsWith("/") || href.startsWith("#")) {
    return (
      <NextLink href={href} {...rest}>
        {children}
      </NextLink>
    );
  }
  return (
    <a href={href} target="_blank" rel="noopener noreferrer" {...rest}>
      {children}
    </a>
  );
}

function Table(props: React.ComponentProps<"table">) {
  return (
    <div className="oh-table-wrap">
      <table {...props} />
    </div>
  );
}

const components: MDXComponents = {
  h2: heading("h2"),
  h3: heading("h3"),
  h4: heading("h4"),
  a: Anchor,
  pre: CodeBlock,
  table: Table,
  Callout,
  Card,
  Cards,
  Figure,
  Kbd,
  Picture,
  Steps,
  Term,
};

export function useMDXComponents(): MDXComponents {
  return components;
}
