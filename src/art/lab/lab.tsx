/**
 * The plate lab: the long plate on its own, for tuning and for recording.
 * Open /src/art/lab/index.html on the Vite dev server.
 *
 * ?scheme=dark  ?time=dawn|day|dusk|night  ?weather=clear|rain|mist|snow
 * ?at=windmill|fields|village|harbor|lighthouse|gate  ?tour=1 (glide between places)
 * ?drift=7  ?ui=0 (hide the controls)
 */
import { useEffect, useState } from "react";
import ReactDOM from "react-dom/client";
import { Panorama } from "../Panorama";
import { LANDMARKS, type Landmark, type Season, type TimeOfDay, type Weather } from "../land";
import "../../styles/native.css";

const q = new URLSearchParams(location.search);
const scheme = q.get("scheme") === "dark" ? "dark" : "light";
document.documentElement.setAttribute("data-oh-scheme", scheme);
document.documentElement.style.colorScheme = scheme;
document.body.style.margin = "0";
document.body.style.background = "var(--oh-content)";

const GREETINGS: Record<Landmark, string> = {
  windmill: "Two threads are turning over.",
  fields: "The garden plan is coming up.",
  village: "Evening, Michael.",
  harbor: "A slow Saturday.",
  lighthouse: "Still up? I'll keep a light on.",
  gate: "Welcome back.",
  orchard: "Plenty ripening in the Lab.",
  bridge: "Ollama and LM Studio, both answering.",
  wood: "A quiet one. Somewhere to think.",
};

function Lab() {
  const [time, setTime] = useState<TimeOfDay | undefined>((q.get("time") as TimeOfDay) || undefined);
  const [weather, setWeather] = useState<Weather>((q.get("weather") as Weather) || "clear");
  const season = (q.get("season") as Season) || undefined;
  const [at, setAt] = useState<Landmark>((q.get("at") as Landmark) || "windmill");
  const [key, setKey] = useState(0);
  const tour = q.get("tour") === "1";
  useEffect(() => {
    if (!tour) return;
    const order = Object.keys(LANDMARKS) as Landmark[];
    const id = setInterval(() => setAt((a) => order[(order.indexOf(a) + 1) % order.length]), 9000);
    return () => clearInterval(id);
  }, [tour]);
  // The recorder drives the lab through this.
  useEffect(() => {
    (window as unknown as { __lab: unknown }).__lab = { setAt, setTime, setWeather };
  }, []);
  const ui = q.get("ui") !== "0";
  return (
    <div style={{ maxWidth: 820, margin: "0 auto", padding: "40px 48px", fontFamily: "var(--oh-font-serif, Georgia, serif)", color: "var(--oh-label)" }}>
      <div style={{ margin: "0 -32px" }}>
        <Panorama key={key} time={time} weather={weather} at={at} drift={Number(q.get("drift") ?? 7)} still={q.get("still") === "1"} season={season} busy={q.get("busy") === "1"} />
      </div>
      <h1 style={{ fontWeight: 500, fontSize: 44, letterSpacing: "-0.015em", margin: "22px 0 0" }}>{GREETINGS[at]}</h1>
      {ui && (
        <div style={{ display: "flex", gap: 16, marginTop: 24, flexWrap: "wrap", fontSize: 14 }}>
          <Pick label="Time" value={time ?? "clock"} options={["clock", "dawn", "day", "dusk", "night"]} onChange={(v) => setTime(v === "clock" ? undefined : (v as TimeOfDay))} />
          <Pick label="Weather" value={weather} options={["clear", "rain", "mist", "snow"]} onChange={(v) => setWeather(v as Weather)} />
          <Pick label="Place" value={at} options={Object.keys(LANDMARKS)} onChange={(v) => setAt(v as Landmark)} />
          <button onClick={() => setKey((k) => k + 1)}>Cut it again</button>
        </div>
      )}
    </div>
  );
}

function Pick({ label, value, options, onChange }: { label: string; value: string; options: string[]; onChange: (v: string) => void }) {
  return (
    <label>
      {label}{" "}
      <select value={value} onChange={(e) => onChange(e.target.value)}>
        {options.map((o) => (
          <option key={o}>{o}</option>
        ))}
      </select>
    </label>
  );
}

ReactDOM.createRoot(document.getElementById("root")!).render(<Lab />);
