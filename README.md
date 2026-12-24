<p align="center"><img src="src-tauri/icons/128x128.png" alt="Vibec" width="88" height="88"></p>
<h1 align="center">Vibec</h1>
<p align="center"><strong>代码是 AI 写的，主意还是你拿。</strong></p>
<p align="center">把 AI 写的代码画成一张看得懂的图，在图上提要求、审改动、点头合入。</p>
<p align="center">
  <a href="https://github.com/ana52070/vibec/releases/latest"><img src="https://img.shields.io/github/v/release/ana52070/vibec?style=flat-square&label=%E7%89%88%E6%9C%AC" alt="最新版本"></a>
  <a href="https://github.com/ana52070/vibec/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/ana52070/vibec/ci.yml?branch=master&style=flat-square&label=%E6%A3%80%E6%9F%A5" alt="检查状态"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/%E8%AE%B8%E5%8F%AF-MIT-blue?style=flat-square" alt="MIT 许可"></a>
  <img src="https://img.shields.io/badge/%E5%B9%B3%E5%8F%B0-Windows%2010%20%7C%2011-0078D4?style=flat-square" alt="Windows 10 / 11">
</p>
<p align="center">简体中文 · <a href="README.en.md">English</a></p>

![画布：一个三线程的温室控制程序](docs/images/canvas-zh.png)

Vibec 是给 vibecoding 用的 Windows 桌面客户端。它自己不写代码，写代码的还是你在用的 Claude Code、Codex、Gemini CLI 这些工具。Vibec 管的是另一半：让你看得懂 AI 写了什么，说得清想改哪里，并且每次只需要审一小块。

## 它怎么用

1. **看图。** AI 把工程画成画布：每个线程一个颜色，每个函数一个框，框里是大白话写的步骤。点一步，右边就是对应的源码。
2. **提需求。** 写一句想要什么，也可以直接在画布上加一步、删一步、改几个字。
3. **交给 AI。** 点一下，右边就开始和你的 AI 对话：它在做什么、改了哪几行、要你同意什么，都在同一个窗口里。也可以在内嵌终端里打开命令行工具，或者把提示词复制过去。AI 在单独的工作目录里干活，不碰你正在用的代码。
4. **审 PR。** AI 每次交回一个小 PR，约十分钟能看完。改过的步骤在图上标着号，一处处看过去；图上没画到的改动会单独列出来，不会漏。
5. **验收，合入。** 照着步骤实际跑一遍，对了再合进主分支。

![审一个 PR：改动标在画布上](docs/images/review-zh.png)

数据都留在你自己的电脑上，放在项目的 `.vibec` 文件夹里。画布跟着代码一起提交，需求和 PR 只存在本机，合入就是普通的 Git 合并。不需要账号，Vibec 也不会把代码传到任何地方。

## 直接和 AI 对话

![在客户端里和 AI 对话](docs/images/chat-zh.png)

Vibec 用 [ACP](https://agentclientprotocol.com) 接入各家的 Agent，Claude Code、Codex、Google Antigravity、Gemini CLI 等几十个都在官方清单里，DeepSeek Harness（用社区的 [deepseek-acp](https://github.com/xintaofei/deepseek-acp)）也内置了，设置里点一下就装，也能自己加。用的是你自己的账号，登录由它们自己完成，Vibec 不碰密钥。模式、模型和权限用的都是 Agent 自己的那一套，它要你同意时，Vibec 原样转达。

一个需求对应一个对话。打回 PR 的意见会接着发回同一个对话，它还记得前面做过什么。以前在 Claude Code 这些工具里聊过的，也能拿进来接着聊；想试另一条路，就从任意一轮分出一个新对话。

## 里面有什么

| | |
|---|---|
| **画布** | 线程分色、流程、共享变量，和源码互相跳转。源码改了、图没跟上时会标出来 |
| **对话** | AI 视角里管着全部对话：分组、置顶、搜索、标签页。每一步做了什么、改了哪几行都在时间线上，回答里的流程图直接画出来。也可以放在右边，边看画布边聊 |
| **审查** | 改动逐处编号，可以叠着看，也可以左右对照。画布外的改动会说明影响到谁 |
| **Git** | 提交树、分支、逐行差异、提交，每次提交是哪个 AI 工具做的都看得见 |
| **编辑器** | 标签页、全局搜索、跳转、补全、冲突保护。自动识别 GBK 等编码，按原编码存回去 |
| **终端** | 内嵌 PowerShell、CMD、Git Bash、WSL，也能直接进 Claude Code 等工具 |
| **SSH** | 读你已有的 SSH 配置，点一下就连。用系统自带的 ssh，不保存密码 |
| **插件** | 用网页就能写，关在沙盒里，权限逐条同意。见[插件开发](docs/插件开发.md) |

![内嵌终端](docs/images/terminal-zh.png)

界面有中文和英文，浅色和黑框两套配色。

## 安装

到 [Releases](https://github.com/ana52070/vibec/releases/latest) 下载 `Vibec_x.y.z_x64-setup.exe`，双击安装，不需要管理员权限。

- 需要 64 位的 Windows 10（1809 以上）或 Windows 11，以及 [Git](https://git-scm.com/download/win)。
- 安装包没有购买代码签名证书，第一次运行时 Windows 可能提示“已保护你的电脑”，点 **更多信息 → 仍要运行**。
- 之后有新版本会在客户端里提醒，点一下就能更新。更新包有签名校验。
- 1.0 是重新写的，和 0.1 是两个程序，旧版请自己卸载。

第一次打开可以选 **看看示例工程**：一个写好了画布、还有一个 PR 等着你审的小项目，几分钟就能走一遍流程。

## 用在自己的项目上

打开项目文件夹。还没有画布时，首页会给一段提示词，发给你的 AI 工具，它会照规矩把工程画出来。规矩和核对都由随客户端安装的命令行 `vbc` 提供，AI 画的每一步都要能在源码里找到，找不到就不算数。

画布对 C、C++、JavaScript、TypeScript、Python 支持得最好。其他用花括号的语言也能画。

## 隐私

Vibec 不收集任何数据。只有这几种情况会联网：每天问一次 GitHub 有没有新版本（设置里可以关）；打开设置里的 Agent 页时读 ACP 官方清单，点安装时下载那个 Agent；你自己装的插件连它声明过的地址。

Agent 是各家自己的程序。你和它对话时，它会按自己的规矩把内容发给它的服务商，这和你在命令行里用它一样。对话记录只存在本机的 `.vibec` 里。

## 参与开发

见 [CONTRIBUTING.md](CONTRIBUTING.md)。发现安全问题请看 [SECURITY.md](SECURITY.md)。

## 许可

[MIT](LICENSE)。用到的开源组件和它们的许可在安装目录的 `THIRD-PARTY.txt` 里。各 AI 工具的图标取自 [Codeg](https://github.com/spacering-net/codeg)（Apache-2.0），商标归各自所有者。
