"use client";
import { useEffect, useRef, useState } from "react";
import { quillDrawMs, readMotionEnv } from "@/lib/siteMotion";

export function QuillDivider() {
  const ref = useRef<SVGSVGElement>(null);
  const [drawn, setDrawn] = useState(false);
  const [ms, setMs] = useState(640);

  useEffect(() => {
    const env = readMotionEnv();
    setMs(quillDrawMs(env.reducedMotion));
    if (env.reducedMotion) {
      setDrawn(true);
      return;
    }
    const node = ref.current;
    if (!node) return;
    const io = new IntersectionObserver(([entry]) => {
      if (!entry?.isIntersecting || document.hidden) return;
      setDrawn(true);
      io.disconnect();
    }, { threshold: 0.6 });
    io.observe(node);
    const onVis = () => {
      if (document.hidden) node.style.setProperty("animation-play-state", "paused");
    };
    document.addEventListener("visibilitychange", onVis);
    return () => {
      io.disconnect();
      document.removeEventListener("visibilitychange", onVis);
    };
  }, []);

  return (
    <div
      className="oh-quill"
      data-drawn={drawn || undefined}
      style={{ ["--oh-quill-ms" as string]: `${ms}ms` }}
    >
      <svg
        ref={ref}
        viewBox="0 0 520 28"
        aria-hidden
        focusable="false"
      >
        <path d="M12 17 C 78 7, 128 23, 186 14 S 286 7, 344 16 S 428 23, 508 12" />
        <path className="oh-quill-hair" d="M18 18.4 C 82 9.2, 132 24.2, 188 15.4 S 288 8.6, 346 17.2 S 426 24.2, 502 13.4" />
      </svg>
      <span className="oh-quill-veil" aria-hidden />
    </div>
  );
}
