/** An engraved garden gate, for the places where work waits for the person's yes. */
export function GardenGate({ size }: { size: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 44 46" aria-hidden fill="none" stroke="currentColor" strokeWidth={1.7} strokeLinecap="round" strokeLinejoin="round">
      <path d="M4 44V9l2.500-4L9 9v35M35 44V9l2.500-4L40 9v35M9 20h26M9 33h26M10 33 34 20M12 15v23M17 13.200V38M22 12.600V38M27 13.200V38M32 15v23" />
      <path d="M1 44h42M5 15h3M5 24h3M5 36h3M36 18h3M36 29h3" strokeWidth={1} />
    </svg>
  );
}
