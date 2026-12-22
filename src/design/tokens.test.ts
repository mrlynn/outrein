import { describe, expect, it } from "vitest";
import { icon, layout, motion, radius, space, typeScale } from "./tokens";

describe("design tokens", () => {
  it("keeps a 4px spacing scale", () => {
    expect(space[1]).toBe(4);
    expect(space[4]).toBe(16);
    expect(space[7]).toBe(48);
  });

  it("names the type, radius, icon, and layout scales used by the shell", () => {
    expect(typeScale.body).toBe(15);
    expect(typeScale.large).toBe(34);
    expect(radius.sm).toBe(10);
    expect(radius.lg).toBe(16);
    expect(icon.lg).toBe(20);
    expect(layout.page).toBe(1040);
    expect(layout.chat).toBe(800);
    expect(motion.standard).toBe(240);
  });
});
