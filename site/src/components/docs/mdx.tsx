import { Box, Typography } from "@mui/material";
import InfoOutlinedIcon from "@mui/icons-material/InfoOutlined";
import LightbulbOutlinedIcon from "@mui/icons-material/LightbulbOutlined";
import WarningAmberRoundedIcon from "@mui/icons-material/WarningAmberRounded";
import ArrowForwardRoundedIcon from "@mui/icons-material/ArrowForwardRounded";
import NextLink from "next/link";
import { Shot } from "@/components/Shot";
import { CodeBlock } from "./CodeBlock";
import { LinkBox } from "./LinkBox";

/** Building blocks the MDX pages use, all in the site's engraved look. */

const KINDS = {
  note: { Icon: InfoOutlinedIcon, color: "var(--oh-accent)", label: "Note" },
  tip: { Icon: LightbulbOutlinedIcon, color: "var(--oh-accent)", label: "Tip" },
  warn: { Icon: WarningAmberRoundedIcon, color: "var(--oh-amber)", label: "Careful" },
} as const;

export function Callout({ kind = "note", title, children }: { kind?: keyof typeof KINDS; title?: string; children: React.ReactNode }) {
  const { Icon, color, label } = KINDS[kind];
  return (
    <Box
      component="aside"
      aria-label={title ?? label}
      sx={{
        my: 3,
        display: "flex",
        gap: 1.5,
        p: 2,
        pr: 2.5,
        borderRadius: "12px",
        bgcolor: "var(--oh-fill)",
        border: "1px solid color-mix(in srgb, var(--oh-separator) 80%, transparent)",
        borderLeft: `3px solid ${color}`,
        "& > div > p:first-of-type": { mt: 0 },
        "& > div > p:last-child": { mb: 0 },
      }}
    >
      <Icon sx={{ color, fontSize: 20, mt: "3px", flexShrink: 0 }} aria-hidden />
      <Box sx={{ minWidth: 0, fontSize: 16 }}>
        {title && <Typography sx={{ fontWeight: 600, fontSize: 16, mb: 0.5 }}>{title}</Typography>}
        {children}
      </Box>
    </Box>
  );
}

/** A key or a chord, such as ⌘K. */
export function Kbd({ children }: { children: React.ReactNode }) {
  return (
    <Box
      component="kbd"
      sx={{
        font: "500 0.82em/1 var(--oh-font-ui)",
        px: "0.45em",
        py: "0.25em",
        borderRadius: "6px",
        border: "1px solid var(--oh-separator)",
        borderBottomWidth: 2,
        bgcolor: "var(--oh-elevated)",
        whiteSpace: "nowrap",
      }}
    >
      {children}
    </Box>
  );
}

/** A numbered walk-through. Each direct child paragraph or block becomes a step. */
export function Steps({ children }: { children: React.ReactNode }) {
  return (
    <Box
      sx={{
        my: 3,
        counterReset: "step",
        "& > ol": { listStyle: "none", p: 0, m: 0 },
        "& > ol > li": {
          position: "relative",
          pl: 6,
          pb: 2.5,
          ml: 0,
          counterIncrement: "step",
          borderLeft: "1px solid var(--oh-separator)",
          marginLeft: "15px",
          paddingLeft: "30px",
        },
        "& > ol > li:last-child": { borderLeftColor: "transparent", pb: 0 },
        "& > ol > li::before": {
          content: "counter(step)",
          position: "absolute",
          left: -16,
          top: -2,
          width: 31,
          height: 31,
          borderRadius: "50%",
          display: "grid",
          placeItems: "center",
          font: "600 14px/1 var(--oh-font-ui)",
          color: "var(--oh-accent)",
          bgcolor: "var(--oh-content)",
          border: "1px solid color-mix(in srgb, var(--oh-accent) 45%, transparent)",
        },
        "& > ol > li > p:first-of-type": { mt: 0 },
      }}
    >
      {children}
    </Box>
  );
}

/** An app screenshot with an optional caption, light or dark to match the reader. */
export function Figure({ name, alt, caption }: { name: string; alt: string; caption?: string }) {
  return (
    <Box component="figure" sx={{ my: 4, mx: 0 }}>
      <Shot name={name} alt={alt} />
      {caption && (
        <Typography component="figcaption" sx={{ mt: 1.25, fontSize: 14, color: "var(--oh-label-3)", textAlign: "center" }}>
          {caption}
        </Typography>
      )}
    </Box>
  );
}

/** A picture that isn't an app screenshot, such as Pip's glyph sheet, in light and dark. */
export function Picture({ src, alt, caption, width, height }: { src: string; alt: string; caption?: string; width: number; height: number }) {
  const img = (scheme: "light" | "dark") => (
    <Box
      component="img"
      className={scheme === "light" ? "oh-light-only" : "oh-dark-only"}
      src={src.replace("{scheme}", scheme)}
      alt={alt}
      width={width}
      height={height}
      loading="lazy"
      sx={{ display: "block", width: "100%", height: "auto", borderRadius: "12px", boxShadow: "var(--oh-shadow-card)" }}
    />
  );
  return (
    <Box component="figure" sx={{ my: 4, mx: 0 }}>
      {img("light")}
      {img("dark")}
      {caption && (
        <Typography component="figcaption" sx={{ mt: 1.25, fontSize: 14, color: "var(--oh-label-3)", textAlign: "center" }}>
          {caption}
        </Typography>
      )}
    </Box>
  );
}

/** A link to a glossary entry: <Term id="gguf">GGUF</Term>. */
export function Term({ id, children }: { id: string; children: React.ReactNode }) {
  return (
    <NextLink href={`/docs/glossary#${id}`} className="oh-term" title="In the glossary">
      {children}
    </NextLink>
  );
}

/** A grid of linked cards. */
export function Cards({ children }: { children: React.ReactNode }) {
  return <Box sx={{ my: 3, display: "grid", gap: 1.5, gridTemplateColumns: { xs: "1fr", sm: "1fr 1fr" } }}>{children}</Box>;
}

export function Card({ href, title, children }: { href: string; title: string; children?: React.ReactNode }) {
  return (
    <LinkBox
      href={href}
      sx={{
        display: "block",
        p: 2,
        borderRadius: "12px",
        textDecoration: "none",
        bgcolor: "var(--oh-elevated)",
        boxShadow: "var(--oh-shadow-card)",
        transition: "transform .15s ease, box-shadow .15s ease",
        "&:hover": { transform: "translateY(-1px)" },
        "&:hover .oh-card-arrow": { transform: "translateX(3px)", color: "var(--oh-accent)" },
        "&:focus-visible": { outline: "2px solid var(--oh-accent)", outlineOffset: 2 },
      }}
    >
      <Box sx={{ display: "flex", alignItems: "center", gap: 1, fontWeight: 600, fontSize: 16, color: "var(--oh-label)" }}>
        {title}
        <ArrowForwardRoundedIcon className="oh-card-arrow" sx={{ fontSize: 17, color: "var(--oh-label-3)", transition: "transform .15s ease" }} aria-hidden />
      </Box>
      {children && <Box sx={{ mt: 0.5, fontSize: 15, lineHeight: 1.5, color: "var(--oh-label-2)" }}>{children}</Box>}
    </LinkBox>
  );
}

export { CodeBlock };
