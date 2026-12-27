import type { CSSProperties } from "react";

function assetUrl(src: string | { src: string }) {
  return typeof src === "string" ? src : src.src;
}

export function FeatherPlate({
  light,
  dark,
  width,
  height,
  className,
}: {
  light: string | { src: string };
  dark: string | { src: string };
  width: number;
  height: number;
  className?: string;
}) {
  return (
    <picture>
      <source srcSet={assetUrl(dark)} media="(prefers-color-scheme: dark)" />
      <img
        className={className}
        src={assetUrl(light)}
        alt=""
        width={width}
        height={height}
        loading="lazy"
        style={{ width, height: "auto" } as CSSProperties}
      />
    </picture>
  );
}
