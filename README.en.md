<p align="center"><img src="src-tauri/icons/128x128.png" alt="Vibec" width="88" height="88"></p>
<h1 align="center">Vibec</h1>
<p align="center"><strong>AI writes the code. You stay in charge.</strong></p>
<p align="center">See AI-written code as a picture you can follow. Ask for changes on it, review on it, and merge when you are happy.</p>
<p align="center">
  <a href="https://github.com/ana52070/vibec/releases/latest"><img src="https://img.shields.io/github/v/release/ana52070/vibec?style=flat-square" alt="Latest version"></a>
  <a href="https://github.com/ana52070/vibec/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/ana52070/vibec/ci.yml?branch=master&style=flat-square" alt="Build status"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue?style=flat-square" alt="MIT license"></a>
  <img src="https://img.shields.io/badge/platform-Windows%2010%20%7C%2011-0078D4?style=flat-square" alt="Windows 10 / 11">
</p>
<p align="center"><a href="README.md">简体中文</a> · English</p>

![The canvas: a greenhouse controller with three threads](docs/images/canvas-en.png)

Vibec is a Windows desktop client for vibe coding. It does not write code itself. That stays with the tool you already use, such as Claude Code, Codex or Gemini CLI. Vibec takes care of the other half: understanding what the AI wrote, saying exactly what should change, and reviewing one small piece at a time.

## How it works

1. **Read the picture.** The AI draws your project as a canvas: one colour per thread, one box per function, with steps written in plain words. Click a step to see its source on the right.
2. **Ask for something.** Write one sentence, or edit the canvas directly: add a step, remove one, reword one.
3. **Hand it to the AI.** One click starts a chat on the right: what it is doing, which lines it changed and what needs your approval, all in the same window. You can also open a command-line tool in the built-in terminal, or copy the prompt. The AI works in a separate folder and leaves your working copy alone.
4. **Review the PR.** The AI returns small PRs that take about ten minutes each. Changed steps are numbered on the canvas so you can walk through them. Changes the canvas does not show are listed separately, so nothing slips by.
5. **Try it, then merge.** Follow the test steps for real, and merge once it works.

![Reviewing a PR: changes are marked on the canvas](docs/images/review-en.png)

Your data stays on your computer, in the project's `.vibec` folder. The canvas is committed along with the code, issues and PRs are kept locally, and merging is an ordinary Git merge. There is no account, and Vibec does not upload your code anywhere.

## Chat with AI in the client

![Chatting with an AI in the client](docs/images/chat-en.png)

Vibec connects to agents through [ACP](https://agentclientprotocol.com). Claude Code, Codex, Google Antigravity, Gemini CLI and dozens more are in the official registry, and DeepSeek Harness (through the community adapter [deepseek-acp](https://github.com/xintaofei/deepseek-acp)) is built in. Install any of them with one click in Settings, or add your own. They use your own account and handle their own sign-in; Vibec never touches your keys. Modes, models and permissions are the agent's own. When it needs your approval, Vibec passes the question on as it is.

Each issue has its own chat. When you send a PR back, your comments go to the same chat, so the AI still remembers what it did. You can also bring in past sessions from Claude Code and other tools, or fork a new chat from any turn to try another path.

## What is inside

| | |
|---|---|
| **Canvas** | Threads by colour, control flow and shared variables, linked to the source both ways. Steps that no longer match the source are flagged |
| **Chat** | The AI view holds every chat: groups, pins, search and tabs. A timeline shows each step and the lines it changed, and diagrams in answers are drawn. Or keep a chat on the right beside the canvas |
| **Review** | Every change numbered, overlaid or side by side. Changes off the canvas show who they affect |
| **Git** | Commit tree, branches, line diffs and commits, with the AI tool behind each commit |
| **Editor** | Tabs, search across files, go to definition, completion, conflict protection. Detects encodings such as GBK and saves back in the same one |
| **Terminal** | PowerShell, CMD, Git Bash and WSL built in, or go straight into Claude Code and other tools |
| **SSH** | Reads your existing SSH config and connects with one click. Uses the system ssh and never stores passwords |
| **Plugins** | Written as web pages, run in a sandbox, every permission approved by you. See [Write a plugin](docs/plugins.md) |

![The built-in terminal](docs/images/terminal-en.png)

The interface comes in English and Chinese, with a light and a dark-frame theme.

## Install

Download `Vibec_x.y.z_x64-setup.exe` from [Releases](https://github.com/ana52070/vibec/releases/latest) and run it. No administrator rights needed.

- Requires 64-bit Windows 10 (1809 or later) or Windows 11, and [Git](https://git-scm.com/download/win).
- The installer has no paid code-signing certificate, so Windows may show "Windows protected your PC" the first time. Choose **More info → Run anyway**.
- Later versions are offered inside the client and install with one click. Update packages are signature-checked.
- 1.0 is a rewrite and a separate program from 0.1. Please uninstall the old one yourself.

On first start, choose **Try the sample project**: a small project with a finished canvas and a PR waiting for your review. It takes a few minutes to go through the whole flow.

## Use it on your own project

Open the project folder. If it has no canvas yet, the start page gives you a prompt for your AI tool, which then draws the project by the rules. The rules and the checking come from `vbc`, a command-line tool installed with the client. Every step the AI draws has to be found in the source, or it does not count.

The canvas works best with C, C++, JavaScript, TypeScript and Python. Other languages with braces work too.

## Privacy

Vibec collects no data. It goes online only for these: asking GitHub once a day whether there is a new version (you can turn this off), reading the official ACP registry when you open the Agents page and downloading an agent when you click Install, and plugins you installed reaching the addresses they declared.

Agents are programs made by their own vendors. When you chat with one, it sends content to its provider under its own terms, just as it does on the command line. Chats are stored only on your computer, in `.vibec`.

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md). For security issues, see [SECURITY.md](SECURITY.md).

## License

[MIT](LICENSE). The open-source components used and their licences are listed in `THIRD-PARTY.txt` in the install folder. AI tool icons come from [Codeg](https://github.com/spacering-net/codeg) (Apache-2.0); trademarks belong to their owners.
