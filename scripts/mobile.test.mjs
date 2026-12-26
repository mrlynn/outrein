import { expect, it } from "vitest";
import { withFolders } from "./mobile.mjs";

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
