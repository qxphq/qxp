#!/usr/bin/env bash
set -euo pipefail

# Publishes the repository to GitHub as a single commit, replacing the
# public history:
#
#   scripts/github-push.sh
#
# Commits the index as it stands (HEAD plus anything staged) on a temporary
# orphan branch, force-pushes it to main of git@github.com:qxpchat/<repo>.git
# (no remote is stored), then returns to the branch it started on. Needs an
# SSH key with push rights to the qxpchat organization. The public history is
# overwritten and cannot be restored from here: run it only when asked
# (AGENTS.md).
repo=$(basename "$(git rev-parse --show-toplevel)")
url="git@github.com:qxpchat/${repo}.git"
tmp="sq-tmp"

curr=$(git rev-parse --abbrev-ref HEAD)
[ "$curr" = "$tmp" ] && curr="main"  # previous run may have left us on sq-tmp

[ "$(git rev-parse --abbrev-ref HEAD)" = "$tmp" ] && git checkout -q "$curr"
git branch -D "$tmp" 2>/dev/null || true
# An orphan branch starts with HEAD's tree and no history: one root commit.
git checkout --orphan "$tmp"

now=$(date -Iseconds)
export GIT_AUTHOR_DATE="$now" GIT_COMMITTER_DATE="$now"
git commit -m "Squash $now" --allow-empty
unset GIT_AUTHOR_DATE GIT_COMMITTER_DATE

git push "$url" "$tmp:main" --force

git checkout "$curr"
git branch -D "$tmp"

echo "Pushed $repo => main ($url)"
