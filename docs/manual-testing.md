# Manual test checklist: real servers and accounts

The automated suites (`cargo test`, `pnpm test`, `pnpm test:e2e`) use local
repositories only. These checks need real remotes and credentials, so they are
run by hand before merging `develop` into `main`.

Run the app with `pnpm tauri dev`. Use throwaway repositories and tokens with
the smallest scopes that work; revoke the tokens afterwards.

## HTTPS sign-in

| # | Steps | Expected |
|---|-------|----------|
| 1 | Clone a **private** GitHub repo over HTTPS with no saved credentials. | The sign-in dialog opens. With username + a fine-grained token (Contents: read) the clone finishes. |
| 2 | Same, but type a wrong token first. | The dialog opens again; the right token then works. |
| 3 | Sign in with "Remember" ticked, restart the app, fetch. | No dialog: the system credential helper supplies it (Keychain on macOS). |
| 4 | Sign in with "Remember" off, restart, fetch. | The dialog asks again. Nothing was saved (`git credential fill` finds nothing). |
| 5 | Cancel the sign-in dialog. | The operation stops quietly, no error toast, no stuck spinner. |
| 6 | Push a new branch over HTTPS with a token that has Contents: read only. | Git reports 403, which the app treats as a refused sign-in: the dialog opens again. Check the message makes clear the token lacks permission (today it is the same as a wrong token; note it if that is confusing). |
| 7 | Repeat 1 and 3 against GitLab (`https://gitlab.com/...`, personal access token with `read_repository`/`write_repository`). | Same behaviour as GitHub. |
| 8 | Repeat 1 against a self-hosted server (Gitea, GitLab CE or Bitbucket Server), if one is available. | Same behaviour. |

## SSH

| # | Steps | Expected |
|---|-------|----------|
| 9 | Fetch and push a repo whose remote uses an SSH host alias from `~/.ssh/config` (e.g. `git@github.com-work:org/repo.git`). | Works with the key from the agent; no sign-in dialog. |
| 10 | Remove the key from the agent (`ssh-add -D`), fetch. | An SSH authentication error (no sign-in dialog, since SSH keys are not entered in the app). |
| 100 | Settings → SSH keys → New key: Ed25519, name `id_gitferrum_test`, your email, no passphrase. Then Add to account… → github.com → Add key, signed in with a classic token that has `admin:public_key` (or a fine-grained one with "Git SSH keys: write"). Add it again. Then Test connection. Repeat on gitlab.com (token with `api`) and bitbucket.org (app password with Account: write). | `~/.ssh/id_gitferrum_test` (mode 600) and `.pub` exist; the list shows ED25519 256, the SHA256 fingerprint (the same one the service shows) and the comment. The key appears in the account's SSH keys with the title given. Adding it again says the key is already on an account. Test connection says "Connected as <your user>". Delete the key from the accounts and `~/.ssh` afterwards. |
| 101 | Add to account… with a token that cannot manage keys (GitHub: only `repo`). Make a key with a passphrase and Test connection before and after `ssh-add ~/.ssh/<key>`. Make a key with a name that exists. | Without the scope: a message naming the scope needed, no crash. With a passphrase the test fails until the key is in the agent, then connects. A taken name is refused and nothing in `~/.ssh` is overwritten. |

## Network progress, cancel and timeouts

| # | Steps | Expected |
|---|-------|----------|
| 11 | Clone a large repository (e.g. `https://github.com/rust-lang/rust`). | Progress shows phase and percentage, and moves. |
| 12 | Cancel that clone half-way. | Stops within a couple of seconds; the half-cloned folder is removed. |
| 13 | Fetch with the network off (Wi-Fi disabled). | A "could not reach the server" error, not a hang. |
| 14 | Push, pull with each pull mode (merge, rebase, ff-only) on a branch that is behind and ahead. | Each mode does what Settings describes; ff-only explains why it refuses. |

## Pull requests, CI and issues (GitHub, GitLab, Bitbucket, Azure DevOps)

The e2e suite runs these against a local mock of the APIs; these need the real services.

| # | Steps | Expected |
|---|-------|----------|
| 15 | Open a clone of a GitHub repo with open PRs, no token saved. | The PR section asks for a token (the API is only called with one); after signing in the list loads. |
| 16 | Same for a private repo with credentials saved (test 3). | The PR list loads using the saved token. |
| 17 | Create a PR from a pushed branch (draft and non-draft). | The PR appears on GitHub with the title, body, base and draft state chosen. |
| 18 | Check out a PR from a fork. | A local branch with the PR's commits; graph shows it. |
| 19 | Open a PR in the browser from the list. | The PR page opens in the default browser. |
| 19a | On a GitHub repo with Actions, open a PR with a failing job. | The PR row and its head commit in the graph show a red CI badge; the review panel lists each check with a working link. |
| 19b | Approve, request changes and comment on a PR (second account). | Each shows on GitHub; the panel reloads with the new review / comment. |
| 19c | Repeat 15–19b on gitlab.com with a personal access token (`api` scope). | The section is called "Merge requests"; pipelines show as CI; approve works (needs a licence that allows approvals; otherwise an error toast). |
| 19d | Repeat on a self-hosted GitLab (host name containing "gitlab", e.g. `gitlab.example.com`). | Detected as GitLab; the API is called on that host. |
| 19e | Repeat on Bitbucket Cloud with an app password (username + password in the sign-in dialog). | PRs, build statuses, approve / request changes and comments work; issues show only if the repo has the issue tracker on. |
| 19f | Right-click an issue → Create branch for this issue. | The new-branch dialog is filled with `<number>-<title>`; the branch is created and checked out. |

## Signing and profiles

The e2e suite covers SSH signing with a throw-away key. These need your own keys and agents.

| # | Steps | Expected |
|---|-------|----------|
| 20 | Profile with GPG format and your key id, "sign by default" on; use it in a repo; commit. | pinentry asks for the passphrase (if not cached); the commit shows the lock; details say "Good signature". |
| 21 | Same with a GPG key whose public half is not in the keyring of another machine / user. | Details say "Signed, cannot be checked" with the hint. |
| 22 | SSH format with a key held only by 1Password / the agent (`user.signingkey` = public key). | Commit is signed without asking for a file passphrase. |
| 23 | Profile with an SSH key for remotes; push to a host where only that key has access. | Push works (`core.sshCommand` uses the profile key). |
| 24 | Create a signed tag. | `git tag -v <tag>` verifies it. |
| 25 | Two profiles with different remote patterns; open repos from each host. | Each repo suggests the matching profile; "Dismiss" keeps it from asking again for that repo. |

## Worktrees, submodules, LFS

The e2e suite covers worktrees, the reflog, bisect and local submodules. These need real remotes or tools.

| # | Steps | Expected |
|---|-------|----------|
| 26 | Clone a repo with submodules hosted on GitHub over SSH (e.g. with a private submodule). | Sidebar shows them as "not cloned"; Update clones them with your agent's key. |
| 27 | Change a submodule's URL in .gitmodules, Sync URLs, Update. | The new URL is used. |
| 28 | With `git-lfs` installed, open a repo that uses LFS. | LFS section lists patterns and files; files not downloaded are counted; Download fetches them. |
| 29 | Track `*.psd` in a repo, add a .psd, commit, push. | `.gitattributes` staged; the file is stored as a pointer; push uploads the object. |
| 30 | Without `git-lfs` installed, open an LFS repo. | The LFS section warns that it is not installed; nothing breaks. |
| 31 | Bisect a real bug across ~100 commits, using Skip on one that does not build. | The banner counts down; the culprit is found and shown; Stop bisect returns to the branch. |
| 32 | Open a worktree, commit in it, switch back with the repo switcher. | Both repositories stay open; the graph in each shows the new commit on that branch. |

## Diff, tools, terminal, theme

The e2e suite covers word diff, ignore whitespace, image diff, tools defined in `git config`, the terminal, the light theme and rebinding a shortcut.

| # | Steps | Expected |
|---|-------|----------|
| 33 | Settings → Tools → VS Code; open a modified file's diff and click the external-diff button. | VS Code opens a diff of the two versions (needs the `code` command installed). |
| 34 | Same with FileMerge (macOS) and one more installed tool (Beyond Compare, Meld…). | The tool opens with both sides. |
| 35 | In a merge conflict, Merge tool with VS Code; resolve and close the editor tab. | The file is marked resolved; the next conflict (or "All conflicts resolved") shows. Closing without resolving leaves it conflicted with a notice. |
| 36 | No tool chosen and none in git config: click the external-diff button. | A message says to choose one, and Settings → Tools opens. |
| 37 | Launch the built app from Finder (not a terminal) and repeat 33. | Same result: the tool is found even with Finder's short PATH. |
| 38 | Open the terminal, run `vim`, `htop` or `less` on a long file; resize the panel and the window. | Full-screen programs draw correctly and follow the size; Escape goes to the program, not the app. |
| 39 | Terminal with two repositories open: switch repository. | Each repository shows its own shells, still running. |
| 40 | Settings → Tools → External terminal: iTerm / Warp / Ghostty (whatever is installed); palette → Open in external terminal. | That app opens in the repository folder. |
| 41 | Theme: System, then change the OS appearance. | The app follows it live, graph and syntax colors included. |
| 42 | Light theme: go through graph, diff (with word diff), blame, conflict editor, dialogs. | Everything is readable; no dark-only colors left. |
| 43 | Rebind Push to a shortcut, use it; Reset all. | Push runs from the keys; after Reset all, defaults are back and Push has none. |
| 69 | Right-click a branch → Compare with <current>; then Direct, swap (⇄), Ignore whitespace, and the external-diff button on a file. | The commits only in that branch and the diff since they diverged; Direct adds what the current branch changed meanwhile; ⇄ shows the other side; the diff tool opens both commits' versions. Clicking a listed commit opens it with "Back to the comparison" above. |
| 71 | With changes (one untracked file), click the stash icon in the Changes header; type a message, Stash. Then click the stash in the sidebar. | The working copy is clean and the stash is listed at once with the message. Its view shows the branch, the time, "includes untracked files" and every file's diff. Pop brings everything back and removes it from the list. |
| 72 | Select one file, stash with "Only the 1 selected file"; then Apply, Drop (confirm), and "Branch from stash…" on another stash. | Only that file is stashed. Apply keeps the stash; Drop asks first. The branch starts where the stash was made, with its changes, and the stash is gone. |
| 73 | In a real project, Cmd+F and type `code:` followed by a function name. | The commits that added or removed it are found (not those that only edited around it); in each one's diff the name is highlighted. On a large history the first search takes a moment; it does not slow the app down afterwards. |
| 74 | Cmd-click two commits → right-click → Save as patch…; save it; reset the branch back over them; palette → Apply patch… → Choose file. | The save panel offers a name; the dialog lists both commits (oldest first) and the files, "Applies cleanly"; Apply as 2 commits brings them back with their messages and authors. |
| 75 | Right-click a commit → Copy as patch; paste it in Apply patch… on another branch where it conflicts. | The paste is read; a yellow notice explains it does not apply cleanly, with git's reason; Apply to working copy leaves conflict markers to resolve, Apply as commits fails and leaves nothing half done. |
| 76 | Welcome screen → New Repository: pick a folder, type a name, keep "First commit with a README". | The folder is made, the repository opens on `main` with an "Initial commit" holding `README.md # <name>`. |
| 77 | New Repository on a folder that already has files, README unticked; then New Repository on it again. | It opens with "No commits yet", the files listed as untracked with "Select all"; committing them makes the first commit. The second time: "This folder is a repository already", and the dialog keeps what was typed. |
| 78 | Right-click a new file → Ignore all .log files; another → Ignore this file; another → Ignore with a pattern…, edit it. | Each time the files matched leave the list and `.gitignore` gets one line (made if missing, never twice). Escaped special characters (`#`, `!`, `[`) match only that file. |
| 79 | Right-click a committed file that changed → Stop tracking and ignore. | Its removal is staged, the file stays on disk, and `.gitignore` gets `/<path>`; after committing, editing it shows nothing. |
| 80 | Settings → Tools → Editor empty; right-click a changed file → Open in editor; then Show in Finder. Set Editor to "Visual Studio Code" (or another installed editor) and open again. | First the system's app for that kind of file, then Finder with the file selected; then the editor chosen. A name of an app not installed shows the error. |
| 81 | Right-click a file of an old commit that no longer exists → Open in editor. Right-click near the right or bottom edge of the window. Press Escape with a menu open. | "The file is not in the working copy". The menu stays inside the window. Escape closes it. Cmd+K → "Repository: Show in Finder" opens the repository folder. |
| 82 | Interactive rebase: set a commit to Edit, start. Change a file, Continue; then stage it and Continue. | It stops with "Editing <oid> <subject>" and the step (1/3); Skip is hidden. Continue with unstaged changes explains to stage or discard them; staged, they go into that commit and the rebase goes on. |
| 83 | Same, but at the stop commit the change yourself (Commit button), then Continue. | The commit is split: the original, then yours, then the rest. |
| 84 | Open a repository with several authors. | Each row shows the author's initials on a color that stays the same for the same email; the commit details show it larger. No request leaves the app (Little Snitch or a proxy shows none). |
| 85 | Settings → General → Author photos on. | Authors with a Gravatar (or a GitHub no-reply address) get their photo; the rest keep their initials. Turning it off brings the initials back. |
| 86 | Merge button → pick a branch that changes the same lines; then one that doesn't. Drag the first onto the current branch; right-click it → Rebase onto. | "Would conflict in N files" with the files, then "No conflicts expected"; the drop menu and the rebase confirmation say the same. HEAD, the index and the working copy are untouched. |
| 87 | Create pull request from a branch that conflicts with the base on the service. | The dialog warns before creating it, against `origin/<base>`. |
| 88 | Branches → broom (or Cmd+K → Clean up branches) in a repository with branches merged into main and branches whose remote was deleted (merge a PR on GitHub, delete its branch, Fetch). | Merged ones come ticked; "remote gone" ones that aren't merged come unticked, with a warning. The current branch, main and branches open in a worktree are never listed. Changing "Merged into" relists. |
| 89 | Delete the chosen ones, then Restore. | They leave the sidebar; Restore brings them back at the same commit, tracking their remote branch as before. |
| 90 | Stage a fix for a file changed two commits ago, leave another file modified but unstaged; right-click that commit → Fix up with staged changes → Fix up now. | The fix is inside that commit (its diff shows it), the history keeps the same subjects, and the unstaged file is still modified. On an already pushed commit the dialog warns that a force push will be needed. |
| 91 | Make a `git commit --fixup=<oid>` in the terminal, and another with "Only create the fixup commit". | A banner over the graph says 2 fixup commits are waiting; Apply fixups folds both into their commits and the banner goes away. |
| 92 | In a repository with several authors, stage a change, write a message, click Co-authors: pick one from the list, type `Someone <someone@example.com>` and Enter; remove one with its ×. Commit and push to GitHub. | The list has the repository's authors and co-authors, most frequent first, without you. The commit message ends with one `Co-authored-by:` line per person left; GitHub shows their avatars on the commit. The picks are cleared after committing. |
| 93 | Add a `.git/hooks/pre-commit` that prints a few lines (some to stderr, some in color, e.g. `npx eslint .` or a `printf '\033[31m…'`) and exits 1; commit. Then change it to exit 0, add a `commit-msg` that exits 1, and amend. | A panel shows all the hook printed, readable and without color codes; Copy output copies it; Close keeps the message. "Commit without hooks" ("Amend without hooks") creates the commit. A repository with only the `.sample` hooks commits as before, with git's own error if any. |
| 94 | Right-click a changed file → Edit file; change a line, Cmd/Ctrl+F to find a word, Escape, Cmd/Ctrl+S. Do the same on a file with CRLF line endings (Windows). | The file opens with syntax colors in both themes; the dot marks unsaved edits; Escape closes only the search; Save writes it (Changes and the graph update) and CRLF stays CRLF (`git diff` shows only the edited line). |
| 95 | Cmd/Ctrl+P, type part of a file name, Enter; edit it, then click a commit, then reopen the file. Change the same file in another editor while it has unsaved edits here, and Save. Then + in Changes → `notes/new.md`. | The edit is still there with a "kept" note; Save says the file changed on disk and offers Reload or Overwrite. The new file and its folder are created on Save. A binary or very large file offers the external editor instead. |
| 96 | In a repository without Git Flow: Git Flow in the sidebar → Set up Git Flow, version tag prefix `v`. Start a feature, commit to it, Finish it; start release `1.0.0`, commit, Finish with a tag message. Run `git flow feature list` if the git-flow tool is installed. | `develop` is created from main. Each branch starts from the right one (a hotfix from main). The finish dialog lists its steps with a merge forecast for each; after it, main has the release merge and tag `v1.0.0` (with the message), develop has both merges, the branches are gone and you are on develop. The git-flow tool sees the same settings. |
| 97 | Start a feature that changes a line develop also changes; Finish it. Resolve the conflict and Continue; then Finish again from the yellow note in the Git Flow section. Also try Finish with uncommitted changes. | The first finish stops on the conflict and opens Changes; the note says it stopped. Finishing again merges nothing twice and deletes the branch. With uncommitted changes it asks to commit or stash first. |
| 98 | Open two repositories on GitHub (or GitLab), one with uncommitted changes. 🚀 in Repositories (or Cmd/Ctrl+Shift+K) → + next to Workspaces → name it; Add repository → a third one that is not open. | The workspace starts with the two open ones; each row shows its branch, ↑/↓ against its upstream ("not published" without one), its changes and last commit. Clicking a row switches to it (opening it if needed). Removing one with × only takes it out of the workspace. |
| 99 | In the Launchpad, Pull requests and Issues tabs, with a pull request where someone asked for your review and one of yours. Close all repositories and restart the app. | "Review requested" first (with a count on the tab), then "Yours", then the rest, across all the workspace's repositories; issues assigned to you first. Clicking a pull request opens its review in its repository; ↗ opens it in the browser. A repository whose service needs signing in shows a Sign in note. The welcome screen lists the workspace and opens all of its repositories. |
| 102 | Settings → Integrations → Jira: your site, Atlassian email and an API token (id.atlassian.com → Security → API tokens). Try a wrong token first. Open the Launchpad → Issues; press the branch button on an issue, in a repository with and without Git Flow set up. | The wrong token is refused with a clear message, the right one connects showing your name. Your open issues assigned to you appear in a "Jira · site" group with key, type, status; clicking opens it in the browser. The branch dialog suggests `web-7-title` (`feature/web-7-title` with Git Flow). The token is in the keychain (Keychain Access: host = your site), not in the app's settings. |
| 103 | Same with Linear (personal API key) and Azure DevOps (organization + a PAT with Work Items: Read). | Linear lists your issues that are not done or canceled, and its branch button uses Linear's own branch name. Azure DevOps lists your work items that are not closed/done/removed, by type, linking to the work item page. |
| 104 | Revoke a connected token on the service, then refresh the Launchpad. Disconnect it in Settings. Restart the app. | A yellow note says the service no longer accepts the token, with Reconnect (opens Integrations). After Disconnect the group is gone, the keychain entry is removed, and after a restart only the still-connected accounts are listed. |
| 105 | Open a repository cloned from Azure DevOps over HTTPS (`https://dev.azure.com/org/project/_git/repo`, a project name with a space if you have one). With Git Credential Manager already signed in, then again with no saved credentials (sign in with any user name and a PAT with Code: Read & Write). Also with an SSH remote (`git@ssh.dev.azure.com:v3/org/project/repo`). | The sidebar lists the active pull requests; the Launchpad puts the ones where you are a reviewer who has not voted under "Review requested" and yours under "Yours". A commit with a pipeline status shows its CI state. Without credentials the sign-in dialog appears and the PAT works. |
| 106 | Open an Azure DevOps pull request in the app; Approve with a comment; on another, Request changes; add a comment. Create a pull request from a pushed branch. Check out a pull request from a fork if you have one. | Files (added / edited / deleted, without line counts), reviewers' votes and comments with file:line show. On Azure DevOps your vote is "Approved" / "Waiting for author" and the comment is a new thread. The new pull request appears on Azure DevOps with the title, description and draft state given. The fork's branch is checked out as `pr/<id>`. |
| 70 | Cmd-click two commits → Compare; right-click an old commit → Compare with HEAD. | The diff from the older to the newer (Direct), and its commits in between. |

## AI and performance

The e2e suite covers the commit message, the explanation, the model setting, a rejected key, an OpenAI-compatible server and a stand-in Claude Code CLI. These need real accounts.

| # | Steps | Expected |
|---|-------|----------|
| 44 | Settings → AI: paste a real Anthropic API key, Save. Close and reopen the app. | "Key saved"; the key is in the keychain (Keychain Access → api.anthropic.com), not in any app file. |
| 45 | Stage a real change, click ✨ in the commit box. | The message streams in; the subject is ≤72 characters and follows the repo's style (e.g. Conventional Commits). Stop interrupts it and puts back what was there. |
| 46 | Type "fixes #12" in the commit box, then ✨. | The message mentions the issue. |
| 46b | Without staging anything, edit two files and click ✨; then select one of them and click ✨ again. | The first message covers both files, the second only the selected one; nothing ends up staged. |
| 47 | Select a commit, Explain with (provider), in Spanish and Portuguese too. | An explanation in the app's language; it stays when going to another commit and back. |
| 48 | Remove the key; with `ANTHROPIC_API_KEY` set in the shell, run `pnpm tauri dev`. | Settings shows the key comes from the environment; generating works. |
| 49 | Stage a very large change (e.g. a generated lockfile of several MB). | A message says it is too large to send; nothing is sent. |
| 50 | A repository with 100k+ commits: open it, scroll fast to the bottom, edit a file. | Rows within ~1 s; scrolling stays smooth; saving a file does not reload or flicker the graph. |
| 51 | Open a single file diff of 10k+ changed lines. | It shows within a fraction of a second with "Show all N lines"; clicking it renders the rest. |
| 52 | Settings → AI → Subscriptions with Claude Code installed and signed in (`claude` → `/login`): choose it, Test, then ✨ on a staged change. | Detected with its version; Test answers; the message streams in. No API key is used. |
| 53 | Same with Codex (`codex login`, ChatGPT plan) and Antigravity CLI (`agy`, Google sign-in). | Each works; a model typed in the Model field is used (e.g. `gemini-4-hydrogen-low` for Antigravity, see `agy models`). |
| 54 | Sign out of Claude Code (`claude` → `/logout`), then ✨. | A message says the CLI failed and to check the sign-in. |
| 55 | Uninstall or rename a CLI, Detect again; then set Program path to it. | "Not found" with an install link; with the path it is found again. |
| 56 | Add provider → OpenRouter: paste a key, Load, pick a model, Test, then explain a commit. | Models load; Test answers; the explanation streams; the key is in the keychain under openrouter.ai. |
| 57 | Add provider → Ollama with Ollama running (`ollama serve`, a pulled model): Load, Test, ✨. | Works with no key. |
| 58 | Remove the active custom provider. | The Anthropic API becomes active; the ✨ tooltip names it. |
| 59 | Settings → AI → Writing: set the commit message language to Español; click ✨ in a repo whose history is in English. | The message is written in Spanish. "Same as recent commits" goes back to the history's language. |
| 60 | Change a file by a few thousand lines and click ✨. | A dialog asks before sending, with the size in KB and an estimate of tokens. Cancel sends nothing and leaves the box as it was; "Send anyway" writes the message. |
| 61 | Point a CLI's Program path at a script that never prints anything (e.g. `sleep 600`) and click ✨. | After 3 minutes the request stops with a message to sign in, naming the CLI and its login command. ■ Stop still works before that. |
| 62 | Merge two branches that change the same lines; in the conflict editor click ✨ Propose on a block. | The block gets an "AI proposal" choice, selected, with the merged lines and a one-line reason in the app's language. The file on disk is untouched until "Save and mark resolved". Picking another choice and back works. |
| 63 | With several blocks, click "Resolve with AI". | One request proposes every open block (or every block when all are decided); ■ stops it. Edit the result by hand before saving if needed. |
| 64 | On a branch with a few commits ahead of main, open Create pull request and click "Write with AI". | Title and description stream into the form, about the branch's own commits only (not what main added since). With a `.github/pull_request_template.md`, its sections are filled in. Text typed in the description first guides it; ■ stops it and restores what was there. |
| 65 | Open Create pull request with no network (or a service that doesn't answer). | "Into" already holds main (or the first known branch) and Create is enabled; when the service answers, its default branch replaces it unless you picked one. |
| 66 | Change a file adding a `print("debug")` and a line like `API_KEY = "sk-live-…"`; click Review (next to Amend). | Findings appear above Commit, the key as "high" first, each with file:line; nothing gets staged. Clicking one opens its diff; Escape comes back with the review — and the commit message being written — still there. Adding or removing a changed file marks the review as out of date. A clean change says nothing was found. |
| 67 | Interactive rebase: set a commit to squash (or fixup) into the one above it. | Under the group, a "Message for <oid> with N more folded in" box appears. Empty keeps git's default (every message one after the other). ✨ writes one message for the combined change, leaving out "wip"/"fix typo"; ■ stops it. Start rebase uses the message in the box. |
| 68 | Interactive rebase: move a commit above an earlier one that changes the same file (a "fix typo" above the commit it fixes). | A yellow line under it says it now comes before <oid>, which also changes <file>, and may not apply cleanly. Moving it back, or dropping the other commit, removes the line. Moving commits that touch different files shows nothing. |

## Before merging into `main`

- [ ] All of the above pass, or failures have an issue.
- [ ] CI is green on `develop` (frontend, Rust on Linux and macOS, end-to-end).
- [ ] `pnpm tauri build` produces a working app on macOS (open it, open a repo, commit).
