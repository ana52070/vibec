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
<p align="center"><strong>Understand, review and take responsibility for AI-written code: read it on a thread canvas, drive the next round with change requests.</strong></p>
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

Let AI write code in a harness such as Claude Code or Codex, then open the same project in vibec: explore thread relationships, drill into function logic, and inspect or edit the source. Sketch the next round directly on the canvas — modifications, new functions, questions — and collect them into a **change list** that you copy to your harness. After AI finishes, **review** the round function by function, while deterministic **checks** and an **ownership checklist** show what you can already vouch for and what still needs verification.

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

### The loop and trust

<table>
  <tr>
    <td width="50%" valign="top"><h3>🔁 Change list: the canvas is the spec</h3><p>Right-click a card to modify it, add a called function, or ask a question; right-click empty space to add draft functions or threads (dashed purple cards); drag from one card to another for a new call or notification; rewrite a card's explanation as a spec.</p><p>The change list is the single prompt exit: answers, changes, explanation refreshes and notes are all selectable, with visual and raw previews. AI marks each item with <code>vibec requests --done</code>, and vibec verifies intent deterministically — is the new function really called, does the drawn link really exist.</p></td>
    <td width="50%" valign="top"><h3>👀 Review only this round</h3><p>Changes are measured against a snapshot taken when you last clicked “Review complete” — independent of feature branches and without touching the index. Each changed function shows its explanation, AI-written <b>review points</b> (what changed, what to confirm, how to test) and a diff.</p><p>The commits panel draws a Git graph of all local branches; mouse side buttons / Alt+← → navigate back and forward.</p></td>
  </tr>
  <tr>
    <td valign="top"><h3>🛡️ Facts vs. AI claims</h3><p>Calls, thread creation and global-variable access are parsed <b>facts</b>; explanations, steps, notes, review points and AI-registered data flows are <b>AI claims</b>, marked with a muted purple AI badge and dotted edges. The inspector separates “Code facts” from “AI interpretation”.</p><p>When a callee or shared variable changes, the caller's explanation becomes <b>possibly stale</b>; calls through function pointers, callbacks or dispatch tables are flagged as <b>indirect calls</b> that the graph cannot show.</p></td>
    <td valign="top"><h3>✅ Deterministic checks and ownership</h3><p><code>vibec check</code> runs pluggable rule packs (currently FreeRTOS / embedded and generic concurrency): non-FromISR or blocking APIs in interrupts, unprotected variables shared between ISRs and tasks, and more — one click sends a fix request to the change list.</p><p>Mark each function as understood / reviewed / verified on hardware (with a verification record). Levels are bound to the function-body hash and expire when code changes; the Ownership panel shows coverage of thread and interrupt entry points.</p></td>
  </tr>
</table>

Currently supports C/C++, including pthread, RTOS tasks, interrupt entry points and global-variable access. Call analysis is heuristic: member calls are connected when object types can be inferred, and virtual-call candidates use dashed edges. Inspect the source to resolve complex dynamic calls.

## Workflow

```mermaid
flowchart LR
    A[AI writes code in a harness] --> B[Open the same project in vibec]
    B --> C[Read canvas, logic and source\nReview this round · see checks]
    C --> D[Sketch requirements on the canvas\nanswer · ask]
    D --> E[Preview and copy the change list]
    E --> F[AI reads .vibec/SKILL.md\nimplements · requests --done · check]
    F --> G[Files change, canvas refreshes\nintent verified · staleness updated]
    G --> C
```

vibec writes or updates the project's `.vibec/SKILL.md` during initialization and whenever the project opens. AI follows these rules in your harness to read source, update explanations and handle answers. Changes to library classification through `scope` require user confirmation. You can also initialize from the command line with `vibec init`.

## Three data layers

| Layer | Contents | Source and storage | How it follows code |
| --- | --- | --- | --- |
| Structure | Functions, calls, thread creation, members and line numbers | Automatically parsed from source with tree-sitter | Recomputed when opening a project or when files change |
| Semantics | Function summary / steps / note / choices, block labels and AI-inferred data flows | Written by AI via `vibec annotate` to `.vibec/annotations.json` | Function-body hashes ignore whitespace and comments; changed bodies mark explanations stale |
| User | Card positions, notes, sticky notes, answers and review records | User actions, stored in `.vibec/layout.json` | Maintained by the user; CLI exposes notes and pending answers to AI |
| Loop | Change requests (modify / new / link / spec / question) and notes | Canvas actions, stored in `.vibec/requests.json` and `.vibec/notes.md` | AI reads and completes them via `vibec requests`; vibec verifies by type |
| Ownership | Per-function understood / reviewed / verified levels and records | User confirmation, stored in `.vibec/ownership.json` | Bound to function-body hashes and expire when code changes; read-only for AI |

Structure is generated, semantics are refreshed as needed, and personal reading records persist. There is no second copy of the code to maintain by hand. Commit `.vibec/` to Git so explanations and reading records evolve with the source.

## 🚀 Quick start

1. Download and run the Windows installer from the [latest release](https://github.com/ana52070/vibec/releases/latest). It installs for the current user.
2. Download or clone this repository, choose “Open project folder…” in the launcher, and open [examples/stm32-freertos-demo](examples/stm32-freertos-demo). Explore four tasks, a UART interrupt, explanations and answerable questions.
3. For your own project, select directories to scan and confirm library badges during initialization. The launcher keeps recent projects; each project opens in its own window.
4. Choose “vibec CLI → Add to PATH” in the launcher, then reopen your terminal or harness so AI can call `vibec`.
5. Open “Change list” in the status bar, preview and copy the prompt into Claude Code, Codex or another harness. When AI is done, confirm each change in the Review panel, then sketch the next round on the canvas.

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
| `vibec review [--mark]` | List functions changed since the last review with AI review points; `--mark` sets a new baseline (a user action). |
| `vibec requests [--json] [--all]` | Show the change list; `--done <id> --note "what was done"` completes an item. |
| `vibec check [--json]` | Deterministic checks (rule packs: FreeRTOS / embedded, generic concurrency), grouped by severity. |
| `vibec owner [--json]` | Show the ownership checklist and score; `owner set` is for users only — AI must not set levels. |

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
