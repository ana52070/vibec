"""给 README 截图：真客户端打开示例工程，中英文各一套，写进 docs/images。
python tests/pictures.py target/debug/vibec.exe <放示例工程的空文件夹>（它的路径会出现在图里）"""

import base64, json, os, subprocess, sys, tempfile, time
from pathlib import Path
from playwright.sync_api import sync_playwright
from client import attach
from PIL import Image

TALK = {  # 一段存好的对话，照真实的一次改写。不启动 Agent，图每次都一样
    "zh": (
        "清空旧任务的那一步，注释里请写清楚为什么要清空。",
        "看一下队列和锁",
        "改好了，PR 2 已经重新交上，等你看。\n\n`src/control/climate.cpp` 清空那一行的上方加了注释：\n\n```cpp\n// 分析一张要好几秒，不清空就会越积越多\nstd::queue<Photo>().swap(photo_queue_);\n```\n\n画布上的这一步也补了同样意思的小字。**程序逻辑没有动。**",
        ["找到清空的那一行", "把原因写进注释", "核对画布，重新交 PR"],
    ),
    "en": (
        "For the step that clears old photos, please explain in the comment why it is needed.",
        "Look at the queue and its lock",
        "Done. PR 2 is submitted again and ready for you.\n\nI added a comment above the line in `src/control/climate.cpp`:\n\n```cpp\n// One photo takes seconds; old ones would pile up\nstd::queue<Photo>().swap(photo_queue_);\n```\n\nThe step on the canvas has the same note. **The logic is unchanged.**",
        ["Find the line that clears the queue", "Explain why in the comment", "Check the canvas and submit again"],
    ),
}


OTHERS = {
    "zh": [
        ("带我看懂主线", "claude-acp", 1, "done"),
        ("给温度读数加滤波", "antigravity-acp", 2, "review"),
        ("日志写满磁盘怎么办", "claude-acp", 50, "done"),
    ],
    "en": [
        ("Walk me through the main flow", "claude-acp", 1, "done"),
        ("Smooth the temperature readings", "antigravity-acp", 2, "review"),
        ("Logs are filling the disk", "claude-acp", 50, "done"),
    ],
}


def talk(root, lang):
    ask, think, answer, plan = TALK[lang]
    now = int(time.time() * 1000)
    up = lambda s, **u: {"k": "up", "t": now - s * 1000, "u": u}
    tool = lambda s, i, kind, **k: up(s, sessionUpdate="tool_call", toolCallId=i, kind=kind, title="", status="completed", **k)
    path = f"{root}/src/control/climate.cpp".replace("\\", "/")
    old = "    std::queue<Photo>().swap(photo_queue_);"
    log = [
        {"k": "user", "t": now - 60000, "blocks": [{"type": "text", "text": ask}]},
        {"k": "turn", "t": now - 60000, "state": "start"},
        up(50, sessionUpdate="agent_thought_chunk", content={"type": "text", "text": f"**{think}**"}),
        up(48, sessionUpdate="plan", entries=[{"content": t, "status": "completed"} for t in plan]),
        tool(45, "a", "read", locations=[{"path": path}], content=[]),
        tool(
            30,
            "b",
            "edit",
            locations=[{"path": path}],
            content=[
                {"type": "diff", "path": path, "oldText": old, "newText": "    // " + answer.split("// ")[1].split("\n")[0] + "\n" + old}
            ],
        ),
        tool(20, "c", "execute", rawInput={"command": "vbc check"}, content=[]),
        tool(12, "d", "execute", rawInput={"command": "vbc submit"}, content=[]),
        up(8, sessionUpdate="agent_message_chunk", messageId="m", content={"type": "text", "text": answer}),
        {"k": "turn", "t": now - 6000, "state": "end", "stop": "end_turn", "error": None},
    ]
    d = Path(root) / ".vibec/issues/chats/c-1-1"
    d.mkdir(parents=True)
    (d / "log.jsonl").write_text("\n".join(json.dumps(e, ensure_ascii=False) for e in log), encoding="utf-8")
    chat = {"id": "c-1-1", "agent": "claude-acp", "title": "新对话", "issue": 1, "created": now, "updated": now, "session": "", "turns": 1}
    chat |= {
        "title": ask.rstrip("。."),
        "model": "Opus 5.6",
        "branch": "vibec/1-2",
        "status": "review",
        "ended": now,
        "seen": now,
        "spent": 54000,
    }
    chat |= {"tokens": {"input": 5200, "output": 2100, "total": 48300}, "context": {"used": 48200, "size": 200000}}
    (d / "chat.json").write_text(json.dumps(chat, ensure_ascii=False), encoding="utf-8")
    for k, (title, agent, hours, status) in enumerate(OTHERS[lang]):
        t = now - int(hours * 3600e3)
        more = {
            "id": f"c-2-{k}",
            "title": title,
            "agent": agent,
            "issue": None,
            "created": t,
            "updated": t,
            "ended": t,
            "seen": t * (k != 1),
        }
        (d.parent / more["id"]).mkdir()
        (d.parent / more["id"] / "chat.json").write_text(
            json.dumps({**chat, **more, "status": status}, ensure_ascii=False), encoding="utf-8"
        )


EXE, DEMO = Path(sys.argv[1]).resolve(), Path(sys.argv[2]).resolve()
OUT = Path(__file__).parent.parent / "docs/images"
data = tempfile.mkdtemp(prefix="vibec_pictures_")
env = {**os.environ, "VIBEC_DATA_DIR": data + "/data", "WEBVIEW2_USER_DATA_FOLDER": data + "/webview", "VIBEC_DEBUG_PORT": "9335"}
app = subprocess.Popen([str(EXE)], env=env)
try:
    with sync_playwright() as pw:
        p = attach(pw, 9335)
        p.set_default_timeout(8000)

        def shot(name):
            p.wait_for_timeout(900)
            f = OUT / f"{name}-{lang}.png"
            # 直接按 1.5 倍取图。playwright 自己截的，清晰度随它的版本变
            view = {"x": 0, "y": 0, "width": 1480, "height": 900, "scale": 1.5}
            got = p.context.new_cdp_session(p).send("Page.captureScreenshot", {"format": "png", "clip": view})
            f.write_bytes(base64.b64decode(got["data"]))
            Image.open(f).convert("RGB").quantize(256, dither=Image.Dither.NONE).save(f, optimize=True)
            print(f.name, Image.open(f).size, f.stat().st_size // 1024, "KB")

        for lang in ("zh", "en"):
            (DEMO / lang).mkdir()
            vbc = str(EXE.with_name("vbc.exe"))
            subprocess.run([vbc, "sample", str(DEMO / lang)], env={**env, "VIBEC_LANG": lang}, check=True, capture_output=True)
            root = str(DEMO / lang / "vibec-demo")
            talk(root, lang)
            p.evaluate(
                "([l, r]) => { localStorage.clear(); localStorage.setItem('vibec:prefs', JSON.stringify({lang: l})); localStorage.setItem('vibec:recent', JSON.stringify([{root: r, name: 'greenhouse'}])); }",
                [lang, root],
            )
            p.reload()
            p.wait_for_selector(".fn")
            p.wait_for_timeout(1500)
            p.locator(".fn .step").nth(2).click()
            shot("canvas")
            p.keyboard.press("Control+`")
            p.wait_for_selector(".xterm-helper-textarea", state="attached")
            p.wait_for_timeout(3500)
            p.keyboard.type(f"function prompt {{ 'PS ' + $pwd + '> ' }}; cls; & '{vbc}' check; git log --oneline --graph --all -8")
            p.keyboard.press("Enter")
            p.wait_for_timeout(1500)
            shot("terminal")
            p.keyboard.press("Control+`")
            p.wait_for_timeout(500)
            p.locator(".chain .item").nth(1).click()
            p.wait_for_selector(".verdict ul")
            p.locator(".tabs button").nth(1).click()
            p.wait_for_timeout(1000)
            shot("review")
            p.keyboard.press("Control+4")
            p.click('.convo[data-id="c-1-1"]')
            p.wait_for_selector(".whead:not([hidden])")
            p.click(".whead:not([hidden])")
            p.wait_for_timeout(300)
            p.evaluate("document.querySelector('.clist').scrollTop = 0")
            shot("chat")
finally:
    app.terminate()
