"use client";
import { useEffect, useRef, useState } from "react";
import { Box } from "@mui/material";
import { Pip, type PipState } from "@/art/pip/Pip";
import { pipRigForceRuffle, subscribePipRuffle } from "@/art/pip/pipRigHub";
import { FeatherPlate } from "./FeatherPlate";
import primaryLight from "@/art/feathers/primary-light.png";
import primaryDark from "@/art/feathers/primary-dark.png";
import { featherDropAllowed, readMotionEnv } from "@/lib/siteMotion";

export function HeroPip({ state, size }: { state: PipState; size: number }) {
  const host = useRef<HTMLDivElement>(null);
  const [inView, setInView] = useState(true);
  const [drop, setDrop] = useState(0);
  const seen = useRef(0);

  useEffect(() => {
    const node = host.current;
    if (!node) return;
    const io = new IntersectionObserver(([entry]) => setInView(!!entry?.isIntersecting), { threshold: 0.2 });
    io.observe(node);
    return () => io.disconnect();
  }, []);

  useEffect(() => {
    return subscribePipRuffle((seedId) => {
      if (!seedId.startsWith("site-hero")) return;
      const env = readMotionEnv({ inView, hidden: document.hidden });
      if (!featherDropAllowed(env)) return;
      seen.current += 1;
      setDrop((n) => n + 1);
    });
  }, [inView]);

  useEffect(() => {
    if (typeof window === "undefined") return;
    if (new URLSearchParams(window.location.search).get("pipshot") !== "1") return;
    const first = window.setTimeout(() => pipRigForceRuffle("site-hero"), 700);
    return () => window.clearTimeout(first);
  }, []);

  return (
    <Box ref={host} className="oh-hero-pip" sx={{ width: size, height: size }}>
      <Pip id="site-hero" state={state} size={size} label="Pip, looking toward the pointer" />
      {drop > 0 && inView && (
        <FeatherPlate
          key={drop}
          className="oh-drift-feather oh-feather"
          light={primaryLight}
          dark={primaryDark}
          width={42}
          height={84}
        />
      )}
    </Box>
  );
}
