import { useContext, useEffect, useRef } from "react";
import { createPortal } from "react-dom";
import { PipPreferences } from "../art/pip/Pip";
import wings from "../art/pip/flight.png";

let delivered = "";
export function Delivery({ day, target }: { day: string; target: React.RefObject<HTMLButtonElement | null> }) {
  const bird = useRef<HTMLDivElement>(null);
  const { paused, style } = useContext(PipPreferences);
  useEffect(() => {
    const motion = window.matchMedia?.("(prefers-reduced-motion: reduce)");
    if (delivered === day || paused || style !== "illustrated" || motion?.matches || document.hidden) return;
    const el = bird.current;
    const from = document.querySelector<HTMLElement>(".pip-brand");
    const to = target.current;
    if (!el || !from || !to || !el.animate) return;
    const main = to.closest("main");
    let flight: Animation | undefined;
    const timer = window.setTimeout(() => {
      const a = from.getBoundingClientRect(), b = to.getBoundingClientRect();
      if (!a.width || a.left < 0 || b.top < 90 || b.bottom > innerHeight ||
          document.querySelector('[role="dialog"]') || document.hidden) return;
      const x = a.left+a.width/2-31, y = a.top+a.height/2-31;
      const dx = b.right-23-31-x, dy = b.top+b.height/2-31-y;
      if (dx < 55) return;
      delivered = day;
      const frames = Array.from({length:61},(_,i) => {
        const t = i/60;
        const u = t*t*(3-2*t);
        const arc = Math.max(0,Math.min(54,y-4))*Math.sin(t*Math.PI);
        return { transform: `translate3d(${x+dx*u}px,${y+dy*u-arc}px,0) rotate(${-12+22*u}deg)`,
          opacity: Math.min(1,t*14,(1-t)*12) };
      });
      from.classList.add("pip-away");
      main?.classList.add("pip-away");
      el.hidden = false;
      flight = el.animate(frames,{duration:1950,fill:"both"});
      flight.onfinish = finish;
    },650);
    function finish() {
      stop.abort();
      clearTimeout(timer);
      flight?.cancel();
      if (el) el.hidden = true;
      from?.classList.remove("pip-away");
      main?.classList.remove("pip-away");
    }
    const stop = new AbortController();
    for (const event of ["resize","scroll","keydown","pointerdown"])
      window.addEventListener(event,finish,{capture:true,signal:stop.signal});
    window.addEventListener("blur",finish,{signal:stop.signal});
    document.addEventListener("visibilitychange",finish,{signal:stop.signal});
    motion?.addEventListener?.("change",finish,{signal:stop.signal});
    return finish;
  },[day,paused,style,target]);
  return createPortal(<div ref={bird} hidden aria-hidden className="edition-flight">
    <div style={{backgroundImage:`url(${wings})`}}/><i/>
  </div>,document.body);
}
