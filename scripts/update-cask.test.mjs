import { describe, expect, it } from "vitest";
import { renderCask, shaFromSums } from "./update-cask.mjs";

describe("renderCask", () => {
  it("writes version, sha256, the GitHub dmg url, the CLI binary, and zap only", () => {
    const rb = renderCask("0.6.0", "6965180a5070177fb43c5886bf0103e6a1378bb1f9a4ba302e22e9a7befdf6b9");
    expect(rb).toContain('version "0.6.0"');
    expect(rb).toContain('sha256 "6965180a5070177fb43c5886bf0103e6a1378bb1f9a4ba302e22e9a7befdf6b9"');
    expect(rb).toContain("releases/download/v#{version}/Outrein.dmg");
    expect(rb).toContain('binary "#{appdir}/Outrein.app/Contents/MacOS/outrein"');
    expect(rb).toContain('zap trash: "~/Library/Application Support/com.outrein.app"');
    expect(rb).not.toContain("uninstall");
    expect(rb).not.toContain("no-quarantine");
  });

  it("reads the dmg checksum from SHA256SUMS.txt", () => {
    expect(shaFromSums("abc\n6965180a5070177fb43c5886bf0103e6a1378bb1f9a4ba302e22e9a7befdf6b9  Outrein.dmg\n")).toBe(
      "6965180a5070177fb43c5886bf0103e6a1378bb1f9a4ba302e22e9a7befdf6b9",
    );
  });
});
