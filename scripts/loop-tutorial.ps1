<#
  vibec 循环教程：一键建演示工程
  用法（在仓库根目录的 PowerShell 里）：
    powershell -ExecutionPolicy Bypass -File scripts\loop-tutorial.ps1
    powershell -ExecutionPolicy Bypass -File scripts\loop-tutorial.ps1 -Target D:\demo\loop -Force
  做的事：把 examples\stm32-freertos-demo 复制成一个独立的 git 仓库（主干 main，一个初始提交），
  供你用真实的 harness（Claude Code / Codex）完整走一遍 issue → 小 PR → 审阅 → UAT → 合并。
#>
param(
  [string]$Target = (Join-Path $env:USERPROFILE 'vibec-loop-demo'),
  [switch]$Force
)
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [System.Text.UTF8Encoding]::new($false)

$repo = Split-Path -Parent $PSScriptRoot
$source = Join-Path $repo 'examples\stm32-freertos-demo'
$worktrees = "$Target-wt"

function Step($text) { Write-Host "  · $text" }

if (-not (Get-Command git -ErrorAction SilentlyContinue)) { throw '没找到 git，请先安装 Git for Windows。' }
if (-not (Test-Path $source)) { throw "没找到示例工程：$source（请在 vibec 仓库里运行本脚本）" }

if (Test-Path $Target) {
  if (-not $Force) { throw "目标目录已存在：$Target`n加 -Force 覆盖，或用 -Target 指定别的目录。" }
  Step "删除旧的演示工程 $Target"
  # 先清掉旧 worktree 的登记，避免残留
  if (Test-Path (Join-Path $Target '.git')) { git -C $Target worktree prune 2>$null | Out-Null }
  Remove-Item -Recurse -Force $Target
}
if (Test-Path $worktrees) {
  if (-not $Force) { throw "AI 的 worktree 目录已存在：$worktrees`n加 -Force 一并清理。" }
  Step "删除旧的 worktree 目录 $worktrees"
  Remove-Item -Recurse -Force $worktrees
}

Write-Host ''
Write-Host '创建演示工程' -ForegroundColor Cyan
Step "复制示例工程 → $Target"
Copy-Item -Recurse $source $Target

Push-Location $Target
try {
  Step '初始化 git 仓库（主干 main）'
  git init -q -b main
  if (-not (git config user.name)) { git config user.name 'vibec demo' }
  if (-not (git config user.email)) { git config user.email 'demo@vibec.local' }
  git add -A
  git commit -q -m '初始工程：STM32 + FreeRTOS 温采小板'
  Step ('初始提交 ' + (git rev-parse --short HEAD))
} finally { Pop-Location }

Write-Host ''
if (Get-Command vibec -ErrorAction SilentlyContinue) {
  Write-Host '✓ 命令行里能找到 vibec' -ForegroundColor Green
} else {
  Write-Host '! 命令行里找不到 vibec：打开 vibec 启动器，点「vibec 命令行 → 加入 PATH」，然后重开终端 / harness。' -ForegroundColor Yellow
}

Write-Host ''
Write-Host '下一步' -ForegroundColor Cyan
Write-Host "  1. 打开 vibec → 启动器「打开工程文件夹…」→ 选 $Target"
Write-Host '  2. 按 docs\LOOP-TUTORIAL.md 从「第 2 步」继续'
Write-Host "  3. AI 的 worktree 会放在 $worktrees（教程结束后可以整个删掉）"
