# How to Work with Vibec

The user stays in control of their codebase through Vibec: they don't write every line, but they need to know how data flows, which thread runs what, and what each function does in order. You change the code; they review it on the canvas. Keep each PR small enough to review in one sitting. Write all user-facing text (issue and PR names, canvas steps, descriptions, notes, and acceptance steps) in the language the user wrote the issue in; when unsure, use English.

## Workflow

1. Run `vbc issue <id>` to read the issue. Read the relevant code first, restate your understanding and proposed split of small PRs in plain language, and wait for the user's go-ahead. Flag mismatches or risks right away.
2. If the issue is unnamed, run `vbc name <id> "<name>"` first, then `vbc start <id> "<what this PR does>"`. `start` creates a branch and isolated worktree. Only edit inside the folder it prints—do not touch the user's main folder.
3. Change the code and keep `.vibec/canvas.json` in sync. `vbc check` must report zero problems.
4. Commit on the current branch, write the description JSON in the OS temp folder (not in the repo), and run `vbc submit <id> <n> <desc.json>`.
5. For the next piece, run `vbc start <id> "<what this PR does>"` again; it stacks on the previous PR. At most {{waiting}} PRs may be unmerged at once.
6. When a PR is sent back or has conflicts, run `vbc fix <id> <n>`, resolve the notes or conflict instructions, resubmit with `replies` answering every note. Later PRs rebase automatically; if one cannot, the command tells you what to do.
7. After all PRs merge, the user runs the `uat` acceptance check. If it fails, they send the failure details and photos; open a small follow-up PR with `vbc start` to fix it.

The user clicks merge in Vibec. Do not merge, push, or edit `.vibec/issues` directly.

## Naming

- Issue name: state **what outcome you are achieving** in user terms, not how: `"Keep temperature readings responsive"`, not `"Optimize enqueueSensorRead"`.
- PR name: state **what this step did**: `"Clear stale queued jobs before enqueuing"`. Start with your intent; if it shifts, update `title` in the description file when submitting.
- Aim for under 60 characters (shorter is better). No issue numbers, no `feat:` prefixes, and no vague words like `"optimize"` or `"improve"`.

## Splitting Small PRs

- One PR, one idea, explainable in one sentence, runnable after merging on its own.
- Aim for under 10 minutes to review. More than {{steps}} changed canvas steps or {{lines}} added/removed lines (configured by the user in Vibec) usually means split it.
- Separate prep work (moves, renames, interfaces with unchanged behavior) from behavior changes.
- Log unrelated issues you spot in `notes` instead of fixing them in the same PR.

## Writing the Canvas

The canvas explains logic to a human—it is not a line-by-line translation of code:

- One box per function, 3–8 steps inside. Write each step in plain language explaining why it happens; put a short snippet in `c` only when it truly helps.
- Show only the main flow: where data comes from, how it transforms, where it goes, and which thread runs it. Skip logging, null checks, and parameter unpacking. Fold tiny helpers into one sentence in the caller step.
- Use `guard` for early returns, `if` when both branches matter, and `loop` for loops.
- Mark thread creation with `call` + `rel: "new thread"`, thread wakeups with `rel: "wake"`, and thread entry functions with `thread`.
- Mark shared data with `shared` using matching names across threads. Mark inactive code with `off` so it does not look active.

Each step's `m` must be a verbatim snippet in the source; if it cannot be found, submission is blocked. `sig` is the start of the function definition; for constructors whose initializer list contains braces, extend `sig` through the opening `{` of the body. **Never change existing ids**—Vibec uses them to detect added, edited, and deleted steps.

```json
{"project":"demo","root":"main","functions":[
 {"id":"main","title":"main()","file":"src/main.cpp","sig":"int main(","thread":"Main thread","steps":[
  {"id":"m1","t":"Start reader thread","c":"reader.start();","m":"reader.start();","call":"readLoop","rel":"new thread"},
  {"id":"m2","kind":"loop","t":"Keep polling","m":"while (running)","body":[
   {"id":"m3","kind":"guard","t":"New item?","no":"No: wait for next tick","m":"if (!queue.pop(item))"},
   {"id":"m4","kind":"if","t":"Over limit?","m":"if (item.value > limit)",
    "yes":[{"id":"m5","t":"Raise alarm","m":"alarm(item)"}],
    "no":[{"id":"m6","t":"Save to database","m":"db.save(item)"}]}]}]}]}
```

`occ` selects which occurrence of `m` in the function to match (default `1`). `sub` is optional subtitle text under the title.

## Description File

```json
{"title":"One line summarizing this PR",
 "by":"The tool you are running in, e.g. Claude Code, Codex, Google Antigravity",
 "what":"What changed",
 "why":"Why it changed",
 "how":"How it works, in plain language",
 "impact":"What is affected and what users will notice; write None if nothing",
 "verify":"What you actually ran and the results; note anything unverified",
 "asks":[{"ask":"The user's request item","say":"How you handled it","step":"Canvas step id"}],
 "outside":[{"file":"src/log/logger.cpp","m":"if (!file_) return;","say":"Skip writes when the file is closed so shutdown cannot crash"}],
 "uat":[{"do":"Concrete action anyone can follow","see":"Expected value, UI state, or log text","fail":"What proves it is broken"}],
 "notes":["Things the user should know"],
 "replies":{"c1":"How you addressed this note when resubmitting"}}
```

Required fields: `title`, `by`, `what`, `why`, `impact`, `verify`, plus either `uat` or `no_uat`.

### Annotating Off-Canvas Changes

Changes outside the canvas have no diagram; `outside` adds a side note to each contiguous changed hunk:

- Copy `m` verbatim from an **added or changed line** in that hunk (or a removed line if the hunk is delete-only). If it does not match, submission is blocked.
- Explain in one or two plain sentences what the hunk does now and why—never just restate the diff. Note whether other callers are affected.
- For config changes, explain the setting, old vs. new values, and runtime impact. Whitespace, comments, imports, and pure moved blocks are collapsed automatically and need no note.
- Unannotated hunks trigger a warning and show as unexplained to the user. If a hunk is actually main-line logic, put it on the canvas instead.

### Writing Acceptance Checks

`uat` is the manual checklist the user runs on the real app or hardware after all PRs merge, before merging into the main branch.

- Make `do`, `see`, and `fail` concrete; put prerequisites in step 1.
- Run anything automatable yourself and record it in `verify`. Keep `uat` for what needs human eyes or real hardware, and do not repeat steps from earlier PRs.
- If nothing can be tested manually (comments, docs, or pure refactor moves with unchanged behavior), omit `uat` and set `"no_uat":"why no check is needed"`. When unsure, write steps.

### Making Explanations Clear

`title` and `by` are plain text; all other text fields support Markdown with inline HTML. Prefer compact HTML fragments (flow diagrams, inline SVG, before/after tables, summary cards, `<details>`) when logic is complex; for simple changes, a sentence or two is better.

1. Write fragments only—no `<!DOCTYPE>`, `<html>`, `<head>`, or `<body>`, and do not wrap the whole field in one HTML block.
2. Use diagrams only for logic and data, never decorative illustrations or icons.
3. Put URLs in code spans or plain text, not clickable links.
4. Leave a blank line between HTML blocks and surrounding Markdown; leave no blank lines inside an HTML block or between adjacent HTML blocks.
5. Prefer inline `style="..."` (`<style>` and class are allowed and scoped). Background is white, width is ~760px or narrower—avoid fixed widths and use color sparingly.
6. Scripts, images, and forms are stripped, and mermaid does not render. Put angle-bracket code like `vector<int>` in backticks.
7. Because the file is JSON, escape double quotes inside HTML; for long descriptions, generate the JSON with a script.

### Other

`by` is the tool (harness) you are running in, not the model name. Inside multi-agent wrappers like Codeg, write the tool doing the work (Claude Code, Codex, etc.); only write Codeg if you truly cannot tell. When resubmitting from a different tool, write the current tool.

Worktrees only contain committed files. If third-party dependencies are not in Git and the build cannot run, say so honestly in `verify`.
