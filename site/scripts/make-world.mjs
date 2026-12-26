// Draws the engraved world in src/lib/usage/world.json: each country as the
// parts of evenly spaced level lines that cross it, the way the app's plates
// are cut. The file is committed, so the site needs none of these packages.
//
//   npm i --no-save world-atlas@2 topojson-client@3 d3-geo@3 i18n-iso-countries@7
//   node scripts/make-world.mjs
//
// Shapes are Natural Earth's (public domain).
import { createRequire } from "node:module";
import { writeFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { geoArea, geoBounds, geoCentroid, geoContains, geoEqualEarth } from "d3-geo";
import { feature } from "topojson-client";

const require = createRequire(import.meta.url);
const topology = require("world-atlas/countries-50m.json");
const iso = require("i18n-iso-countries");

const WIDTH = 1000;
const GAP = 4.6; // between lines
const STEP = 1.5; // along a line
const NORTH = 78;
const SOUTH = -56;

// Shapes Natural Earth draws without a country number.
const NAMED = { Kosovo: "XK", Somaliland: "SO", "N. Cyprus": "CY" };

const projection = geoEqualEarth().rotate([-11, 0]).fitWidth(WIDTH, { type: "Sphere" });
const top = projection([11, NORTH])[1];
const height = Math.ceil(projection([11, SOUTH])[1] - top);

const shapes = feature(topology, topology.objects.countries)
  .features.map((f) => ({ f, code: iso.numericToAlpha2(f.id) ?? NAMED[f.properties.name] }))
  .filter(({ f, code }) => {
    if (!code) console.warn("no code:", f.properties.name);
    return code && code !== "AQ";
  })
  .map((s) => ({ ...s, box: geoBounds(s.f) }));

const inBox = ([[w, s], [e, n]], [x, y]) => y >= s && y <= n && (w <= e ? x >= w && x <= e : x >= w || x <= e);
const round = (n) => Math.round(n * 10) / 10;

const paths = {};
let last = null;
for (let y = GAP / 2; y < height; y += GAP) {
  let run = null;
  const close = () => {
    if (run) (paths[run.code] ??= []).push(`M${round(run.from)} ${round(y)}H${round(run.to)}`);
    run = null;
  };
  for (let x = 0; x <= WIDTH; x += STEP) {
    const at = projection.invert([x, y + top]);
    // Past the edge of the map, the inverse wraps around.
    const back = at && projection(at);
    const on = back && Math.abs(back[0] - x) < 0.5 && Math.abs(at[0]) <= 180;
    const hits = (s) => inBox(s.box, at) && geoContains(s.f, at);
    const hit = on ? (last && hits(last) ? last : shapes.find(hits)) : undefined;
    if (hit) last = hit;
    if (run && run.code !== hit?.code) close();
    if (hit) run ? (run.to = x) : (run = { code: hit.code, from: x, to: x + 0.6 });
  }
  close();
}

// The light sits on a country's largest piece, so France's isn't in the Atlantic.
const countries = {};
for (const { f, code } of shapes) {
  const pieces = f.geometry.type === "MultiPolygon" ? f.geometry.coordinates.map((c) => ({ type: "Polygon", coordinates: c })) : [f.geometry];
  const main = pieces.reduce((a, b) => (geoArea(b) > geoArea(a) ? b : a));
  const size = geoArea(main);
  if (countries[code] && countries[code].size >= size) continue;
  const [x, y] = projection(geoCentroid(main));
  countries[code] = { at: [round(x), round(y - top)], size };
}
for (const [code, c] of Object.entries(countries)) countries[code] = { at: c.at, d: (paths[code] ?? []).join("") };

const out = fileURLToPath(new URL("../src/lib/usage/world.json", import.meta.url));
writeFileSync(out, `${JSON.stringify({ width: WIDTH, height, countries })}\n`);
console.log(`${Object.keys(countries).length} countries, ${height} high`);
