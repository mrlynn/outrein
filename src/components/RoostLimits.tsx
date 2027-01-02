import type { RoostStarter, RoostStartJob } from "../api";

const FURTHER = { build: "open a pull request", fix: "push to the pull request", test: "comment on the pull request", review: "comment on the pull request" } as const;

/** What each may do by itself. These are the person's decisions (roost/start.rs). The phone shows them too. */
export function Limits({ tool, job }: { tool: RoostStarter; job: RoostStartJob }) {
  const makes = job === "build" || job === "fix";
  if (tool === "codex") {
    return (
      <>
        <li>It changes files and runs commands by itself. Codex locks those commands in: they can write only in the copy and where temporary files go, and have no internet.</li>
        <li>
          It asks you before it goes further, such as to install something{makes ? ", commit" : ""} or {FURTHER[job]}.
          {!makes && " The comment comes from your GitHub account."}
        </li>
        <li>It can read your other files too. Commands and connected tools you always allow in Codex run without asking, also outside the copy.</li>
      </>
    );
  }
  return (
    <>
      <li>It changes files and runs commands by itself. Claude Code locks those commands in: they can write only in the copy and a temporary folder, and have no internet.</li>
      <li>
        It asks you before a command goes further, such as to install something{makes ? ", commit" : ""} or {FURTHER[job]}.
        {!makes && " The comment comes from your GitHub account."}
      </li>
      <li>It can read most of your other files too. Commands you always allow in Claude Code run without asking, also outside the copy.</li>
    </>
  );
}
