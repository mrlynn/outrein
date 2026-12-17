#!/bin/bash
# Outrein self-hosted runner: job-started hook.
#
# The runner runs this before every job (ACTIONS_RUNNER_HOOK_JOB_STARTED in the
# runner's .env). A non-zero exit fails the job before any of its steps run.
#
# The workflows already keep fork pull requests on GitHub's runners, but a fork
# can edit a workflow in its pull request, so this check lives on the Mac where
# a pull request cannot change it. It allows only:
#   - this repository (OUTREIN_REPO, set by setup.sh)
#   - push, schedule and workflow_dispatch events
#   - pull_request events whose head branch is in this repository (forks refused)
# Anything else (pull_request_target, issue_comment, workflow_run, ...) is refused.

set -u
allowed_repo="${OUTREIN_REPO:-mrlynn/outrein}"

# Prints pull_request.head.repo.full_name from the event payload (JXA ships with
# every macOS, so this needs no jq or Python).
read_head_repo_js='
ObjC.import("Foundation");
function run(argv) {
  const text = $.NSString.stringWithContentsOfFileEncodingError(argv[0], $.NSUTF8StringEncoding, null);
  if (!text || text.isNil()) return "";
  const pr = JSON.parse(text.js).pull_request || {};
  return (pr.head && pr.head.repo && pr.head.repo.full_name) || "";
}'

refuse() {
  echo "::error::Refused by the Mac runner's safety hook: $1"
  echo "This runner only runs trusted jobs from $allowed_repo. See docs/self-hosted-runner.md."
  exit 1
}

[ "${GITHUB_REPOSITORY:-}" = "$allowed_repo" ] || refuse "repository '${GITHUB_REPOSITORY:-unknown}' is not $allowed_repo"

case "${GITHUB_EVENT_NAME:-}" in
  push|schedule|workflow_dispatch)
    exit 0 ;;
  pull_request)
    [ -r "${GITHUB_EVENT_PATH:-}" ] || refuse "no event payload to check"
    head_repo=$(/usr/bin/osascript -l JavaScript -e "$read_head_repo_js" "$GITHUB_EVENT_PATH" 2>/dev/null)
    [ -n "$head_repo" ] || refuse "could not read the pull request's head repository"
    [ "$head_repo" = "$allowed_repo" ] || refuse "pull request from fork $head_repo"
    exit 0 ;;
  *)
    refuse "event '${GITHUB_EVENT_NAME:-unknown}' is not allowed on this runner" ;;
esac
