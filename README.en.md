<p align="center">
  <img src="docs/images/icon.png" alt="vibec icon" width="96" height="96" />
</p>
<h1 align="center">vibec</h1>
<p align="center">
  <a href="https://github.com/ana52070/vibec/stargazers"><img src="https://img.shields.io/github/stars/ana52070/vibec?style=flat-square" alt="GitHub stars" /></a>
  <a href="https://github.com/ana52070/vibec/releases/latest"><img src="https://img.shields.io/github/v/release/ana52070/vibec?style=flat-square" alt="Latest release" /></a>
  <a href="https://github.com/ana52070/vibec/releases"><img src="https://img.shields.io/github/downloads/ana52070/vibec/total?style=flat-square" alt="Downloads" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-MIT-blue?style=flat-square" alt="MIT license" /></a>
  <img src="https://img.shields.io/badge/Platform-Windows-0078D4?style=flat-square" alt="Platform Windows" />
</p>
<p align="center"><a href="README.md">简体中文</a> · English</p>
<p align="center"><strong>The more you vibec, the better you can vouch for AI-written code: issue → small PR → review → UAT, all on Git.</strong></p>
<p align="center">
  <a href="https://github.com/ana52070/vibec/releases/latest">Download</a> ·
  <a href="examples/stm32-freertos-demo">Example project</a>
</p>
<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/workspace-dark.png" />
    <source media="(prefers-color-scheme: light)" srcset="docs/images/workspace.png" />
    <img src="docs/images/workspace.png" alt="Thread canvas: startup, four tasks and a UART interrupt, with calls and questions awaiting answers" width="1200" />
  </picture>
</p>

vibec is a Windows desktop client for vibecoding. When AI writes the code, you may not be able to explain it, read it, or vouch for it — vibec is built for that anxiety.

Let AI write code in a harness such as Claude Code or Codex; vibec organizes the collaboration as a Git-based loop. You open an **issue** and vibec creates a feat branch; AI works in a separate worktree and hands back **small PRs**, each with a five-part description (what / why / principle / impact / verification); you **review** them one by one — merge what you understand, comment and send back what you do not; when all are merged you run **UAT** (manual acceptance testing) with photos as evidence, and only then merge into main. The thread canvas and editor are the background map for review.

<table>
  <tr>
    <td width="50%">🧵 <strong>Threads first, code next</strong><br />Explore the project through thread lanes, function cards and data flows, then drill into individual functions.</td>
    <td width="50%">💬 <strong>Explanations with a feedback loop</strong><br />Changed code marks explanations stale; answer AI questions and carry those answers into the next prompt.</td>
  </tr>
  <tr>
    <td>⌨️ <strong>Read and edit in one workspace</strong><br />Tabbed editing, project-wide completion, definition navigation, GBK support and quick search.</td>
    <td>🔍 <strong>Focus on your own changes</strong><br />Keep libraries indexed and application code on the canvas; see only what AI changed since your last review.</td>
  </tr>
  <tr>
    <td>🔁 <strong>Requirements on the canvas</strong><br />Modify functions, add draft cards, draw links, rewrite specs or ask questions — one change list, one prompt.</td>
    <td>🛡️ <strong>Facts vs. AI claims</strong><br />Parsed facts and AI interpretations are shown apart; deterministic checks, intent verification and ownership make “I can vouch for this” checkable.</td>
  </tr>
</table>

## ✨ Features

<table>
  <tr>
    <td width="42%" valign="top"><h3>Thread canvas</h3><p>Each thread has a lane of key functions in call order, with additional cards folded under “+N”. Green edges spawn threads; dashed red edges wake threads or pass data. A variable-by-thread matrix shows shared reads and writes.</p><p>Right-drag to pan; left-drag to select and move several cards. Add personal notes and sticky notes, with positions saved automatically.</p></td>
    <td width="58%"><img src="docs/images/workspace.png" alt="Thread lanes, call edges and the shared-variable matrix control" width="720" /></td>
  </tr>
  <tr>
    <td><img src="docs/images/logic.png" alt="uart_task logic outline beside source code" width="720" /></td>
    <td valign="top"><h3>Function logic outline</h3><p>Double-click a card to read its body as an indented outline of conditions, loops, calls and returns. AI adds plain-language labels to key blocks; logging statements are dimmed.</p><p>Click ▸ to expand a callee inline, or double-click to enter it. Hover over an outline row to highlight its source on the right.</p></td>
  </tr>
  <tr>
    <td valign="top"><h3>Plain-language explanations and ⚠ questions</h3><p>Function cards show responsibilities, steps and points to confirm. When the function-body hash changes, its explanation is marked stale so AI can update it selectively.</p><p>AI can attach choices to a question. Pick one, write your own answer or ignore it. Pending answers are included in the copied AI prompt and are also available through <code>vibec answers</code>.</p></td>
    <td><img src="docs/images/question.png" alt="Temperature task logic with an alarm hysteresis question and answer choices" width="720" /></td>
  </tr>
  <tr>
    <td><img src="docs/images/editor.png" alt="CodeMirror editor with USART completion and USART1 ranked first" width="720" /></td>
    <td valign="top"><h3>A source editor you can work in</h3><p>CodeMirror provides syntax highlighting, explanations above functions, Git gutter marks and smart Tab indentation. Project-wide completion includes macros, functions and enums from library headers. Ctrl+click / F12 jumps to definitions.</p><p>Ctrl+S saves with external-change conflict protection. UTF-8, UTF-8 BOM and GBK (GB2312) are detected automatically; preserve the original encoding, reopen with another encoding or convert it.</p><p>Reorder tabs by dragging, use tab context menus and split editors side by side. The lower-right status bar shows line/column, indentation, encoding, line endings and language.</p></td>
  </tr>
  <tr>
    <td valign="top"><h3>Search and Ctrl+P quick open</h3><p>Ctrl+Shift+F searches across files with regex, case-sensitive and whole-word options. Ctrl+P fuzzy-finds files or functions, including matches in Chinese summaries; append <code>:line</code> to jump to a line.</p><p>The explorer offers VS Code-style context menus: create, rename, move to the recycle bin, copy paths and reveal in File Explorer.</p></td>
    <td><img src="docs/images/quickopen.png" alt="Ctrl+P finding functions through the Chinese word for temperature" width="720" /></td>
  </tr>
  <tr>
    <td><img src="docs/images/git.png" alt="Git working-tree changes, staging area, commit message and function review" width="720" /></td>
    <td valign="top"><h3>Review by function, then stage and commit</h3><p>Review a commit, branch changes relative to the mainline, or uncommitted changes. Changed functions are grouped by thread, highlighted on the canvas and shown as source diffs.</p><p>Mark a function reviewed; another change makes it unreviewed again. Stage or unstage individual files or all files, then enter a message and commit.</p></td>
  </tr>
  <tr>
    <td valign="top"><h3>Analysis scope: keep libraries in the background</h3><p>Automatically recognize common FreeRTOS, CMSIS, STM32 standard library / HAL, startup, lwIP and 3rdpart code. The explorer displays a library badge, with a context-menu toggle.</p><p>Library code remains parsed and available for completion and navigation, while staying out of the canvas, stale list, function review and coverage. AI inspects the reasoning with <code>vibec scope</code> and changes classifications after user confirmation.</p></td>
    <td><img src="docs/images/scope.png" alt="FreeRTOS, Library and Start folders with library badges" width="460" /></td>
  </tr>
  <tr>
    <td><img src="docs/images/settings.png" alt="Separate settings window with editor font, size, Tab and annotation options" width="720" /></td>
    <td valign="top"><h3>A separate settings window</h3><p>Press Ctrl+, for light / dark / system themes, UI zoom levels, editor fonts and behavior, canvas card and lane settings, and extra instructions for AI prompts.</p><p>Settings save automatically. The Files category also stores a default encoding preference.</p></td>
  </tr>
</table>

### v0.2.0: a Git-based collaboration loop

<table>
  <tr>
    <td width="50%" valign="top"><h3>🌳 Loop home</h3><p>Project windows open on “Loop”: an inbox grouped by issue on the left (rejected PRs pinned in red), a Git tree in the middle — main as the trunk, each issue's feat branch forking off and rejoining as a loop, small PRs as nodes, UAT-accepted merges ticked — and a details pane with the next step on the right.</p></td>
    <td width="50%" valign="top"><h3>🔍 Small PR review</h3><p>The five-part description shows “what changed” first and is marked as AI claims; diffs are grouped by function with links to the thread canvas. Click + next to a line to leave an anchored comment; send back, ask, or merge into feat. Stacked PRs merge as a stack, and merges verify that you reviewed the current version.</p></td>
  </tr>
  <tr>
    <td valign="top"><h3>✅ Final PR and UAT</h3><p>Once every small PR is merged, the feat → main final PR shows a summary, the PR list and a UAT section. Follow the AI-written steps (do / expect / fail), mark each pass or fail, describe what you saw and attach photos. Reports are bound to the feat commit and tutorial version; any change invalidates them, and “Merge to main” stays disabled without a valid passing report.</p></td>
    <td valign="top"><h3>📝 Prompt generator</h3><p>Select issues and unresolved comments; failed UAT reports (with image paths) come along automatically. A fixed section states the rules: real branches in a separate worktree, one intent per PR, at most three per round, five-part descriptions, answer comments first, sync main before writing the tutorial. Visual and raw previews, one-click copy.</p></td>
  </tr>
</table>

Deterministic checks (<code>vibec check</code>), facts vs. AI claims, propagated staleness and indirect-call markers remain as review evidence. Loop data (issues, comments, UAT reports and images) lives in the repository's <code>.git/vibec/</code>, shared by all worktrees and unaffected by branch switches.

Currently supports C/C++, including pthread, RTOS tasks, interrupt entry points and global-variable access. Call analysis is heuristic: member calls are connected when object types can be inferred, and virtual-call candidates use dashed edges. Inspect the source to resolve complex dynamic calls.

## Workflow

```mermaid
flowchart LR
    A[Open an issue\nfeat branch created] --> B[Prompt generator\nselect issues and comments]
    B --> C[AI in your harness\nworktree · pr branch · commit · pr submit]
    C --> D{{Review small PRs}}
    D -->|understood| E[Merge into feat]
    D -->|questions| B
    E --> F[Final PR\nUAT with photos]
    F -->|pass| G[Merge into main · issue closed]
    F -->|fail| B
```

vibec writes or updates the project's `.vibec/SKILL.md` during initialization and whenever the project opens. AI follows these rules in your harness to read source, update explanations and handle answers. Changes to library classification through `scope` require user confirmation. You can also initialize from the command line with `vibec init`.

## Three data layers

| Layer | Contents | Source and storage | How it follows code |
| --- | --- | --- | --- |
| Structure | Functions, calls, thread creation, members and line numbers | Automatically parsed from source with tree-sitter | Recomputed when opening a project or when files change |
| Semantics | Function summary / steps / note / choices, block labels and AI-inferred data flows | Written by AI via `vibec annotate` to `.vibec/annotations.json` | Function-body hashes ignore whitespace and comments; changed bodies mark explanations stale |
| User | Card positions, notes, sticky notes, answers and review records | User actions, stored in `.vibec/layout.json` | Maintained by the user; CLI exposes notes and pending answers to AI |
| Loop | Issues, five-part PR descriptions and comments, UAT tutorials / reports / images | UI actions and AI commands such as `vibec pr submit`, stored in the repository `.git/vibec/` | Code lives on Git branches; reports are bound to the feat commit and tutorial version |

Structure is generated, semantics are refreshed as needed, and personal reading records persist. There is no second copy of the code to maintain by hand. Commit `.vibec/` to Git so explanations and reading records evolve with the source.

## 🚀 Quick start

1. Download and run the Windows installer from the [latest release](https://github.com/ana52070/vibec/releases/latest). It installs for the current user.
2. Download or clone this repository, choose “Open project folder…” in the launcher, and open [examples/stm32-freertos-demo](examples/stm32-freertos-demo). Explore four tasks, a UART interrupt, explanations and answerable questions.
3. For your own project, select directories to scan and confirm library badges during initialization. The launcher keeps recent projects; each project opens in its own window.
4. Choose “vibec CLI → Add to PATH” in the launcher, then reopen your terminal or harness so AI can call `vibec`.
5. On the Loop home, click “+ New issue”, then “Generate prompt” and paste it into Claude Code, Codex or another harness. Review the small PRs AI returns, run UAT once all are merged, then merge into main.

## Command line

Commands use the current directory by default; set a project with the global `-C <project-directory>` option. This table includes every current CLI subcommand. Run `vibec <command> --help` for all options.

| Command | Purpose |
| --- | --- |
| `vibec init [--include src]` | Initialize scan configuration and project `.vibec/SKILL.md`; repeat `--include` for multiple directories. |
| `vibec map [--json]` | Show modules, threads and explanation coverage; JSON returns the complete view. |
| `vibec stale [-l 20] [--json]` | List missing or stale explanations in priority order. |
| `vibec show <ID-or-function-name> [--no-code]` | Read source, calls, explanations, user notes and answers. |
| `vibec blocks <ID> [--json]` | Inspect condition, loop and call blocks for logic labels. |
| `vibec annotate [-f annotations.json]` | Write explanations and data flows from a JSON file or stdin; the CLI computes hashes. |
| `vibec prune` | Remove explanations for deleted functions. |
| `vibec answers [--json]` | Read user answers awaiting AI action. |
| `vibec scope [--json]` | Inspect analysis scope and library classification; adjust with `--set-library` / `--unset-library`. |
| `vibec symbols [--prefix USART] [--json]` | List symbols from the project and library headers, optionally filtered by prefix. |
| `vibec grep <query> [--regex] [--case] [--word]` | Search project text as JSON; control scope with `--include`, `--all` and `--max-results`. |
| `vibec read-file <relative-path> [--encoding gbk] [--json]` | Read source with automatic or explicit encoding. |
| `vibec write-file <relative-path> [--encoding utf-8]` | Read UTF-8 stdin and save in the selected encoding; use `--expected-mtime` to check for concurrent changes. |
| `vibec file-changes <relative-path>` | Return working-tree line change markers as JSON. |
| `vibec changes [worktree-or-branch-or-commit-SHA] [--json]` | List changed functions in a scope; defaults to uncommitted changes. |
| `vibec git-info [--ref branch] [--author author]` | Return Git branches, mainline and commit history as JSON. |
| `vibec git-status [--json]` | List staged and unstaged files. |
| `vibec stage <relative-path>...` | Stage selected files. |
| `vibec unstage <relative-path>...` | Unstage selected files. |
| `vibec commit -m "message"` | Commit the staging area. |
| `vibec check [--json]` | Deterministic checks (rule packs: FreeRTOS / embedded, generic concurrency), grouped by severity. |
| `vibec loop state [--json] [--no-graph]` | Loop overview: each issue's status, its small PRs, unresolved comments and the next step. |
| `vibec issue new <title> [--slug ..]` / `issue list` / `issue cancel <id>` | Create an issue (feat branch created without touching the worktree), list, cancel. |
| `vibec pr submit --issue <id> --branch <pr-branch> --title <title> --file desc.json` | Register a small PR committed in a worktree (five-part description, replies to comments); resubmitting the same branch updates it. |
| `vibec pr list` / `pr show <id>` | Show small PRs, descriptions, unresolved comments and check results. Merging and sending back are user actions in the UI. |
| `vibec uat tutorial <issueId>` / `vibec loop summary <issueId>` | AI writes the UAT tutorial and the final PR summary. Submitting UAT and the final merge are user actions. |
| `vibec loop prompt [--issues 1,2] [--comments 3-1]` | Generate the same prompt as the UI. |

## Build from source

Requirements: **Rust stable, Node.js 20+, Windows WebView2 Runtime**. Native Windows builds also require Visual Studio C++ Build Tools (MSVC and the Windows SDK). Repository lockfiles pin the frontend and Tauri versions.

From the repository root in PowerShell:

```powershell
cd app
npm ci
npm run tauri dev
# Build the Windows installer
npm run tauri build
```

Tauri commands prepare the CLI sidecar first: development builds compile it if the binary is missing, while packaging rebuilds the release binary. Installers are written to `target/release/bundle/nsis/` under the repository root and include `vibec.exe`.

For browser UI preview, build the CLI from the repository root, then start Vite:

```powershell
cargo build -p vibec
cd app
$env:VIBEC_ROOT = (Resolve-Path ../examples/stm32-freertos-demo).Path
npm run dev
```

Open `http://localhost:1420/`; `/#fn=uart_task` enters function logic directly, and `/?launcher=1` previews launcher sample data. Browser preview reads and writes the project selected by `VIBEC_ROOT`; use a project copy for screenshots or experiments.

## Architecture

```text
crates/
  vibec-core/   Rust core: C/C++ parsing, thread/call graphs, symbols, explanations, encodings and Git
  vibec-cli/    CLI interfaces for harnesses and browser preview
app/            Tauri 2 + React 19 desktop client
  src/          Canvas, logic outline, CodeMirror editor, explorer and settings
  src-tauri/    Native windows, file operations, CLI sidecar and packaging
skills/
  vibec/        AI workflow rules distributed with the app and copied into projects
examples/
  stm32-freertos-demo/  STM32 / FreeRTOS-style example with explanations
```

## Roadmap

- Long-term goal: mainstream programming languages (parsers and check rule packs are pluggable per language / domain).
- Planned: macOS / Linux desktop support.
- Planned: improved analysis of complex C++ calls and project navigation.

## License

[MIT](LICENSE) · Copyright (c) 2026 ana52070
