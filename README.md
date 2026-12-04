# vibec

**画布视角 ⇄ 代码视角**。AI 在 harness 里写代码，你在 vibec 里读它。

```
harness 写代码 ──► vibec 打开同一目录 ──► 你读画布 / 看源码
      ▲                                        │
      └──── vibec stale + skill：AI 补白话说明 ◄─┘
```

## 三层分工（为什么不用人工维护两份文件）

| 层 | 内容 | 来源 | 过期？ |
|---|---|---|---|
| 结构层 | 函数、调用、线程启动、成员变量、行号 | tree-sitter 实时解析 | 永不：每次打开/文件变化都重算 |
| 语义层 | 每个函数的白话 summary / steps / note，AI 推断的数据流 | AI 通过 `vibec annotate` 写入 `.vibec/annotations.json` | 以函数体哈希（忽略空白和注释）判断，代码一改就标红 |
| 用户层 | 你拖拽后的卡片位置、备注、便签 | `.vibec/layout.json` | 只由你写 |

建议把 `.vibec/` 提交进 git，它和代码一起演进。

## 两个视图

- **线程画布**：一个线程一列，列内从上往下是调用顺序，每列默认只挑最多 4 张关键卡片（线程入口、开线程的、有数据交接的、写了说明的、你写了备注的），其余收在列头的“+N”里。线只走横竖：列内是树形的调用线，跨列只有“开线程”（绿）和“叫醒 / 传数据”（红虚线）两种。线程多时每行 5 列自动换行，跨行的线平时隐藏，选中一端才出现。共享变量不画线，放在右上角的“共享变量”矩阵里（变量 × 线程，写 / 读）。卡片可以拖动，位置会记住。
- **函数逻辑**：双击卡片进入。函数体变成缩进大纲：◆ 判断、⟳ 循环、调用、返回一行一行往下读；块上的白话标签由 AI 写。点函数名前的 ▸ 就地展开被调函数，双击进入；鼠标悬停某一行，右侧源码高亮对应行；只打印日志的语句会被淡化。

### Git 审阅

左栏“改动”页（只读，不会动你的仓库）：

- 选审阅范围：**未提交的改动**、**本分支全部改动**（相对 main / master），或某一个提交。
- 改动按函数列出（只改注释和空白的不算），按线程分组。画布上改过的卡片描橙色 / 绿色边，其余变淡。
- 点函数：右栏“改动”页显示这个函数的新旧对比；勾“已审”。函数之后再被改，会自动变回未审。审阅进度显示在标题栏上。
- harness 的分支和提交规则写在 skill 里：一个需求一个 `ai/xxx` 分支，一步一提交，用户说“合并”才合并。

### 备注和便签（用户层）

- 每个函数都可以写“我的备注”（右栏或函数逻辑页里的 ✎ 写备注），备注会显示在卡片上，有备注的函数总会出现在画布上。
- 画布右下角“+ 便签”可以放自由便签，拖动标题栏移动。
- 备注和便签存在 `.vibec/layout.json`，只由你来写。AI 运行 `vibec show` 时能看到你的备注，但不会改它。

## 安装与使用

1. 运行 `target/release/bundle/nsis/vibec_x.y.z_x64-setup.exe` 安装（只装到当前用户，不需要管理员）。
2. 打开 vibec，先出现**启动器**：左边“打开工程文件夹…”，右边是最近的工程（显示线程数、函数数、说明覆盖率）。
3. 第一次打开某个文件夹会先**初始化**：勾选要分析的子目录（第三方库、构建输出默认不勾），生成 `.vibec/`。
4. 启动器左下角“接入 AI”：
   - **Claude Code skill → 安装**：写到 `~/.claude/skills/vibec/SKILL.md`。
   - **vibec 命令行 → 加入 PATH**：把安装目录（里面自带 `vibec.exe`）加进当前用户的 PATH，重开终端 / harness 后生效。
5. 新工程没有说明时，工程窗口顶部会出现提示条，点“复制提示词”发给 harness，AI 写完画布会自动刷新。
6. 每个工程一个窗口；顶栏“切换工程”回到启动器；关掉最后一个工程窗口也会回到启动器。

## 从源码构建

```bash
cd app && npm install
npm run tauri dev          # 开发（会先编译 CLI 放到 src-tauri/binaries/）
npm run tauri build        # 打包 → target/release/bundle/nsis/*.exe（含 vibec.exe）

# 浏览器预览（调试 UI 用，不需要 Tauri）
cargo build -p vibec
VIBEC_ROOT=/path/to/project npm run dev   # http://localhost:1420/#fn=Class::method 直接进入函数逻辑；?launcher=1 看启动器（示例数据）
```

## 接入 harness

Claude Code：在启动器里一键安装 skill，然后在 harness 里说“更新画布”。其他 harness：把 `skills/vibec/SKILL.md` 的内容贴进它的系统提示或 AGENTS.md。

CLI 命令一览：

```
vibec map                  工程概览：模块、线程、覆盖率（--json 输出完整图）
vibec stale -l 20          待写/待更新说明的函数，按重要程度排序
vibec show <ID|Class::fn>  源码 + 调用关系 + 当前说明
vibec blocks <ID>          函数积木结构（写块标签用）
vibec annotate -f x.json   写回说明（哈希由 CLI 计算）
vibec prune                清掉已删除函数的说明
vibec changes [worktree|branch|<sha>]   这次改动涉及哪些函数（--json 带新旧函数体）
vibec git-info             分支、主线、提交列表（JSON）
vibec init --include src   只扫描指定目录
```

## 当前限制（MVP）

- 只支持 C/C++（含 pthread / RTOS 任务 / 中断入口 / 全局变量读写）。解析是启发式的，没有完整的类型推导：通过 `obj.method()` 调用时，只有在 `obj` 的类型能从成员变量、局部变量或参数推断出来的情况下才连线；推断不出来的调用宁可不连，可能的猜测用灰色虚线表示。
- 虚函数调用会连到所有子类的实现（虚线）。
- 画布暂时是只读的。“改画布 → 导出提示词”在下一阶段实现。
