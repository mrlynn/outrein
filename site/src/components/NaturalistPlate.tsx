"use client";
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { Box } from "@mui/material";
import { Pip } from "@/art/pip/Pip";
import { PLATE_SPECIMENS } from "@/lib/plateCopy";
import { InkedHeadline } from "./InkedHeadline";
import primary from "@/art/feathers/primary.png";
import covert from "@/art/feathers/covert.png";
import tail from "@/art/feathers/tail.png";
import down from "@/art/feathers/down.png";
import quill from "@/art/feathers/quill.png";

const ART = { primary, covert, tail, down, quill } as const;

function assetUrl(src: string | { src: string }) {
  return typeof src === "string" ? src : src.src;
}

const SIZE = {
  primary: { width: 118, height: 280 },
  covert: { width: 148, height: 190 },
  tail: { width: 96, height: 250 },
  down: { width: 148, height: 148 },
  quill: { width: 96, height: 250 },
} as const;

type Leader = { x1: number; y1: number; x2: number; y2: number };

export function NaturalistPlate() {
  const stage = useRef<HTMLDivElement>(null);
  const [near, setNear] = useState(false);
  const [leaders, setLeaders] = useState<Leader[]>([]);
  const [box, setBox] = useState({ w: 1, h: 1 });

  useEffect(() => {
    const node = stage.current;
    if (!node) return;
    const io = new IntersectionObserver(([entry]) => {
      if (entry?.isIntersecting) {
        setNear(true);
        io.disconnect();
      }
    }, { rootMargin: "240px" });
    io.observe(node);
    return () => io.disconnect();
  }, []);

  useLayoutEffect(() => {
    const node = stage.current;
    if (!node || !near) return;
    const measure = () => {
      const sr = node.getBoundingClientRect();
      const pip = node.querySelector(".oh-plate-pip")?.getBoundingClientRect();
      if (!pip || sr.width < 8) return;
      const cx = pip.left + pip.width / 2 - sr.left;
      const cy = pip.top + pip.height / 2 - sr.top;
      const next: Leader[] = [];
      for (const img of node.querySelectorAll<HTMLImageElement>(".oh-specimen img")) {
        const r = img.getBoundingClientRect();
        const x1 = r.left + r.width / 2 - sr.left;
        const y1 = r.top + r.height / 2 - sr.top;
          const dx = cx - x1;
        const dy = cy - y1;
        const len = Math.hypot(dx, dy) || 1;
        next.push({
          x1: x1 + (dx / len) * (Math.max(r.width, r.height) * 0.38),
          y1: y1 + (dy / len) * (Math.max(r.width, r.height) * 0.38),
          x2: cx - (dx / len) * (pip.width * 0.54),
          y2: cy - (dy / len) * (pip.height * 0.54),
        });
      }
      setBox({ w: sr.width, h: sr.height });
      setLeaders(next);
    };
    measure();
    const ro = new ResizeObserver(measure);
    ro.observe(node);
    return () => ro.disconnect();
  }, [near]);

  const specimen = (feather: (typeof PLATE_SPECIMENS)[number]["feather"]) => {
    const item = PLATE_SPECIMENS.find((s) => s.feather === feather)!;
    const size = SIZE[item.feather];
    return (
      <Box key={item.feather} component="figure" className={`oh-specimen oh-specimen-${item.feather}`} sx={{ m: 0 }}>
        {near ? (
          <img
            className="oh-feather"
            src={assetUrl(ART[item.feather])}
            alt=""
            width={size.width}
            height={size.height}
            loading="lazy"
          />
        ) : (
          <Box aria-hidden sx={{ width: size.width, height: size.height }} />
        )}
        <figcaption>
          {item.caption}
          <Box component="span" sx={{ display: "block", letterSpacing: "0.04em", textTransform: "none", fontSize: 12, mt: 0.4, color: "var(--oh-label-3)" }}>
            {item.note}
          </Box>
        </figcaption>
      </Box>
    );
  };

  return (
    <Box component="section" id="study" aria-labelledby="study-title" sx={{ maxWidth: 1200, mx: "auto", px: { xs: 2.5, sm: 3 }, py: { xs: 6, md: 9 } }}>
      <Box className="oh-plate">
        <p className="oh-plate-no">Plate IV</p>
        <p className="oh-plate-kicker">A field study</p>
        <InkedHeadline id="study-title" sx={{ fontSize: "clamp(26px, 3.4vw, 36px)", mt: 1, textAlign: "center" }}>
          Pip, a study
        </InkedHeadline>
        <Box ref={stage} className="oh-plate-stage">
          {near && leaders.length > 0 && (
            <svg className="oh-leader" viewBox={`0 0 ${box.w} ${box.h}`} preserveAspectRatio="none" aria-hidden>
              {leaders.map((line, i) => (
                <line key={i} x1={line.x1} y1={line.y1} x2={line.x2} y2={line.y2} />
              ))}
            </svg>
          )}
          {specimen("primary")}
          {specimen("tail")}
          <Box className="oh-plate-pip">
            {near ? <Pip id="site-study" size={176} label="Pip, etched, on a field-guide plate" /> : <Box sx={{ width: 176, height: 176 }} />}
          </Box>
          {specimen("covert")}
          {specimen("down")}
          {specimen("quill")}
        </Box>
      </Box>
    </Box>
  );
}
