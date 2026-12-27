"use client";
import { useState } from "react";
import { Box, Typography } from "@mui/material";
import world from "@/lib/usage/world.json";

export interface Lit {
  code: string;
  name: string;
  /** How bright, from 0 to 1. Everyone shines the same when left out. */
  weight?: number;
  /** Under the name, when pointed at. */
  detail?: string;
  href?: string;
}

const countries = world.countries as unknown as Record<string, { at: [number, number]; d: string }>;
const land = Object.values(countries)
  .map((c) => c.d)
  .join("");

/** The world cut in level lines like the app's plates, with a lamp lit in each country given. */
export function WorldMap({ lit, picked, label }: { lit: Lit[]; picked?: string | null; label: string }) {
  const [over, setOver] = useState<string | null>(null);
  const shown = lit.filter((c) => countries[c.code]);
  const at = shown.find((c) => c.code === over);
  const place = at && countries[at.code].at;
  return (
    <Box sx={{ position: "relative" }}>
      <Box
        component="svg"
        viewBox={`0 0 ${world.width} ${world.height}`}
        role="group"
        aria-label={label}
        sx={{
          display: "block",
          width: "100%",
          height: "auto",
          overflow: "visible",
          "& .land": { stroke: "var(--oh-engrave)", opacity: 0.3, strokeWidth: 0.9, fill: "none" },
          "& .on": { stroke: "var(--oh-accent)", fill: "none" },
          "& .lamp": { fill: "var(--oh-lamp)", stroke: "var(--oh-content)", strokeWidth: 1.5 },
          "& .glow": { fill: "var(--oh-lamp)", opacity: 0.16 },
          "& .hit": { fill: "transparent", stroke: "transparent", strokeWidth: 5, pointerEvents: "all" },
          "& .country": { cursor: "default", outline: "none" },
          "& a.country": { cursor: "pointer" },
          "& .country:hover .glow, & .country:focus-visible .glow, & .picked .glow": { opacity: 0.42 },
          "& .country:focus-visible .lamp, & .picked .lamp": { stroke: "var(--oh-label)", strokeWidth: 2 },
        }}
      >
        <path className="land" d={land} aria-hidden />
        {shown.map((c) => (
          <path key={c.code} className="on" d={countries[c.code].d} strokeWidth={1.7 + (c.weight ?? 0.4) * 1.6} aria-hidden />
        ))}
        {/* The biggest first, so a small neighbour's lamp stays on top. */}
        {[...shown]
          .sort((a, b) => (b.weight ?? 0) - (a.weight ?? 0))
          .map((c) => {
            const [x, y] = countries[c.code].at;
            // Area follows the weight, so twice the Macs looks like twice the light.
            const r = c.weight === undefined ? 4.5 : 3.5 + Math.sqrt(c.weight) * 12;
            const marks = (
              <>
                <path className="hit" d={countries[c.code].d} />
                <circle className="glow" cx={x} cy={y} r={r * 2.1} />
                <circle className="lamp" cx={x} cy={y} r={r} />
              </>
            );
            const shared = {
              className: `country${picked === c.code ? " picked" : ""}`,
              "aria-label": c.detail ? `${c.name}: ${c.detail}` : c.name,
              onPointerEnter: () => setOver(c.code),
              onPointerLeave: () => setOver(null),
              onFocus: () => setOver(c.code),
              onBlur: () => setOver(null),
            };
            return c.href ? (
              <a key={c.code} href={c.href} aria-current={picked === c.code || undefined} {...shared}>
                {marks}
              </a>
            ) : (
              <g key={c.code} role="img" {...shared}>
                {marks}
              </g>
            );
          })}
      </Box>
      {at && place && (
        <Box
          aria-hidden
          sx={{
            position: "absolute",
            left: `clamp(80px, ${(place[0] / world.width) * 100}%, calc(100% - 80px))`,
            top: `${(place[1] / world.height) * 100}%`,
            transform: "translate(-50%, calc(-100% - 22px))",
            pointerEvents: "none",
            bgcolor: "var(--oh-elevated)",
            boxShadow: "var(--oh-shadow-card)",
            borderRadius: "10px",
            px: 1.5,
            py: 0.75,
            whiteSpace: "nowrap",
            zIndex: 2,
          }}
        >
          <Typography sx={{ fontSize: 14, fontWeight: 600 }}>{at.name}</Typography>
          {at.detail && <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)" }}>{at.detail}</Typography>}
        </Box>
      )}
    </Box>
  );
}
