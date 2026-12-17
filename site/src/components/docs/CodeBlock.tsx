"use client";
import { isValidElement, useRef, useState } from "react";
import { Box, IconButton, Tooltip } from "@mui/material";
import ContentCopyRoundedIcon from "@mui/icons-material/ContentCopyRounded";
import CheckRoundedIcon from "@mui/icons-material/CheckRounded";

/** A fenced code block from MDX, with its language named and a Copy button. */
export function CodeBlock({ children, ...rest }: React.ComponentProps<"pre">) {
  const pre = useRef<HTMLPreElement>(null);
  const [copied, setCopied] = useState(false);
  const className = isValidElement<{ className?: string }>(children) ? children.props.className ?? "" : "";
  const lang = /language-(\w+)/.exec(className)?.[1];
  const copy = async () => {
    const text = pre.current?.innerText ?? "";
    try {
      await navigator.clipboard.writeText(text.replace(/\n$/, ""));
      setCopied(true);
      setTimeout(() => setCopied(false), 1600);
    } catch {
      /* Clipboard refused: nothing to do. */
    }
  };
  return (
    <Box sx={{ position: "relative", my: 2.5, "&:hover .oh-copy, &:focus-within .oh-copy": { opacity: 1 } }}>
      {lang && lang !== "text" && (
        <Box component="span" aria-hidden sx={{ position: "absolute", top: 9, left: 14, fontSize: 11.5, fontWeight: 600, letterSpacing: "0.08em", textTransform: "uppercase", color: "var(--oh-label-3)" }}>
          {lang === "sh" ? "shell" : lang}
        </Box>
      )}
      <Tooltip title={copied ? "Copied" : "Copy"}>
        <IconButton
          className="oh-copy"
          size="small"
          onClick={copy}
          aria-label={copied ? "Copied" : "Copy code"}
          sx={{ position: "absolute", top: 5, right: 6, opacity: { xs: 1, md: 0 }, transition: "opacity .15s", color: "var(--oh-label-2)" }}
        >
          {copied ? <CheckRoundedIcon sx={{ fontSize: 17, color: "var(--oh-accent)" }} /> : <ContentCopyRoundedIcon sx={{ fontSize: 16 }} />}
        </IconButton>
      </Tooltip>
      <Box
        component="pre"
        ref={pre}
        {...rest}
        sx={{
          m: 0,
          pt: lang && lang !== "text" ? 4 : 2,
          pb: 2,
          px: 2,
          overflowX: "auto",
          borderRadius: "12px",
          bgcolor: "var(--oh-code-bg)",
          border: "1px solid color-mix(in srgb, var(--oh-separator) 80%, transparent)",
          font: "14px/1.6 var(--oh-mono)",
          "& code": { font: "inherit", bgcolor: "transparent", p: 0, border: 0 },
        }}
      >
        {children}
      </Box>
    </Box>
  );
}
