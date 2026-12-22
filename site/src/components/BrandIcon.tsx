/**
 * The app icon beside the wordmark. Decorative: the parent link already
 * names the destination, so the image stays out of the accessibility tree.
 */
export function BrandIcon({ size = 32 }: { size?: number }) {
  return (
    <picture style={{ display: "block", lineHeight: 0, flexShrink: 0 }}>
      <source
        type="image/webp"
        srcSet="/brand-icon-32.webp 1x, /brand-icon-64.webp 2x, /brand-icon-96.webp 3x"
      />
      <img
        src="/brand-icon-32.png"
        srcSet="/brand-icon-32.png 1x, /brand-icon-64.png 2x, /brand-icon-96.png 3x"
        width={size}
        height={size}
        alt=""
        decoding="async"
        style={{
          display: "block",
          width: size,
          height: size,
        }}
      />
    </picture>
  );
}
