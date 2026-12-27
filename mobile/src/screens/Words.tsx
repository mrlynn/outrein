import { memo } from "react";
import { isTauri } from "@tauri-apps/api/core";
import { openUrl } from "@tauri-apps/plugin-opener";
import Markdown, { type Components } from "react-markdown";
import remarkGfm from "remark-gfm";

const plugins = [remarkGfm];

const parts: Components = {
  // A link opens in the browser. Followed here, it would take the app's place.
  a({ href, children }) {
    if (!/^(https?|mailto):/i.test(href ?? "")) return <>{children}</>;
    return (
      <a
        href={href}
        onClick={(e) => {
          e.preventDefault();
          if (isTauri()) void openUrl(href!).catch(() => {});
          else window.open(href, "_blank", "noopener");
        }}
      >
        {children}
      </a>
    );
  },
  // Pictures are on the Mac, or somewhere that would learn this phone asked.
  img: ({ alt }) => <>{alt}</>,
  table: ({ children }) => <div className="wide"><table>{children}</table></div>,
};

/** What Pip says, with her bold, lists and code drawn as such. */
export const Words = memo(function Words({ text }: { text: string }) {
  return <Markdown remarkPlugins={plugins} components={parts}>{text}</Markdown>;
});
