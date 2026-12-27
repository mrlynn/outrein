import { expect, test, vi } from "vitest";
import { fit, gather, PICTURES } from "./link/bring";

vi.stubGlobal("URL", Object.assign(URL, { createObjectURL: () => "blob:x" }));
const file = (name: string, type: string) => new File(["x"], name, { type });

test("a picture is made to fit, and a small one is left as it is", () => {
  expect(fit(4032, 3024)).toEqual({ width: 2048, height: 1536 });
  expect(fit(300, 9000)).toEqual({ width: 68, height: 2048 });
  expect(fit(640, 480)).toEqual({ width: 640, height: 480 });
});

test("what Pip can’t read is left out, and says so", async () => {
  const shrink = async () => new Blob(["small"]);
  const some = await gather([], [file("a.pdf", "application/pdf"), file("b.mov", "video/quicktime"), file("c.jpg", "image/jpeg")], shrink);
  expect(some.drafts.map((d) => d.name)).toEqual(["a.pdf", "Photo"]);
  expect(some.problem).toContain("b.mov");
  const many = await gather([], Array.from({ length: PICTURES + 1 }, () => file("p.jpg", "image/jpeg")), shrink);
  expect(many.drafts).toHaveLength(PICTURES);
  expect(many.problem).toContain("8 photos");
  const broken = await gather([], [file("p.jpg", "image/jpeg")], () => Promise.reject(new Error()));
  expect(broken).toMatchObject({ drafts: [], problem: "p.jpg couldn’t be opened." });
});
