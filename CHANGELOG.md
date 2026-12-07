# Changelog

## 0.2.0

The biggest release so far: almost everything you need day to day, without leaving the app.

### Graph and history
- Faster commit graph for large repositories: the history is laid out once and cached, only visible rows are drawn, and edges follow their lanes.
- Drag a branch onto another to merge, rebase or fast-forward it, or onto a remote branch to push it.
- Select several commits to cherry-pick, revert or squash them together.
- Filter the graph by branch, author ("only mine") or date.
- Search commit messages, authors and SHAs, the commits that touched a file (`path:`), or the ones that added or removed some text (`code:`).
- Compare two branches, two commits, or a commit with HEAD.
- File history (renames followed) and blame.
- Undo and redo (`Cmd/Ctrl+Z`) for commits, amends, checkouts, merges, pulls, rebases, cherry-picks, reverts and resets.
- Author initials with colors, and photos when you turn them on.

### Changes and commits
- Stage, unstage or discard single hunks or lines.
- Unified or side-by-side diffs with syntax colors and changed words highlighted, plus image diffs (side by side, swipe, onion skin).
- Edit files in the app.
- Credit co-authors picked from the repository's authors.
- When a commit hook refuses a commit, see everything it printed, and commit without hooks if you choose.
- Fix up an older commit with the staged changes.
- Stash only some files, see what a stash holds, or turn a stash into a branch.
- Copy, save and apply patches.
- Add files to `.gitignore` from the Changes panel; open files in your editor or show them in Finder.

### Branches, merges and rebases
- Before merging or rebasing, see whether it would conflict and in which files.
- Resolve conflicts block by block in the built-in editor, or in your own merge tool.
- Interactive rebase: reorder by dragging; pick, reword, edit, squash, fixup or drop. Warns when a reorder puts a commit before one it builds on.
- Clean up branches already merged or whose remote branch is gone.
- Git Flow: set it up, then start and finish features, releases and hotfixes. Finishing again after a conflict picks up where it stopped.
- Bisect, reflog (recover lost commits), worktrees, submodules and Git LFS.

### Remotes and hosting services
- Fetch, pull and push show progress and can be cancelled; sign in over HTTPS from the app; manage remotes; choose the pull mode.
- Pull and merge requests on GitHub, GitLab (also self-hosted), Bitbucket and Azure DevOps: list, create and check them out (forks too), and review them in the app (files, checks, reviews, comments) to approve, request changes or comment.
- CI status on pull requests and on commits in the graph.
- Issues, with a button to make a branch for one.
- **Launchpad** (`Cmd/Ctrl+Shift+K`) and **workspaces**: every repository's branch, sync state and changes, plus their pull requests (the ones waiting on your review first) and issues.
- **Jira, Linear and Azure DevOps Boards**: the work assigned to you shows in the Launchpad, with a button to create a branch for each item.
- **SSH keys**: create one, add it to GitHub, GitLab or Bitbucket, and test the connection.

### AI assistant (optional)
- Writes commit messages, pull request titles and descriptions, and one message for squashed commits.
- Explains a commit, reviews your changes before you commit, and proposes conflict resolutions to check before saving.
- Works with your subscription through the official CLI (Claude Code, Codex, Antigravity), the Anthropic API, or any OpenAI-compatible server, including a local Ollama or LM Studio. Keys are kept in the system keychain.

### More
- Commit and tag signing (GPG, SSH, X.509), signature checks, and identity profiles applied per repository.
- Create a repository from the app.
- Integrated terminal, external diff and merge tools, a light theme, and configurable keyboard shortcuts.
- Settings redesigned.
- Works the same whatever language your git speaks.
