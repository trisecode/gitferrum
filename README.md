<p align="center">
  <img src="src/lib/assets/logo.svg" width="128" height="128" alt="GitFerrum Logo" />
</p>

<h1 align="center">GitFerrum</h1>

<p align="center">
  <strong>A high-performance, lightweight Git client built with Rust and Svelte.</strong>
</p>

<p align="center">
  <a href="https://gitferrum.com">Website</a> &bull;
  <a href="#features">Features</a> &bull;
  <a href="#screenshots">Screenshots</a> &bull;
  <a href="#installation">Installation</a> &bull;
  <a href="#development">Development</a> &bull;
  <a href="#architecture">Architecture</a> &bull;
  <a href="#translations">Translations</a> &bull;
  <a href="#license">License</a>
</p>

---

GitFerrum is a native desktop Git client designed as a fast, minimal alternative to tools like GitKraken and SourceTree. It leverages [gitoxide](https://github.com/GitoxideLabs/gitoxide) (pure Rust) for ultra-fast Git reads and Tauri v2 for a tiny, secure native app.

## Screenshots

<p align="center">
  <img src="imgs/img1.png" alt="GitFerrum Screenshot" width="900" />
</p>

## Features

- **Commit Graph Visualization** - SVG-based branch graph with color-coded lanes, merge curves, and infinite scroll
- **Drag and Drop** - Drop a branch on another (sidebar or graph labels) to merge, rebase or fast-forward it, or on a remote branch to push
- **Conflict Forecast** - Before a merge, a rebase onto another branch, a branch dropped on another or a pull request, see whether it would conflict and in which files, worked out in memory without touching anything (git 2.38+)
- **Co-authors** - Credit the people you worked with: pick them under the commit message from everyone who has written or co-written in the repository (or type `Name <email>`), and the commit gets `Co-authored-by:` lines, which GitHub and GitLab show
- **Git hooks** - When a `pre-commit` or `commit-msg` hook refuses a commit, everything it printed (stdout and stderr, without color codes) opens in a panel you can read and copy, and "Commit without hooks" commits this once with `--no-verify`
- **Fix Up Older Commits** - Right-click a commit → Fix up with staged changes: the staged files go into that commit, folded in at once (an autosquash rebase, unstaged work kept) or left as a `fixup!` commit; a banner over the graph applies every pending `fixup!` commit, yours or made on the command line, in one click. Warns when the commit is already pushed
- **Clean Up Branches** - One list of local branches already merged into a base branch or whose remote branch was deleted (after a squash-merged pull request, say); delete them together and restore them, tracking included, with one click
- **Multi-Select** - `Cmd`/`Shift`-click commits to cherry-pick or revert them together, or squash consecutive ones
- **Author Avatars** - Each author gets initials on a color of their own in the graph and commit details; turn on Settings → General → Author photos to load pictures from Gravatar (only a hash of the email is sent) or GitHub (for its no-reply addresses). Off by default
- **Interactive Rebase** - Right-click a commit → Interactive rebase from here: reorder by dragging, and pick, reword, edit, squash, fixup or drop each commit. "Edit" stops at the commit: staged changes go into it on Continue, or commit them to split it. A banner shows the step and continues, skips or aborts
- **Compare** - What a branch has that yours does not (right-click it → Compare with…), any two selected commits, or a commit against HEAD: the commits only on each side and the diff, since they diverged or directly, swappable in one click
- **Stashes** - Stash every change, only the files you selected, with or without untracked files, under a message; click a stash to see what it holds, then apply, pop, turn it into a branch or drop it
- **Search** - `Cmd+F` searches messages, authors and SHAs; `path:src/app.ts` finds the commits that touched a file, and `code:parseConfig` the commits that added or removed a text (git's pickaxe), with the text highlighted in their diffs
- **Patches** - Copy or save any commit, or a selection of them, as a patch (`git format-patch`); apply a patch file or pasted diff as commits (keeping messages and authors, all or nothing) or to the working copy, after seeing its commits, files and whether it applies cleanly
- **Graph Filters** - Hide branches or show only some, and fade commits by author ("only mine") or date range; remembered per repository
- **Command Palette** - `Cmd+K` to run any action, check out a branch, switch repository or jump to a commit by SHA
- **Workspaces & Launchpad** - Group repositories into named workspaces (open all of one from the welcome screen), and see them at a glance with `Cmd/Ctrl+Shift+K`: each one's branch, how far ahead or behind, what is changed; their open pull requests across GitHub, GitLab, Bitbucket and Azure DevOps, those waiting on your review first, then yours; and their issues, those assigned to you first. A pull request opens for review in its repository
- **Jira, Linear & Azure DevOps** - Connect your accounts in Settings → Integrations (the token is kept in the system keychain) and your open assigned issues and work items show in the Launchpad next to the GitHub / GitLab / Bitbucket ones, each with a button to create a branch for it (named after the issue, with Git Flow's feature prefix when set up; Linear's own suggested name when it has one)
- **SSH Keys** - See the keys in `~/.ssh`, make a new one (Ed25519 or RSA 4096, with an optional passphrase), copy its public key, add it to your GitHub, GitLab or Bitbucket account in one click, and test the connection (Settings → SSH keys)
- **Multi-Repository** - Open, switch between, and close multiple repos from the sidebar
- **Changes Panel** - View staged, modified, and untracked files with one-click staging and inline commit
- **File Editor** - Edit a file without leaving the app: from a changed file's menu, the ✎ in its diff, "Edit file…" in the palette or Cmd/Ctrl+P, or create a new one (+ in Changes). Syntax colors for many languages, search and replace (Cmd/Ctrl+F), save with Cmd/Ctrl+S keeping the file's line endings. It will not overwrite a file that changed on disk unless you say so, and unsaved edits survive closing the pane
- **Git Flow** - Set it up once (production and development branches, prefixes, a version tag prefix; the same settings the `git flow` command uses), then start features, releases and hotfixes from the sidebar or the palette, and finish them in one step: merged into the right branches, tagged, deleted. Each merge is forecast before you start, and a finish stopped by conflicts goes on where it left off once they are resolved
- **Discard Changes** - Discard individual file changes via right-click context menu or discard all unstaged/untracked changes at once, with confirmation dialog
- **Ignore Files** - Right-click a new file to add it, its extension, its folder or a pattern of your own to `.gitignore`; or stop tracking a committed file and ignore it (it stays on disk)
- **Open in Editor / Show in Finder** - Right-click a changed file or a file of a commit to open it in your editor (Settings → Tools) or show it in Finder / Explorer
- **Smart Push** - Automatically detects when a branch has no upstream and offers to create it on the remote
- **Diff Viewer** - Unified or side-by-side diff with syntax colors, changed words highlighted inside each line, and an "ignore whitespace" option
- **Image Diff** - Changed images (PNG, JPEG, GIF, WebP, SVG…) side by side, as a swipe or as an onion skin, with size and dimensions
- **External Tools** - Open any change in your diff tool and resolve conflicts in your merge tool (VS Code, FileMerge, Beyond Compare, KDiff3, Meld, P4Merge, Sublime Merge, or whatever `git config` names)
- **AI assistant** - Write the commit message for what you're about to commit: the staged changes, the files you selected, or every change when nothing is staged (nothing gets staged for it; a note you type first guides it) review what you are about to commit for bugs, leftover debugging and secrets (findings by severity, each opening its file), write one message for commits squashed together in an interactive rebase, explain any commit, and write a pull request's title and description from the branch's commits and diff (filling in the repository's PR template when it has one), streamed as it is written. Pick the provider in Settings → AI: your **subscription** through the official CLI (Claude Code for Claude Pro/Max, Codex for ChatGPT Plus/Pro, Antigravity CLI (`agy`) for your Google account; sign in once, no API key), the **Anthropic API** with your own key (Claude Opus 5.5, Sonnet 5.5 or Haiku 5.5), or any **OpenAI-compatible** server (OpenAI, OpenRouter, Groq, DeepSeek, Mistral, xAI, Together, or a local Ollama / LM Studio). Keys stay in your git credential store (the system keychain on macOS); `ANTHROPIC_API_KEY` also works. CLIs run in an empty folder with their tools turned off. The commit message language can follow your recent commits, the app's language or one you pick. Large diffs ask before they are sent, with an estimate of the tokens; diffs too large to send whole are refused, never cut. A CLI that stays silent for 3 minutes (waiting for a sign-in, say) is stopped with a hint to sign in
- **Integrated Terminal** - Shells in the repository under the graph, several per repository, plus "open in external terminal"
- **Light & Dark Themes** - Dark, light, or follow the system
- **Clone Repositories** - Clone from any URL directly from the app
- **New Repositories** - Create one in a new or existing folder, with the first branch's name and an optional first commit with a README
- **Branch Management** - Create (at HEAD or any commit), rename, delete (local and remote), merge, and checkout branches
- **Tag Management** - Create (lightweight, annotated and signed), delete (local and remote) tags
- **Stash Management** - Stash and pop from the command palette; apply and drop from the sidebar
- **Merge & Conflict Resolution** - Merge branches with automatic conflict detection and abort support; resolve conflicts block by block in the built-in editor, or let the AI assistant propose a resolution for one block or all of them, with the reason, to review and edit before saving
- **Cherry-pick & Revert** - Cherry-pick commits or revert them with conflict handling
- **Amend Commits** - Amend the last commit message
- **Reset** - Soft, mixed, and hard reset to any commit
- **Remote Branch Management** - Right-click context menu to create local branches, create with custom name, or browse in detached HEAD
- **Fetch / Pull / Push** - Toolbar buttons with badge indicators showing commits ahead/behind
- **Git Configuration** - Configure global Git identity (user.name and user.email) from the Settings dialog
- **Commit Signing** - Sign commits and tags with GPG, SSH or X.509 keys (per-commit toggle), a lock on signed commits in the graph, and signature verification in the commit details
- **Worktrees** - Create (new or existing branch), open, lock and remove linked worktrees; branches checked out elsewhere are marked
- **Submodules** - See each submodule's state (not cloned, different commit, uncommitted changes), update / sync / add / remove, and open one as its own repository
- **Git LFS** - Tracked patterns and files (with ones not downloaded yet), track / untrack patterns, download LFS content
- **Bisect** - Start from the graph (a good commit, HEAD bad), mark good / bad / skip from a banner, good and bad commits labelled in the graph, the first bad commit highlighted
- **Reflog** - Every position of HEAD or a branch, with lost commits flagged; recover one by creating a branch or checking it out
- **Pull Requests & Issues** - GitHub, GitLab (also self-hosted), Bitbucket and Azure DevOps (pull requests, commit statuses and votes; its work items come through Integrations): list, create and check out pull / merge requests (forks too), review them in the app (description, files, checks, reviews, comments) and approve, request changes or comment; open issues with one-click "branch for this issue"
- **CI Status** - Build / pipeline status as a badge on pull requests and on commits in the graph, with every check (and its link) in the commit details
- **Identity Profiles** - Saved identities (name, e-mail, signing key, SSH key) applied per repository or globally from the status bar; the app suggests a profile when a repository's remote matches its patterns
- **Auto Updates** - Automatic update checking on startup with in-app download and install
- **File Watcher** - Automatic status refresh when files change externally (500ms debounce)
- **Multi-Language** - English, Spanish, and Portuguese with auto-detection
- **Keyboard Shortcuts** - All configurable in Settings → Shortcuts. Defaults: `Cmd+K` command palette, `Cmd+O` open repo, `Cmd+F` search, `Cmd+Z` / `Shift+Cmd+Z` undo / redo, `Cmd+Enter` commit, `Shift+Cmd+F` fetch, `Shift+Cmd+L` pull, `Shift+Cmd+B` new branch, `Cmd+B` sidebar, ``Ctrl+` `` terminal, `Cmd+,` settings, `Escape` close panels (push has none until you choose one)

## Tech Stack

| Layer | Technology |
|-------|-----------|
| **Framework** | [Tauri v2](https://v2.tauri.app/) |
| **Backend** | Rust, [gitoxide (gix)](https://github.com/GitoxideLabs/gitoxide), Tokio, Rayon |
| **Frontend** | [Svelte 5](https://svelte.dev/), TypeScript, [Tailwind CSS v4](https://tailwindcss.com/) |
| **Icons** | [Lucide](https://lucide.dev/) |
| **Build** | Vite 6 |
| **Tests** | Vitest (frontend), Cargo test (backend) |

## Installation

### Download

Download the latest release from the [Releases](../../releases) page or visit [gitferrum.com](https://gitferrum.com) for more info:

- **macOS**: `.dmg` (Apple Silicon & Intel)
- **Windows**: `.msi` / `.exe`
- **Linux**: `.deb` / `.AppImage`

### Build from Source

**Prerequisites:**
- [Rust](https://rustup.rs/) (latest stable)
- [Node.js](https://nodejs.org/) 18+
- [pnpm](https://pnpm.io/) (recommended) or npm
- [Tauri CLI prerequisites](https://v2.tauri.app/start/prerequisites/)

```bash
git clone https://github.com/trisecode/gitferrum.git
cd gitferrum
pnpm install
pnpm tauri build
```

The built app will be at `src-tauri/target/release/bundle/`.

## Development

```bash
# Install dependencies
pnpm install

# Run in development mode (hot reload)
pnpm tauri dev

# Run tests
pnpm test                                   # Frontend (Vitest)
pnpm test:rust                              # Backend (Rust)
pnpm test:e2e                               # End-to-end (Playwright)

# Type checking and lint
pnpm check                                  # Svelte
cd src-tauri && cargo fmt --check           # Rust formatting
cd src-tauri && cargo clippy --all-targets -- -D warnings

# Production build
pnpm tauri build
pnpm tauri build -- --debug                 # Debug build
```

### SSH Setup

GitFerrum uses your system's SSH configuration. Make sure your SSH key is loaded in the agent before pushing:

```bash
ssh-add ~/.ssh/your_key
```

## Architecture

```
gitferrum/
├── src/                          # Frontend (Svelte 5 + TypeScript)
│   ├── lib/
│   │   ├── components/           # 20+ Svelte components
│   │   │   ├── sidebar/          # Repo switcher, branches, remotes, tags
│   │   │   ├── graph/            # Commit graph, SVG lanes, commit rows
│   │   │   └── detail/           # Commit detail, file list, diff view
│   │   ├── stores/               # Reactive state (Svelte 5 runes)
│   │   ├── services/             # Tauri IPC wrappers
│   │   ├── i18n/                 # en, es, pt translations
│   │   └── utils/                # Graph layout, time formatting
│   └── App.svelte                # Root + keyboard shortcuts
│
├── src-tauri/                    # Backend (Rust)
│   └── src/
│       ├── commands.rs           # Tauri command handlers
│       ├── git/                  # Git operations
│       │   ├── graph.rs          # Commit graph + lane assignment algorithm
│       │   ├── diff.rs           # Unified diff parsing
│       │   ├── patch.rs          # Hunk and line staging / discarding
│       │   ├── status.rs         # Working directory status
│       │   ├── refs.rs           # Branches, tags, remotes (pure gitoxide)
│       │   ├── actions.rs        # Commit, checkout, stash, clone, config
│       │   ├── operation.rs      # Merge / rebase / cherry-pick state, continue / abort
│       │   ├── conflict.rs       # Conflict parsing and resolution
│       │   ├── network.rs        # Fetch / pull / push with progress, cancel, HTTPS auth
│       │   ├── remote.rs         # Add, rename, edit and remove remotes
│       │   ├── undo.rs           # Reflog-based undo / redo
│       │   ├── history.rs        # File history (follows renames) and blame
│       │   └── forge/            # GitHub / GitLab / Bitbucket / Azure DevOps: PRs, CI, reviews, issues
│       ├── state.rs              # Multi-repo state management
│       ├── watcher.rs            # File system watcher
│       ├── e2e.rs                # HTTP bridge for end-to-end tests (feature "e2e")
│       └── test_support.rs       # Builds the test fixture repository
│
├── e2e/                          # Playwright end-to-end tests
├── docs/manual-testing.md        # Checks that need real servers and accounts
│
└── .github/workflows/            # CI (lint + tests) and release builds
```

### How It Works

- **Git reads** (graph, refs, history) use **gitoxide** — a pure Rust Git implementation for maximum speed
- **Git writes** (push, pull, commit, clone) shell out to **git CLI** for reliability and SSH compatibility
- **Frontend <-> Backend** communication via Tauri's `invoke()` IPC with typed commands
- **Network operations** stream progress to the UI, can be cancelled, and stop after 90 seconds without output; HTTPS credentials are asked for when needed and can be saved to the system credential helper
- **State** is managed with Svelte 5 runes (`$state`, `$derived`) in singleton stores
- **Multi-repo** support: each repo maintains independent state (graph, branches, status)

## Translations

GitFerrum supports 3 languages with automatic detection based on your system locale:

| Language | Code |
|----------|------|
| English | `en` |
| Espanol | `es` |
| Portugues | `pt` |

Translations live in `src/lib/i18n/`. To add a new language, create a new file following the pattern of `en.ts`.

## Testing

```
Rust (cargo test):
  - git::graph / diff / status / refs — read paths against a fixture repository
  - git::patch     — hunk and line staging, unstaging, discarding
  - git::operation / conflict — merge, rebase, cherry-pick, conflict resolution
  - git::network   — progress parsing, cancel, timeouts, credentials, local remotes
  - git::undo / history / github — undo/redo, blame, file history, PR parsing
  - watcher        — which file changes trigger a refresh

Frontend (pnpm test):
  - i18n           — all locales have same keys, plural/singular, functions
  - graph-layout   — lane colors, positions, constants
  - diff / syntax  — side-by-side pairing, highlighting
  - time, types    — relative time formatting, TS interfaces match Rust structs
```

End-to-end tests (`e2e/*.e2e.ts`, `pnpm test:e2e`) drive the real interface in Chromium against the real Rust commands, on throwaway repositories: commit, undo/redo, hunk and line staging, branches, merge conflicts and interactive rebase. The app is not installed or bundled: Vite serves the frontend with `VITE_E2E=1`, and `src-tauri/src/e2e.rs` (built with `--features e2e`) runs the backend's commands on Tauri's mock runtime behind a small HTTP bridge. Run `pnpm exec playwright install chromium` once first.

Checks that need real servers and accounts (HTTPS sign-in, SSH, pull requests on GitHub / GitLab / Bitbucket) are listed in [docs/manual-testing.md](docs/manual-testing.md).

The Rust tests build their fixture repository (branches, a merge, a tag, local changes) in a temporary directory on first use, so there is nothing to set up beyond having `git` installed.

CI (`.github/workflows/ci.yml`) runs on every push and pull request to `main` and `develop`: `pnpm check`, `pnpm test` and `pnpm build` for the frontend, and `cargo fmt --check`, `cargo clippy -D warnings` and `cargo test` on Linux and macOS, and the end-to-end suite on Linux.

## Design

- **Color Palette**: Deep Night `#0f1117` background, Rust Orange `#f97316` accent, Slate `#e2e8f0` text
- **Typography**: Inter (UI) + JetBrains Mono (code/hashes)
- **Layout**: Three-pane — collapsible sidebar | commit graph | changes/detail panel
- **Graph**: Thin SVG lines with 8-color lane palette, Bezier curves for merges

## Contributing

Contributions are welcome! Please:

1. Fork the repository
2. Create a feature branch (`git checkout -b feature/my-feature`)
3. Commit your changes
4. Push to the branch
5. Open a Pull Request

See [LICENSING.md](LICENSING.md) for details.

## License

[MIT](LICENSE)

---

<p align="center">
  Built with Rust and Svelte by <a href="https://trisecode.com">Trisecode</a>
</p>
