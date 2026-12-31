#!/usr/bin/env bash
# Whether jobs of this workflow run count as passed for a required check.
# GitHub does not always have a Mac. A job it never gives one ends
# "cancelled" after about 15 minutes, with no runner name and no steps: it
# tested nothing and failed nothing. That passes here, for macOS jobs only,
# and the run says so. A job that got its machine and failed, timed out or
# was cancelled fails the check, as does one that is not in the run.
# Usage: scripts/ci-jobs-passed.sh <job name>...
# Environment: GH_TOKEN (actions: read) and what GitHub Actions sets.
set -euo pipefail

st=0
for name in "$@"; do
  verdict=$(JOB=$name gh api "repos/$GITHUB_REPOSITORY/actions/runs/$GITHUB_RUN_ID/attempts/$GITHUB_RUN_ATTEMPT/jobs?per_page=100" --jq '
    [.jobs[] | select(.name == env.JOB)] | last
    | if . == null then "not in this run"
      elif .conclusion == "cancelled" and (.runner_name // "") == "" and (.steps | length) == 0 then "no machine"
      else .conclusion // .status end')
  echo "$name: $verdict"
  case "$verdict:$name" in
    success:*|skipped:*) ;;
    "no machine":*mac[oO][sS]*)
      echo "::warning title=macOS was not tested::GitHub gave \"$name\" no machine, so this run did not test it. Re-run the job to test it." ;;
    *) st=1 ;;
  esac
done
exit $st
