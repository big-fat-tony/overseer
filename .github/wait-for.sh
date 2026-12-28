#!/usr/bin/env bash
# wait-for.sh JOB ARTIFACT DIR: waits until the job of this same run that is called JOB has succeeded, and then fetches what it handed over.
# So a job can get ready beside the one it needs, instead of starting after it. Ends with a fault if that job does not succeed.
set -euo pipefail
job=$1 artifact=$2 dir=$3 run="repos/$GITHUB_REPOSITORY/actions/runs/$GITHUB_RUN_ID"
for _ in $(seq "${TRIES:-300}"); do
  # (an answer that did not get through is asked for again)
  state=$(JOB=$job gh api "$run/jobs?filter=latest&per_page=100" --jq '.jobs[] | select(.name == env.JOB) | .conclusion // "open"' || echo open)
  case $state in
    success) gh run download "$GITHUB_RUN_ID" -R "$GITHUB_REPOSITORY" -n "$artifact" -D "$dir"; exit ;;
    open | "") sleep 2 ;;
    *) echo "::error::$job: $state"; exit 1 ;;
  esac
done
echo "::error::$job did not end in time"; exit 1
