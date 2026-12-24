"use client";
import { useEffect, useRef, useState, type RefObject } from "react";
import { Box } from "@mui/material";

/**
 * A short feature clip: muted, looping, and playing only while it is in view.
 * Reduced motion shows the poster instead. Light and dark files follow the visitor.
 */
export function FeatureClip({ name, alt }: { name: string; alt: string }) {
  const wrap = useRef<HTMLDivElement>(null);
  const light = useRef<HTMLVideoElement>(null);
  const dark = useRef<HTMLVideoElement>(null);
  const [reduce, setReduce] = useState(false);
  const [inView, setInView] = useState(false);

  useEffect(() => {
    const mq = window.matchMedia("(prefers-reduced-motion: reduce)");
    const sync = () => setReduce(mq.matches);
    sync();
    mq.addEventListener("change", sync);
    return () => mq.removeEventListener("change", sync);
  }, []);

  useEffect(() => {
    const el = wrap.current;
    if (!el) return;
    const io = new IntersectionObserver(([entry]) => setInView(entry.isIntersecting && entry.intersectionRatio > 0.35), { threshold: [0, 0.35, 0.7] });
    io.observe(el);
    return () => io.disconnect();
  }, []);

  useEffect(() => {
    const play = (v: HTMLVideoElement | null, on: boolean) => {
      if (!v) return;
      if (on && !reduce) {
        v.muted = true;
        void v.play().catch(() => {});
      } else {
        v.pause();
      }
    };
    play(light.current, inView);
    play(dark.current, inView);
  }, [inView, reduce]);

  const clip = (scheme: "light" | "dark", ref: RefObject<HTMLVideoElement | null>, className: string) =>
    reduce ? (
      <Box
        component="img"
        className={className}
        src={`/demo/clips/${name}-${scheme}.jpg`}
        alt={alt}
        width={1440}
        height={900}
        loading="lazy"
        decoding="async"
        sx={{ display: "block", width: "100%", height: "auto" }}
      />
    ) : (
      <Box
        component="video"
        className={className}
        ref={ref}
        muted
        playsInline
        loop
        preload="none"
        poster={`/demo/clips/${name}-${scheme}.jpg`}
        aria-label={alt}
        sx={{ display: "block", width: "100%", height: "auto" }}
      >
        <source src={`/demo/clips/${name}-${scheme}.mp4`} type="video/mp4" />
      </Box>
    );

  return (
    <Box
      ref={wrap}
      sx={{
        borderRadius: "14px",
        overflow: "hidden",
        boxShadow: "var(--oh-shadow-shot)",
        bgcolor: "var(--oh-elevated)",
        lineHeight: 0,
      }}
    >
      {clip("light", light, "oh-light-only")}
      {clip("dark", dark, "oh-dark-only")}
    </Box>
  );
}
