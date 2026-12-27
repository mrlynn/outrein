import { expect, it } from "vitest";
import { printOf, teamOf, withFolders } from "./mobile.mjs";

const step = String.raw`shellScript = "npm run -- tauri ios xcode-script -v --platform \"${"$"}{PLATFORM_DISPLAY_NAME:?}\"\n";`;

it("puts the folders in front of Xcode's PATH, once", () => {
  const once = withFolders(step, ["/Users/me/.cargo/bin", "/opt/homebrew/bin"]);
  expect(once).toBe(
    step.replace("npm", () => String.raw`export PATH=\"/Users/me/.cargo/bin:/opt/homebrew/bin:$PATH\"\nnpm`),
  );
  expect(withFolders(once, ["/Users/me/.cargo/bin", "/opt/homebrew/bin"])).toBe(once);
  expect(withFolders(once, ["/other"])).toBe(step.replace("npm", () => String.raw`export PATH=\"/other:$PATH\"\nnpm`));
});

it("leaves other steps alone", () => {
  expect(withFolders('shellScript = "echo hi";', ["/a"])).toBe('shellScript = "echo hi";');
});

it("keeps the signing team that was picked", () => {
  expect(teamOf("a;\nDEVELOPMENT_TEAM = ABCDE12345;\n")).toBe("ABCDE12345");
  expect(teamOf('DEVELOPMENT_TEAM = "ABCDE12345";')).toBe("ABCDE12345");
  expect(teamOf('DEVELOPMENT_TEAM = "";')).toBeUndefined();
});

it("makes the project again only when its template has changed", () => {
  expect(printOf("a")).toBe(printOf("a"));
  expect(printOf("a")).not.toBe(printOf("b"));
});
