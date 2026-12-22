# 参与开发 · Contributing

[English below](#english)

## 准备

需要 Windows、[Rust](https://rustup.rs)（stable）、Node.js 22 以上、Git。跑检查还要 Python 3.10 以上和 Edge。

```
npm ci
npx tauri dev
```

## 代码在哪

| 目录 | 管什么 |
|---|---|
| `src/` | 界面。原生 JavaScript，没有用框架 |
| `src-tauri/` | 桌面外壳：窗口、终端、插件沙盒、更新 |
| `crates/canvas` | 读画布、核对源码、比较两个版本 |
| `crates/files` | 工程文件和 Git |
| `crates/flow` | 需求、小 PR、合入，以及给 AI 用的 `vbc` 命令行 |
| `crates/term`、`crates/plugins`、`crates/lang` | 终端、插件清单和安装、双语 |
| `examples/` | 示例工程（编译时会放进程序里）和示例插件 |
| `tests/` | 界面和整机检查 |

## 提交前

```
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
npm run format:check
node tests/i18n.mjs
```

界面检查用真的 Edge 和假后台，先开着 `npx vite`：

```
pip install -r tests/requirements.txt
python tests/check.py
```

整机检查用真的程序和真的 Git 仓库，全程在临时目录里：

```
npx tauri build --debug --no-bundle
python tests/e2e.py target/debug/vibec.exe
python tests/e2e_tools.py target/debug/vibec.exe
```

几条约定：

- 给人看的文字都要有中文和英文。界面里写 `` _`中文` ``，英文加到 `src/en.js`；Rust 里用 `tr!("中文", "English")`。
- 一次只改一件事，PR 越小越好。改了界面请附截图。
- 大的改动先开 issue 聊一下。

## 发布

改 `Cargo.toml`、`package.json`、`src-tauri/tauri.conf.json` 里的版本号，写好 `CHANGELOG.md`，合入后打 `vX.Y.Z` 标签并推送。剩下的由 `release.yml` 完成。

---

## English

You need Windows, [Rust](https://rustup.rs) (stable), Node.js 22+ and Git. The checks also need Python 3.10+ and Edge.

```
npm ci
npx tauri dev
```

| Folder | What it does |
|---|---|
| `src/` | The interface, in plain JavaScript without a framework |
| `src-tauri/` | The desktop shell: windows, terminal, plugin sandbox, updates |
| `crates/canvas` | Reads the canvas, checks it against the source, compares versions |
| `crates/files` | Project files and Git |
| `crates/flow` | Issues, small PRs, merging, and the `vbc` command line for the AI |
| `crates/term`, `crates/plugins`, `crates/lang` | Terminal, plugin manifests and installing, both languages |
| `examples/` | The sample project (built into the program) and a sample plugin |
| `tests/` | Interface and end-to-end checks |

Before you open a PR, run the commands in the Chinese section above; CI runs the same ones.

- Everything people read needs Chinese and English. In the interface write `` _`中文` `` and add the English to `src/en.js`; in Rust use `tr!("中文", "English")`. If you do not write Chinese, say so in the PR and we will fill it in.
- One change at a time, the smaller the better. Attach screenshots for interface changes.
- For anything large, open an issue first.
