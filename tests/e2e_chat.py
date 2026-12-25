"""真客户端里和 Agent 对话，用假 Agent，不联网、不花额度。
先 cargo build -p vibec-acp --example fake_agent，再 python tests/e2e_chat.py target/debug/vibec.exe"""

import json, os, subprocess, sys, tempfile, time
from pathlib import Path
from playwright.sync_api import sync_playwright
from client import attach

EXE = Path(sys.argv[1]).resolve()
FAKE = EXE.parent / "examples/fake_agent.exe"
SHOTS = Path(__file__).parent / "shots"
SHOTS.mkdir(exist_ok=True)
BAD = []
T0 = time.time()


def ok(n, c, x=""):
    print(f"{time.time() - T0:5.1f}" + ("  通过  " if c else "  失败  ") + n + (f"  {x}" if not c else ""), flush=True)
    c or BAD.append(n)


def fakes():
    r = subprocess.run(["tasklist", "/FI", "IMAGENAME eq fake_agent.exe", "/NH", "/FO", "CSV"], capture_output=True).stdout
    return r.count(b"fake_agent.exe")


tmp = Path(tempfile.mkdtemp(prefix="vibec_chat_"))
env = {**os.environ, "VIBEC_LANG": "zh", "VIBEC_DATA_DIR": str(tmp / "data")}
subprocess.run([str(EXE.with_name("vbc.exe")), "sample", str(tmp)], env=env, check=True, capture_output=True)
demo = next(d for d in tmp.iterdir() if (d / ".git").exists())
app = subprocess.Popen([str(EXE)], env={**env, "VIBEC_DEBUG_PORT": "9336", "WEBVIEW2_USER_DATA_FOLDER": str(tmp / "webview")})
try:
    with sync_playwright() as pw:
        p = attach(pw, 9336)
        p.set_default_timeout(10000)
        errs = []
        p.on("pageerror", lambda e: errs.append(str(e)))
        W = lambda t=300: p.wait_for_timeout(t)
        text = lambda sel=".aichat": p.inner_text(sel)
        rich = lambda: p.evaluate(
            "[...document.querySelectorAll('.act.reply .rich')].at(-1)?.shadowRoot.querySelector('.in').innerText || ''"
        )

        def until(js, seconds=15):  # 页面禁止 eval，只能从外面反复问
            end = time.time() + seconds
            while not p.evaluate(js):
                assert time.time() < end, js
                W(80)

        def say(t):
            p.fill(".cbox textarea", t)
            p.keyboard.press("Enter")

        def fake():  # 一定选中假的再说话，别花真额度
            p.click('.agents button:has-text("Fake")')
            assert "Fake" in p.inner_text(".agents .on")

        def done(n):
            until(f"document.querySelectorAll('.round').length === {n} && !document.querySelector('.round.live, .cgo.halt')")

        p.wait_for_selector("body.ready")
        p.evaluate(
            "r => { localStorage.setItem('vibec:prefs', JSON.stringify({lang: 'zh'})); localStorage.setItem('vibec:recent', JSON.stringify([{root: r, name: 'demo'}])); }",
            str(demo),
        )
        p.reload()
        p.wait_for_selector(".fn")
        p.keyboard.press("Control+,")
        p.click('.setnav button:has-text("Agent")')
        p.click('button:has-text("自己加一个")')
        p.fill(".sshform input >> nth=0", "Fake")
        p.fill(".sshform input >> nth=1", str(FAKE))
        p.click('dialog button:has-text("保存")')
        p.wait_for_selector('.arow:has-text("Fake")')
        ok("在设置里加上自己的 Agent", True)
        p.keyboard.press("Escape")
        p.keyboard.press("Control+Alt+i")
        fake()
        ok("还没说话时不启动、不建对话", fakes() == 0 and not (demo / ".vibec/issues/chats").exists())
        say("你好")
        done(1)
        ok("启动后拿到它的模式和模型", p.locator(".cpick").count() == 2 and fakes() == 1, str(fakes()))
        ok("流式回复，排好版", "你好" in rich(), rich()[:200])
        say("权限")
        p.wait_for_selector(".ask")
        ok("询问转到界面上，带着改动", p.locator(".ask .tdiff").count() == 1 and p.locator(".askrow button").count() == 3, text(".ask"))
        p.screenshot(path=str(SHOTS / "real-chat.png"))
        p.click(".askrow button.main")
        done(2)
        say("提问")
        p.wait_for_selector(".ask form")
        p.locator(".opt input[type=radio]").first.check()
        p.locator(".opt input[type=checkbox]").first.check()
        p.click('.askrow button:has-text("回答")')
        done(3)
        ok("问题答得回去", p.locator(".act.qa b").count() >= 2)
        say("慢")
        p.wait_for_selector(".round.live .act")
        p.click(".cgo.halt")
        done(4)
        ok("停得下来", "你停下了这一轮" in text())
        p.evaluate(
            """() => { const c = document.createElement('canvas'); c.width = c.height = 40; c.getContext('2d').fillRect(0, 0, 40, 40);
            const s = atob(c.toDataURL().split(',')[1]), d = new DataTransfer(); d.items.add(new File([Uint8Array.from(s, x => x.charCodeAt(0))], 'a.png', {type: 'image/png'}));
            document.querySelector('.cbox textarea').dispatchEvent(new ClipboardEvent('paste', {clipboardData: d, bubbles: true, cancelable: true})); }"""
        )
        p.wait_for_selector(".refs .pic")
        say("看图")
        done(5)
        p.reload()
        p.wait_for_selector(".fn")
        W(800)
        ok("刷新后不留下旧进程", fakes() == 0, str(fakes()))
        p.keyboard.press("Control+Alt+i")
        until("document.querySelectorAll('.round').length === 5")
        W(800)
        ok(
            "记录读得回来，图也在",
            p.evaluate("(() => { const i = document.querySelector('.mine .tpic'); return i && i.naturalWidth; })()") == 40,
        )
        say("接着说")
        done(6)
        ok("接回原来的会话", "接不回" not in text())
        p.click(".ctrust")
        p.click('#menu button:has-text("全部允许")')
        p.wait_for_selector(".ctrust.open")
        say("权限")
        done(7)
        ok(
            "全部允许后不再弹出来，真的替你点了头",
            not p.locator("section.ask").count()
            and p.evaluate("document.querySelectorAll('.round')[6].querySelector('.wbad:not([hidden])') === null")
            and '"k":"auto"' in "".join(f.read_text(encoding="utf-8") for f in (demo / ".vibec/issues/chats").glob("*/log.jsonl")),
        )
        p.click(".ctrust")
        p.click('#menu button:has-text("每次问我")')
        p.wait_for_selector(".ctrust:not(.open)")
        say("权限")
        p.wait_for_selector("section.ask")
        ok("切回来又会问", True)
        p.click(".askrow button.main")
        done(8)
        say("崩")
        p.wait_for_selector(".cstop:visible")
        ok("崩了会说清楚", "3" in text(".cstop"), text(".cstop"))
        p.click('.cstop button:has-text("重新连接")')
        p.wait_for_selector(".cstop", state="hidden")
        ok("能重新连上", fakes() == 1)
        p.locator(".issue .item").first.click()
        p.click("#rail button >> nth=0")
        p.click('.hand button[title="换一个工具"]')
        p.click('#menu button:has-text("Fake")')
        until("document.querySelector('.ctitle .path')?.textContent.includes('需求 #')")
        done(1)
        ok("需求直接交过去，提示词里有 vbc", "vbc" in text(".mine"))
        saved = lambda: [json.loads(f.read_text(encoding="utf-8")) for f in (demo / ".vibec/issues/chats").glob("*/chat.json")]
        chats = saved()
        ok("对话记着属于哪个需求", sorted(str(c["issue"]) for c in chats)[0] != "None" and len(chats) == 2, str(chats))
        # AI 视角
        p.keyboard.press("Control+4")
        p.wait_for_selector(".convo")
        ok("AI 视角里两个对话都在", p.locator(".convo").count() == 2)
        p.click("#bar .tab.add")
        fake()
        say("rich 帮我看看")
        done(1)
        head = text(".whead")
        ok("过程收成一行，步数、失败都数了", "条命令" in head and "子 Agent" in head and "失败" in text(".wrow"), head)
        p.click(".whead")
        W()
        ok(
            "连着的同类合成一组，子 Agent 单独一行",
            p.locator('.phead:has-text("子 Agent")').count() == 1 and "查看" in text(".pline"),
            text(".pline"),
        )
        p.screenshot(path=str(SHOTS / "real-talk.png"))
        say("第二句")
        done(2)
        me = next(c for c in saved() if c["turns"] == 2 and not c["issue"])
        ok("状态、模型、用量都记下来", me["status"] == "review" and me["model"] and me["tokens"]["total"] > 0 and me["branch"], str(me))
        p.locator(".round").first.hover()
        p.locator('.round >> nth=0 >> .tfoot [aria-label="从这里分出一个新对话"]').click()
        until("document.querySelectorAll('.round').length === 1")
        ok("从第一轮分出去", any(c["from"] and c["from"]["chat"] == me["id"] and c["from"]["turn"] == 0 for c in saved()), str(saved()))
        say("分出来以后接着说")
        done(2)
        ok("分出来的能接着说，原来的不动", next(c for c in saved() if c["id"] == me["id"])["turns"] == 2)
        p.locator(".said").first.hover()
        p.locator('.said >> nth=0 >> [aria-label^="改一改重新问"]').click()
        say("换一种问法")
        done(1)
        ok("改第一句等于新开一个", "换一种问法" in text(".mine") and len(saved()) == 5, str(len(saved())))
        p.fill(".talks header input", "分出来以后")
        p.wait_for_selector(".convo .hit")
        ok("搜得到聊过的内容", p.locator(".convo .hit").count() == 1)
        p.fill(".talks header input", "")
        p.click("#bar .tab.add")
        p.click(".cbring")
        p.wait_for_selector(".blist label")
        n = p.locator(".blist label:not(.known)").count()
        p.locator(".blist label:not(.known)").first.click()
        p.click("dialog.bring button.main")
        p.wait_for_selector("dialog", state="detached")
        until("document.querySelectorAll('.round').length > 0 && !!document.querySelector('.final .act.reply')")
        ok("以前的会话拿得进来", n > 0 and any(c["source"] == "import" for c in saved()))
        rounds = p.locator(".round").count()
        say("接着以前的说")
        done(rounds + 1)
        ok("拿进来的能接着聊", "接不回" not in text(".croom"))
        say("画图")
        done(rounds + 2)
        until("[...document.querySelectorAll('.act.reply .rich')].at(-1)?.shadowRoot.querySelector('.chart img')?.naturalWidth > 50")
        W(400)
        p.screenshot(path=str(SHOTS / "real-chart.png"))
        ok("真客户端里流程图画得出来", True)
        gap = p.evaluate(
            "(() => { const l = document.querySelector('#page .clist'); return l.scrollHeight - l.scrollTop - l.clientHeight })()"
        )
        ok("图画完内容变高，还贴在最下面", gap < 5, str(gap))
        p.locator(".convo").first.hover()
        p.locator(".convo").first.locator(".tgo").first.click()
        W(500)
        ok("置顶存得住", sum(c["pinned"] > 0 for c in saved()) == 1)
        p.reload()
        p.wait_for_selector(".convo")
        ok("重开还在 AI 视角，标签页和置顶都在", "置顶" in text(".talks") and p.locator("#bar .tab[data-id]").count() >= 3)
        dirty = subprocess.run(["git", "status", "--porcelain"], cwd=demo, capture_output=True, text=True).stdout
        ok("对话记录不会混进提交", ".vibec/issues" not in dirty, dirty)
        ok("页面没有报错", not errs, str(errs[:3]))
        p.evaluate("setTimeout(() => window.__TAURI_INTERNALS__.invoke('plugin:window|destroy', {label: 'main'}), 100)")
        app.wait(15)
        time.sleep(0.5)
        ok("关掉客户端，Agent 都跟着退出", fakes() == 0, str(fakes()))
except Exception:
    try:
        p.screenshot(path=str(SHOTS / "real-chat-error.png"))
    except Exception:
        pass
    raise
finally:
    app.poll() is None and app.kill()
sys.exit(bool(BAD))
