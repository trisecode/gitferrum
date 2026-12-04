#!/usr/bin/env bash
# Generates the git repository used by the Rust tests at tests/fixtures/test-repo.
# The fixture is gitignored; run this script before `cargo test`.
#
# Resulting history (6 commits):
#   initial -> file1 -> (feature-branch: feature) -> file2 -> merge -> post-merge
# Plus: tag v0.1.0, an unstaged change to file1.txt and an untracked unstaged.txt.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
REPO="$ROOT/tests/fixtures/test-repo"

rm -rf "$REPO"
mkdir -p "$REPO"
cd "$REPO"

export GIT_AUTHOR_NAME="Test User" GIT_AUTHOR_EMAIL="test@test.com"
export GIT_COMMITTER_NAME="Test User" GIT_COMMITTER_EMAIL="test@test.com"

commit_at() {
  # Strictly increasing timestamps keep the commit order deterministic.
  local ts="$1"; shift
  GIT_AUTHOR_DATE="@$ts +0000" GIT_COMMITTER_DATE="@$ts +0000" git commit -q "$@"
}

git init -q -b main
git config user.name "Test User"
git config user.email "test@test.com"
git config commit.gpgsign false
git config tag.gpgsign false

echo "# Test repo" > README.md
git add README.md
commit_at 1700000000 -m "Initial commit"

echo "line 1" > file1.txt
git add file1.txt
commit_at 1700000100 -m "Add file1"

git checkout -q -b feature-branch
echo "feature work" > feature.txt
git add feature.txt
commit_at 1700000200 -m "Add feature"

git checkout -q main
echo "line 2" > file2.txt
git add file2.txt
commit_at 1700000300 -m "Add file2"

GIT_AUTHOR_DATE="@1700000400 +0000" GIT_COMMITTER_DATE="@1700000400 +0000" \
  git merge -q --no-ff feature-branch -m "Merge feature-branch"
git tag v0.1.0

echo "after merge" > file3.txt
git add file3.txt
commit_at 1700000500 -m "Post-merge commit"

# Working tree state expected by the status/diff tests
echo "modified line" >> file1.txt
echo "untracked" > unstaged.txt

echo "Fixture created at $REPO"
