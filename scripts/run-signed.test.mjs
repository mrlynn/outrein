import { execFileSync } from "node:child_process";
import { chmodSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { afterEach, beforeEach, expect, it } from "vitest";

const script = join(import.meta.dirname, "run-signed.sh");
const RELEASE = `  1) AAAA "Developer ID Application: Pip (TEAM123456)"`;
const DEVELOPMENT = `  2) BBBB "Apple Development: Pip (TEAM123456)"`;
const OWN = `  3) CCCC "My own certificate"`;

let dir;
const program = (name, body) => {
  const path = join(dir, name);
  writeFileSync(path, `#!/bin/sh\n${body}\n`);
  chmodSync(path, 0o755);
  return path;
};
beforeEach(() => {
  dir = mkdtempSync(join(tmpdir(), "run-signed-"));
  program("codesign", `echo "$@" >> "${dir}/signed"`);
});
afterEach(() => rmSync(dir, { recursive: true, force: true }));

/** Runs a program through the script, on a Mac with these certificates. */
function run({ certificates = [], name = "outrein", env = {} }) {
  program("security", `cat <<'LIST'\n${certificates.join("\n")}\nLIST`);
  const app = program(name, `printf '<%s>' "$@"; exit "\${LEAVE:-0}"`);
  const out = execFileSync(script, [app, "list", "two words"], {
    encoding: "utf8",
    stdio: "pipe",
    env: { PATH: `${dir}:${process.env.PATH}`, ...env },
  });
  // Whatever happens with the signature, the app runs with what it was given.
  expect(out).toBe("<list><two words>");
  try {
    return readFileSync(join(dir, "signed"), "utf8");
  } catch {
    return "";
  }
}

it("signs with the certificate of releases first", () => {
  const signed = run({ certificates: [OWN, DEVELOPMENT, RELEASE] });
  expect(signed).toContain("--sign AAAA --identifier com.outrein.app --options runtime");
});

it("signs with a development certificate when that is all there is", () => {
  expect(run({ certificates: [OWN, DEVELOPMENT] })).toContain("--sign BBBB");
});

it("leaves the app as it is without a certificate from Apple", () => {
  expect(run({ certificates: [OWN] })).toBe("");
});

it("leaves tests, CI and a person who said no alone", () => {
  const certificates = [RELEASE];
  expect(run({ certificates, name: "outrein_lib-1a2b" })).toBe("");
  expect(run({ certificates, env: { CI: "true" } })).toBe("");
  expect(run({ certificates, env: { OUTREIN_DEV_SIGN: "off" } })).toBe("");
});

it("uses the certificate it was told to", () => {
  expect(run({ certificates: [RELEASE], env: { OUTREIN_DEV_SIGN: "DDDD" } })).toContain("--sign DDDD");
});

it("still starts the app when signing fails", () => {
  program("codesign", `echo "User interaction is not allowed." >&2; exit 1`);
  expect(run({ certificates: [RELEASE] })).toBe("");
});

it("passes on how the app ended", () => {
  expect(() => run({ env: { LEAVE: "3" } })).toThrow(expect.objectContaining({ status: 3 }));
});
