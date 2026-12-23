export type CliLinkState = "installed" | "notInstalled" | "otherCopy" | "foreign";

export interface CliStatus {
  state: CliLinkState;
  path: string;
  target: string | null;
  binary: string;
  message: string;
  menuLabel: string;
  userPath: string;
  userState: CliLinkState;
  userMessage: string;
  userDirOnPath: boolean;
  pathLine: string;
  needsAdmin: boolean;
  sudoCommand: string;
}

/** Preview and tests: the command is on PATH, pointing at this app. */
export const CLI_PREVIEW_INSTALLED: CliStatus = {
  state: "installed",
  path: "/usr/local/bin/outrein",
  target: "/Applications/Outrein.app/Contents/MacOS/outrein",
  binary: "/Applications/Outrein.app/Contents/MacOS/outrein",
  message: "Installed at /usr/local/bin/outrein",
  menuLabel: "Uninstall Command Line Tool…",
  userPath: "/Users/you/.local/bin/outrein",
  userState: "notInstalled",
  userMessage: "Not installed at /Users/you/.local/bin/outrein",
  userDirOnPath: false,
  pathLine: 'export PATH="$HOME/.local/bin:$PATH"',
  needsAdmin: false,
  sudoCommand:
    "sudo mkdir -p '/usr/local/bin' && sudo ln -sfn '/Applications/Outrein.app/Contents/MacOS/outrein' '/usr/local/bin/outrein'",
};

export const CLI_EXAMPLES = ["outrein --help", "outrein prove --suite quick"] as const;
