import { expect, it } from "vitest";
import { withFolders, withNetwork } from "./mobile.mjs";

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

it("links what the network needs in every build setting, once", () => {
  const project = "a = {\n\t\tPRODUCT_BUNDLE_IDENTIFIER = x;\n};\nb = {\n\t\tPRODUCT_BUNDLE_IDENTIFIER = x;\n};";
  const once = withNetwork(project);
  expect(once.match(/-framework SystemConfiguration -lresolv/g)).toHaveLength(2);
  expect(withNetwork(once)).toBe(once);
});
