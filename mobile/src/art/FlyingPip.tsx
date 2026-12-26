import wings from "../../../src/art/pip/flight.png";

/** Pip on the wing. The four drawings are the ones that deliver the morning paper on the Mac. */
export function FlyingPip({ size = 120 }: { size?: number }) {
  return <span aria-hidden className="flying-pip" style={{ width: size, height: size, backgroundImage: `url(${wings})` }} />;
}
