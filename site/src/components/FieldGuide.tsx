"use client";
import { useEffect, useRef, useState, type CSSProperties } from "react";
import { Box } from "@mui/material";
import { PipInk } from "@/art/pip/PipInk";
import { PipRig } from "@/art/pip/PipRig";
import { assistantEyes, type AssistantLook } from "@/art/pip/assistantEyes";
import { PipScene } from "@/art/PipScene";
import { FIELD_GUIDE } from "@/lib/plateCopy";
import { idleMotionAllowed, readMotionEnv } from "@/lib/siteMotion";
import { InkedHeadline } from "./InkedHeadline";
import "@/art/assistants.css";

function GuideBird({ look, size, live }: { look: AssistantLook; size: number; live: boolean }) {
  const host = useRef<HTMLSpanElement>(null);
  const [node, setNode] = useState<HTMLSpanElement | null>(null);
  const eyes = assistantEyes(look);
  const entry = FIELD_GUIDE.find((e) => e.look === look);
  useEffect(() => { setNode(host.current); }, [live, look, size]);
  if (!entry || !eyes) return null;
  return (
    <span
      className={`pip-tint pip-ink-${entry.ink}`}
      style={{ width: size, height: size, display: "inline-grid", placeItems: "center", ["--pip-filter" as string]: `url("#pip-ink-${entry.ink}")` } as CSSProperties}
    >
      <PipScene scene={entry.scene} size={size} live={live} hostRef={host}>
        {live && node && <PipRig host={node} seedId={`site-guide:${look}`} size={size} mood="idle" eyes={eyes.eyes} />}
      </PipScene>
    </span>
  );
}

export function FieldGuide() {
  const root = useRef<HTMLElement>(null);
  const [near, setNear] = useState(false);
  const [inView, setInView] = useState(false);
  const [hover, setHover] = useState<AssistantLook | null>(null);
  const [focus, setFocus] = useState<AssistantLook>("reader");
  const [hidden, setHidden] = useState(false);
  const [reduced, setReduced] = useState(false);

  useEffect(() => {
    const node = root.current;
    if (!node) return;
    const nearIo = new IntersectionObserver(([entry]) => {
      if (entry?.isIntersecting) setNear(true);
    }, { rootMargin: "280px" });
    const viewIo = new IntersectionObserver(([entry]) => setInView(!!entry?.isIntersecting), { threshold: 0.25 });
    nearIo.observe(node);
    viewIo.observe(node);
    const onVis = () => setHidden(document.hidden);
    const mq = window.matchMedia("(prefers-reduced-motion: reduce)");
    const onMq = () => setReduced(mq.matches);
    onMq();
    document.addEventListener("visibilitychange", onVis);
    mq.addEventListener("change", onMq);
    return () => {
      nearIo.disconnect();
      viewIo.disconnect();
      document.removeEventListener("visibilitychange", onVis);
      mq.removeEventListener("change", onMq);
    };
  }, []);

  useEffect(() => {
    if (hover || !inView) return;
    const cards = FIELD_GUIDE.map((e) => e.look);
    let i = 0;
    const id = window.setInterval(() => {
      if (document.hidden || reduced) return;
      i = (i + 1) % cards.length;
      setFocus(cards[i]);
    }, 4200);
    return () => window.clearInterval(id);
  }, [hover, inView, reduced]);

  const active = hover ?? focus;
  const env = readMotionEnv({ reducedMotion: reduced, hidden, inView });
  const canLive = idleMotionAllowed(env);

  return (
    <Box ref={root} component="section" id="field-guide" aria-labelledby="field-guide-title" sx={{ maxWidth: 1200, mx: "auto", px: { xs: 2.5, sm: 3 }, py: { xs: 6, md: 9 } }}>
      {(["blue", "plum", "russet", "moss"] as const).map((ink) => (
        <PipInk key={ink} id={`pip-ink-${ink}`} className={`pip-tint pip-ink-${ink}`} />
      ))}
      <Box sx={{ maxWidth: 720, mx: "auto", textAlign: "center", mb: { xs: 4, md: 5 } }}>
        <InkedHeadline id="field-guide-title" sx={{ fontSize: "clamp(28px, 3.8vw, 42px)" }}>
          Assistant field guide
        </InkedHeadline>
      </Box>
      <Box className="oh-guide">
        {FIELD_GUIDE.map((entry) => {
          const live = near && canLive && active === entry.look;
          return (
            <Box
              key={entry.look}
              className="oh-guide-card"
              onMouseEnter={() => setHover(entry.look)}
              onMouseLeave={() => setHover(null)}
              onFocus={() => setHover(entry.look)}
              onBlur={() => setHover(null)}
            >
              {near ? <GuideBird look={entry.look} size={112} live={live} /> : <Box sx={{ width: 112, height: 112 }} />}
              <h3>{entry.name}</h3>
              <p>{entry.plate} · {entry.title}</p>
              <p>{entry.body}</p>
            </Box>
          );
        })}
      </Box>
    </Box>
  );
}
