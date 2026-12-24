"""一批样子齐全的对话，给检查和截图用：各种状态、分组、子 Agent、出错、压缩、改文件。"""

import json, time

NOW = int(time.time() * 1000)
MIN, HOUR, DAY = 60_000, 3_600_000, 86_400_000
up = lambda t, **k: {"k": "up", "t": t, "u": k}
said = lambda t, x, m="m": up(t, sessionUpdate="agent_message_chunk", content={"type": "text", "text": x}, messageId=m)
think = lambda t, x: up(t, sessionUpdate="agent_thought_chunk", content={"type": "text", "text": x})


def tool(t, i, kind, title, status="completed", ms=400, name=None, boss=None, **k):
    meta = {"claudeCode": {**({"toolName": name} if name else {}), **({"parentToolUseId": boss} if boss else {})}}
    late = {x: k.pop(x) for x in ("content", "rawOutput") if x in k}
    a = up(t, sessionUpdate="tool_call", toolCallId=i, kind=kind, title=title, status="in_progress", content=[], _meta=meta, **k)
    b = up(t + ms, sessionUpdate="tool_call_update", toolCallId=i, status=status, **late)
    return [a] if status == "in_progress" else [a, b]


def out(x):
    return [{"type": "content", "content": {"type": "text", "text": x}}]


def diff(path, old, new):
    return [{"type": "diff", "path": path, "oldText": old, "newText": new}]


R = "D:/demo/greenhouse/"
T = NOW - 26 * MIN
RICH = [
    {"k": "user", "t": T, "blocks": [{"type": "text", "text": "温度快到设定值时风扇会来回开关，帮我看看是哪里的问题，顺手修了"}]},
    {"k": "turn", "t": T, "state": "start", "model": "Opus 5.6"},
    think(T + 900, "**先找到控制风扇的地方**\n\n看看 climate.cpp 里怎么比较温度的。"),
    *tool(
        T + 2000,
        "a1",
        "read",
        "Read climate.cpp",
        locations=[{"path": R + "src/control/climate.cpp", "line": 12}],
        content=out(
            "```\n    12→void controlOnce() {\n    13→  float t = readTemp();\n    14→  if (t > kTarget) fan(true);\n    15→  else fan(false);\n    16→}\n```"
        ),
    ),
    *tool(T + 3000, "a2", "read", "Read logger.cpp", locations=[{"path": R + "src/common/logger.cpp"}], content=out("...")),
    *tool(
        T + 4000,
        "a3",
        "search",
        "grep kTarget",
        rawInput={"pattern": "kTarget"},
        content=out("src/control/climate.cpp:14\nsrc/control/climate.cpp:3"),
    ),
    said(T + 5000, "找到了：只有一个门限，温度在 26℃ 上下抖一点点，风扇就跟着开关。我加一段回差。", "m1"),
    *tool(
        T + 7000,
        "b1",
        "edit",
        "Edit climate.cpp",
        locations=[{"path": R + "src/control/climate.cpp", "line": 14}],
        content=diff(
            R + "src/control/climate.cpp",
            "  if (t > kTarget) fan(true);\n  else fan(false);",
            "  if (t > kTarget + kGap) fan(true);\n  else if (t < kTarget - kGap) fan(false);",
        ),
    ),
    *tool(
        T + 8000,
        "b2",
        "edit",
        "Write test",
        locations=[{"path": R + "tests/test_gap.cpp"}],
        content=diff(R + "tests/test_gap.cpp", None, '#include "climate.h"\n\nint main() {\n  return checkGap() ? 0 : 1;\n}'),
    ),
    *tool(
        T + 10000,
        "c1",
        "execute",
        "cmake --build build",
        ms=9000,
        status="failed",
        rawInput={"command": "cmake --build build", "description": "编译一遍"},
        rawOutput={"exitCode": 2},
        content=out("[ 50%] Building CXX object climate.o\nclimate.cpp:14:22: error: 'kGap' was not declared in this scope"),
    ),
    *tool(
        T + 20000,
        "c2",
        "edit",
        "Edit climate.h",
        locations=[{"path": R + "src/control/climate.cpp"}],
        content=diff(R + "src/control/climate.cpp", "const float kTarget = 26;", "const float kTarget = 26;\nconst float kGap = 0.5;"),
    ),
    *tool(
        T + 23000,
        "d1",
        "execute",
        "cmake --build build",
        ms=11000,
        rawInput={"command": "cmake --build build"},
        rawOutput={"exitCode": 0},
        content=out("[100%] Built target greenhouse"),
    ),
    *tool(
        T + 35000,
        "d2",
        "execute",
        "ctest",
        ms=4200,
        rawInput={"command": "ctest --test-dir build --output-on-failure"},
        rawOutput={"exitCode": 0},
        content=out("\x1b[32m100% tests passed\x1b[0m, 0 tests failed out of 9"),
    ),
    *tool(
        T + 40000,
        "d3",
        "execute",
        "grep -rn fan src/legacy",
        rawInput={"command": "grep -rn oldFan src"},
        status="failed",
        rawOutput={"exitCode": 1},
    ),
    *tool(
        T + 42000,
        "e1",
        "think",
        "Task",
        ms=21000,
        name="Task",
        rawInput={"description": "复查还有没有别的地方直接开关风扇", "subagent_type": "Explore", "prompt": "..."},
        content=out("查过了，只有 `src/control/climate.cpp` 这一处。"),
    ),
    *tool(T + 44000, "e2", "search", "grep fan(", name="Grep", boss="e1", rawInput={"pattern": "fan("}),
    *tool(T + 48000, "e3", "read", "Read plan.cpp", name="Read", boss="e1", locations=[{"path": R + "src/control/climate.cpp"}]),
    up(
        T + 65000,
        sessionUpdate="plan",
        entries=[
            {"content": "找到抖动的原因", "status": "completed"},
            {"content": "加回差", "status": "completed"},
            {"content": "补测试", "status": "completed"},
        ],
    ),
    said(
        T + 66000,
        "修好了。原因是**只有一个门限**：温度在 26℃ 附近抖动时，风扇跟着反复开关。\n\n现在高于 26.5℃ 才开，低于 25.5℃ 才关：\n\n```cpp\nif (t > kTarget + kGap) fan(true);\nelse if (t < kTarget - kGap) fan(false);\n```\n\n| 温度 | 以前 | 现在 |\n|---|---|---|\n| 26.1℃ | 开 | 保持不变 |\n| 25.9℃ | 关 | 保持不变 |\n\n编译和 9 个测试都通过。回差值 `kGap` 在 `src/control/climate.cpp:4`，想更灵敏就调小。",
        "m2",
    ),
    up(T + 67000, sessionUpdate="usage_update", used=48200, size=200000),
    {
        "k": "turn",
        "t": T + 68000,
        "state": "end",
        "stop": "end_turn",
        "error": None,
        "usage": {"inputTokens": 5200, "outputTokens": 2100, "cachedReadTokens": 41000, "totalTokens": 48300},
    },
]
T2 = NOW - 9 * MIN
MORE = [
    {"k": "user", "t": T2, "blocks": [{"type": "text", "text": "再加一个手动模式"}]},
    {"k": "turn", "t": T2, "state": "start", "model": "Opus 5.6"},
    up(
        T2 + 500,
        sessionUpdate="tool_call",
        toolCallId="z1",
        kind="other",
        title="Compact",
        status="completed",
        content=[],
        _meta={"contextCompaction": {"version": 1, "preTokens": 152000, "postTokens": 21000}},
    ),
    *tool(T2 + 1000, "z2", "read", "Read", locations=[{"path": R + "src/control/climate.cpp"}]),
    {
        "k": "turn",
        "t": T2 + 6000,
        "state": "end",
        "stop": "error",
        "usage": None,
        "error": {"text": 'API Error: 529 {"type":"error","error":{"type":"overloaded_error","message":"Overloaded"}}', "auth": False},
    },
]


def chat(i, title, agent="claude-acp", ago=0, status="review", **k):
    t = NOW - ago
    return {
        "id": i,
        "agent": agent,
        "title": title,
        "issue": None,
        "created": t - 30 * MIN,
        "updated": t,
        "session": "9f1c2ab4-77d0-4c1e-a1f5-" + i.rjust(12, "0"),
        "turns": 2,
        "status": status,
        "pinned": 0,
        "ended": t,
        "seen": t,
        "model": "Opus 5.6",
        "branch": "master",
        "tokens": {"input": 9800, "output": 4100, "cache_read": 82000, "cache_write": 0, "total": 95900},
        "context": {"used": 48200, "size": 200000},
        "spent": 74000,
        "from": None,
        "source": "",
        "named": False,
        **k,
    }


CHATS = [
    chat("t1", "风扇在设定温度附近来回开关", ago=9 * MIN),
    chat("t2", "给传感器读数加滤波", "antigravity-acp", ago=40 * MIN, seen=0),
    chat("t3", "把温室控制的主线讲清楚", ago=3 * HOUR, pinned=NOW, status="done"),
    chat("t4", "日志写满磁盘怎么办", ago=5 * HOUR, status="done"),
    chat("t5", "串口偶尔收不到数据", "antigravity-acp", ago=DAY + 2 * HOUR),
    chat("t6", "继电器的接线表整理成文档", ago=4 * DAY, status="cancelled"),
    chat("t7", "升级编译器以后有 12 个警告", ago=6 * DAY, status="done"),
    chat("t8", "第一次读这个项目", ago=20 * DAY, status="done"),
]
LOGS = {
    "t1": RICH + MORE,
    "t2": [
        {"k": "user", "t": NOW - 41 * MIN, "blocks": [{"type": "text", "text": "给传感器读数加滤波"}]},
        {"k": "turn", "t": NOW - 41 * MIN, "state": "start"},
        said(
            NOW - 40 * MIN,
            "可以用滑动平均，走一遍是这样：\n\n```mermaid\nflowchart LR\n  A[读传感器] --> B{队列满了吗}\n  B -- 满了 --> C[丢掉最旧的]\n  B -- 没满 --> D[放进队列]\n  C --> D\n  D --> E[(算平均值)]\n```\n\n要是写错了：\n\n```mermaid\nflowchart LR\n  A --> --> B\n```",
        ),
        {"k": "turn", "t": NOW - 40 * MIN, "state": "end", "stop": "end_turn", "error": None},
    ],
}
INIT = f"window.__withagents = 1; window.__chats = {json.dumps(CHATS, ensure_ascii=False)}; window.__logs = {json.dumps(LOGS, ensure_ascii=False)};"
