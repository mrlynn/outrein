"use client";
import { useEffect, useRef, useState, type ReactNode } from "react";
import { Typography, type TypographyProps } from "@mui/material";
import { inkRevealMs, readMotionEnv } from "@/lib/siteMotion";

export function InkedHeadline({
  children,
  id,
  variant = "h2",
  sx,
}: {
  children: ReactNode;
  id?: string;
  variant?: TypographyProps["variant"];
  sx?: TypographyProps["sx"];
}) {
  const ref = useRef<HTMLHeadingElement>(null);
  const [ink, setInk] = useState<"static" | "pending" | "inked">("static");
  const [ms, setMs] = useState(560);

  useEffect(() => {
    const env = readMotionEnv();
    setMs(inkRevealMs(env.reducedMotion));
    if (env.reducedMotion) {
      setInk("inked");
      return;
    }
    const node = ref.current;
    if (!node) return;
    const rect = node.getBoundingClientRect();
    if (rect.top < window.innerHeight && rect.bottom > 0) {
      setInk("inked");
      return;
    }
    setInk("pending");
    const io = new IntersectionObserver(([entry]) => {
      if (entry?.isIntersecting) {
        setInk("inked");
        io.disconnect();
      }
    }, { threshold: 0.4 });
    io.observe(node);
    return () => io.disconnect();
  }, []);

  return (
    <Typography
      ref={ref}
      id={id}
      variant={variant}
      className="oh-ink"
      data-ink={ink}
      sx={[{ ["--oh-ink-ms" as string]: `${ms}ms` }, ...(Array.isArray(sx) ? sx : [sx])]}
    >
      {children}
    </Typography>
  );
}
