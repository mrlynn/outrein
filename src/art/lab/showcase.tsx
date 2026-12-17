/**
 * The long plate as a page of its own, for showing the idea outside the app.
 * Bundled into one HTML file by hand (see docs/plan-living-plates.md); not part of the app build.
 */
import { useEffect, useState } from "react";
import ReactDOM from "react-dom/client";
import { Panorama } from "../Panorama";
import { LANDMARKS, seasonOf, timeOfDay, type Landmark, type Season, type TimeOfDay, type Weather } from "../land";

const root = document.documentElement;
const media = window.matchMedia("(prefers-color-scheme: dark)");
const syncScheme = () => {
  const t = root.getAttribute("data-theme");
  const dark = t ? t === "dark" : media.matches;
  root.setAttribute("data-oh-scheme", dark ? "dark" : "light");
};
syncScheme();
media.addEventListener("change", syncScheme);
new MutationObserver(syncScheme).observe(root, { attributes: true, attributeFilter: ["data-theme"] });

const PLACES: { at: Landmark; greeting: string; when: string }[] = [
  { at: "windmill", greeting: "Two threads are turning over.", when: "Work is running" },
  { at: "fields", greeting: "The garden plan is coming up.", when: "A project you named" },
  { at: "village", greeting: "Evening. The lights are on.", when: "Evening" },
  { at: "harbor", greeting: "A slow Saturday.", when: "The weekend" },
  { at: "lighthouse", greeting: "Still up? I'll keep a light on.", when: "Late at night" },
  { at: "gate", greeting: "Welcome back.", when: "Back after a while" },
  { at: "orchard", greeting: "Plenty ripening in the Lab.", when: "Lab results waiting" },
  { at: "bridge", greeting: "Ollama and LM Studio, both answering.", when: "More than one server" },
  { at: "wood", greeting: "A quiet one. Somewhere to think.", when: "A quiet day" },
];
const SEASONS: (Season | "today")[] = ["today", "winter", "spring", "summer", "autumn"];
const TIMES: (TimeOfDay | "clock")[] = ["clock", "dawn", "day", "dusk", "night"];
const WEATHER: Weather[] = ["clear", "mist", "rain", "snow"];

const cap = (s: string) => s[0].toUpperCase() + s.slice(1);

function Showcase() {
  const [time, setTime] = useState<TimeOfDay | "clock">("clock");
  const [weather, setWeather] = useState<Weather>("clear");
  const [at, setAt] = useState<Landmark>("windmill");
  const [season, setSeason] = useState<Season | "today">("today");
  const [cut, setCut] = useState(0);
  const [tour, setTour] = useState(false);
  useEffect(() => {
    if (!tour) return;
    const order = Object.keys(LANDMARKS) as Landmark[];
    const id = setInterval(() => setAt((a) => order[(order.indexOf(a) + 1) % order.length]), 8000);
    return () => clearInterval(id);
  }, [tour]);
  const place = PLACES.find((p) => p.at === at)!;
  const shown = time === "clock" ? timeOfDay(new Date().getHours()) : time;
  return (
    <main>
      <div className="plate">
        <Panorama key={cut} time={shown} weather={weather} season={season === "today" ? seasonOf(new Date()) : season} at={at} label={`An engraved landscape at ${shown}, resting on the ${at}`} />
      </div>
      <h1>{place.greeting}</h1>
      <p className="sub">The home screen plate is a window onto one long engraved land. It drifts, and glides to the place the greeting is about.</p>
      <section>
        <h2>Place</h2>
        <div className="places">
          {PLACES.map((p) => (
            <button key={p.at} aria-pressed={p.at === at} onClick={() => { setTour(false); setAt(p.at); }}>
              <b>{cap(p.at === "harbor" ? "harbour" : p.at)}</b>
              <span>{p.when}</span>
            </button>
          ))}
        </div>
      </section>
      <div className="split">
        <section>
          <h2>Time of day</h2>
          <div className="row">
            {TIMES.map((t) => (
              <button key={t} className="chip" aria-pressed={t === time} onClick={() => setTime(t)}>
                {t === "clock" ? `Clock (${timeOfDay(new Date().getHours())})` : cap(t)}
              </button>
            ))}
          </div>
        </section>
        <section>
          <h2>Season</h2>
          <div className="row">
            {SEASONS.map((x) => (
              <button key={x} className="chip" aria-pressed={x === season} onClick={() => setSeason(x)}>
                {x === "today" ? `Today (${seasonOf(new Date())})` : cap(x)}
              </button>
            ))}
          </div>
        </section>
        <section>
          <h2>Weather</h2>
          <div className="row">
            {WEATHER.map((w) => (
              <button key={w} className="chip" aria-pressed={w === weather} onClick={() => setWeather(w)}>
                {cap(w)}
              </button>
            ))}
          </div>
        </section>
      </div>
      <div className="row actions">
        <button className="chip" aria-pressed={tour} onClick={() => setTour((t) => !t)}>{tour ? "Stop the tour" : "Take the tour"}</button>
        <button className="chip" onClick={() => setCut((c) => c + 1)}>Cut the plate again</button>
      </div>
      <p className="note">Move the pointer over the plate to see the bands lean apart. Under Reduce motion the plate is a still print. Outrein, phase 4.</p>
    </main>
  );
}

ReactDOM.createRoot(document.getElementById("root")!).render(<Showcase />);
