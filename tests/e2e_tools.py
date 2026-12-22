"""真客户端：示例工程、终端、插件隔离、英文、更新。python tests/e2e_tools.py target/debug/vibec.exe。全程用临时数据目录，不碰本机的设置。"""

import json, os, shutil, subprocess, sys, tempfile, time
from pathlib import Path
from playwright.sync_api import sync_playwright

EXE = Path(sys.argv[1]).resolve()
ROOT = Path(__file__).parent.parent
SHOTS = Path(__file__).parent / "shots"
SHOTS.mkdir(exist_ok=True)
BAD = []
T0 = time.time()


def ok(n, c, x=""):
    print(f"{time.time() - T0:5.1f}" + ("  通过  " if c else "  失败  ") + n + (f"  {x}" if not c else ""), flush=True)
    c or BAD.append(n)


tmp = Path(tempfile.mkdtemp(prefix="vibec_tools_"))
port = 9334
app = subprocess.Popen(
    [str(EXE)],
    env={
        **os.environ,
        "VIBEC_DEBUG_PORT": str(port),
        "VIBEC_DATA_DIR": str(tmp / "data"),
        "WEBVIEW2_USER_DATA_FOLDER": str(tmp / "webview"),
    },
)
alive = lambda pid: str(pid).encode() in subprocess.run(["tasklist", "/FI", f"PID eq {pid}", "/NH"], capture_output=True).stdout
try:
    with sync_playwright() as pw:
        for _ in range(40):
            try:
                b = pw.chromium.connect_over_cdp(f"http://127.0.0.1:{port}")
                break
            except Exception:
                time.sleep(0.5)
        p = b.contexts[0].pages[0]
        p.set_default_timeout(8000)
        errs = []
        p.on("pageerror", lambda e: errs.append(str(e)))
        W = lambda t=300: p.wait_for_timeout(t)

        def call(name, **a):
            return p.evaluate(
                "async ([n, a]) => { try { return {ok: await window.__TAURI_INTERNALS__.invoke(n, a)} } catch (e) { return {err: String(e)} } }",
                [name, a],
            )

        def lang(l):
            p.evaluate("l => localStorage.setItem('vibec:prefs', JSON.stringify({lang: l}))", l)
            p.reload()
            p.wait_for_selector("body.ready")
            W(500)

        p.wait_for_selector("body.ready")
        lang("zh")
        ok("后台跟着界面用中文", call("lang")["ok"].startswith("zh"))
        # 示例工程：建到临时目录里（界面上的按钮会建到“文档”，这里不去动它），再当普通项目打开
        vbc = Path(call("vbc")["ok"])
        ok("vbc.exe 在程序旁边", vbc.exists(), str(vbc))
        out = {}
        for l in ("zh", "en"):
            r = subprocess.run(
                [str(vbc), "sample", str(tmp / l)],
                capture_output=True,
                env={**os.environ, "VIBEC_LANG": l, "VIBEC_DATA_DIR": str(tmp / "data2")},
            )
            out[l] = (r.stdout + r.stderr).decode("utf-8", "replace")
            ok(f"建出{l}示例工程", r.returncode == 0, out[l])
        demo = next((tmp / "zh").iterdir())
        p.evaluate("r => localStorage.setItem('vibec:recent', JSON.stringify([{root: r, name: 'demo'}]))", str(demo))
        p.reload()
        p.wait_for_selector(".fn")
        W(800)
        ok(
            "示例工程的画布没有对不上的",
            p.locator(".fn").count() == 11 and p.locator(".step.lost").count() == 0 and not p.locator("#notice:visible").count(),
            f"{p.locator('.fn').count()}",
        )
        p.screenshot(path=str(SHOTS / "real-sample.png"))
        p.click('.chain .item:has-text("入队前先清空")')
        p.wait_for_selector(".verdict ul")
        ok("示例里有一个等你审的 PR", "画布外改了 2 个文件" in p.inner_text(".verdict"), p.inner_text(".verdict"))
        p.screenshot(path=str(SHOTS / "real-sample-pr.png"))
        # 终端
        text = lambda: p.evaluate(
            "[...document.querySelectorAll('.term:not([hidden]) .xterm-accessibility-tree > div, .term:not([hidden]) .xterm-rows > div')].map(d => d.textContent).join('\\n')"
        )
        p.keyboard.press("Control+`")
        p.wait_for_selector(".xterm-helper-textarea", state="attached")
        ids = []
        for _ in range(60):
            ids = call("term_list").get("ok") or []
            W(100)
            if ids:
                break
        W(2500)
        mark = tmp / "写出来.txt"
        p.keyboard.type(f'cmd /c "echo 你好 vibec> "{mark}""')
        p.keyboard.press("Enter")
        for _ in range(60):
            if mark.exists() and mark.stat().st_size:
                break
            W(100)
        ok("终端里真的能跑命令", mark.exists(), str(ids))
        pid = tmp / "pid.txt"
        p.keyboard.type(f"python -c \"import os,time;open(r'{pid}','w').write(str(os.getpid()));time.sleep(600)\"")
        p.keyboard.press("Enter")
        for _ in range(80):
            if pid.exists() and pid.read_text():
                break
            W(100)
        n = int(pid.read_text() or 0) if pid.exists() else 0
        ok("能开一个一直跑的程序", n and alive(n))
        p.screenshot(path=str(SHOTS / "real-term.png"))
        p.keyboard.press("Control+c")
        W(1500)
        ok("Ctrl+C 能停掉它", n and not alive(n))
        pid.unlink(missing_ok=True)
        p.keyboard.press("ArrowUp")
        p.keyboard.press("Enter")
        for _ in range(80):
            if pid.exists() and pid.read_text():
                break
            W(100)
        n = int(pid.read_text() or 0) if pid.exists() else 0
        p.locator('.dtab.on [aria-label^="关闭"]').click()
        W(1500)
        ok("关标签，里面的程序一起结束", n and not alive(n), str(n))
        w0 = call("term_shells")["ok"]
        ok("找得到本机的终端程序", any("owershell" in s["name"].lower() or "pwsh" in s["id"] for s in w0), str(w0))
        # 插件
        r = call("plugin_inspect", path=str(ROOT / "examples/plugins/todo-list"))
        ok("示例插件清单合格", r.get("ok", {}).get("name") == "TODO 清单", str(r))
        r = call("plugin_install", path=str(ROOT / "examples/plugins/todo-list"), permissions=["project.read"])
        ok("装得上", "ok" in r, str(r))
        p.reload()
        p.wait_for_selector("#rail button")
        W(600)
        p.click('#rail [title="TODO 清单"]')
        f = p.frame_locator(".pluginframe")
        f.locator("#again").wait_for()
        W(1500)
        ok("插件在真客户端里跑起来", "没有要做的了" in f.locator("#list").inner_text(), f.locator("body").inner_text())
        ok("插件图标显示得出来", p.evaluate("[...document.querySelectorAll('#rail .plugicon')].every(i => i.naturalWidth > 0)"))
        fr = next(x for x in p.frames if "panel.html" in x.url)
        probe = fr.evaluate("""async () => { const r = []; const t = async (n, f) => { try { const v = await Promise.race([f(), new Promise((_, no) => setTimeout(() => no('silent'), 1500))]); r.push(n + '=' + JSON.stringify(v)); } catch (e) { (window.__why ??= []).push(n + ': ' + e); } };
            await t('internals', () => window.__TAURI_INTERNALS__.invoke('vbc')); await t('postMessage', async () => { const h = window.chrome?.webview; if (!h) throw 0; h.postMessage(JSON.stringify({cmd: 'open_url', callback: 1, error: 2, payload: {url: 'https://example.com'}})); throw 0; });
            await t('fetch-ipc', async () => (await fetch('http://ipc.localhost/vbc', {method: 'POST', body: '{}'})).status); await t('fetch-web', async () => (await fetch('https://example.com', {mode: 'no-cors'})).type); await t('parent', () => parent.document.title); await t('storage', () => localStorage.length); await t('eval', () => Function('return 1')()); return r; }""")
        ok("插件拿不到后台、网络和界面", probe == [], str(probe))
        print("      拦法：", fr.evaluate("window.__why"))
        log = tmp / "data/logs/vibec.log"
        for k in range(2):
            fr.evaluate("k => { window.__TAURI_INTERNALS__?.invoke('log_error', {text: 'FROM-PLUGIN-' + k}).catch(() => {}); }", k)
            W(500)
        call("log_error", text="FROM-APP")
        W(200)
        t = log.read_text(encoding="utf-8")
        ok("插件偷偷发的命令，后台没有执行", "FROM-APP" in t and "FROM-PLUGIN" not in t, t[-300:])
        W(100)
        print(
            "      日志：",
            (log.read_text(encoding="utf-8", errors="replace")[-300:] if log.exists() else "空").strip().replace("\n", " | "),
        )
        r = call("plugin_uninstall", id="vibec.todo-list")
        ok("卸得掉", "ok" in r and not call("plugins")["ok"], str(r))
        # 提示词文件、更新、外链、语言
        r = call("prompt_file", root=str(demo), kind="fix", id=1, n=2, extra="另外的要求")
        t = Path(r["ok"]).read_text(encoding="utf-8") if "ok" in r else str(r)
        ok("提示词写成文件", "另外的要求" in t and str(vbc).replace("\\", "/") in t.replace("\\", "/"), t[:300])
        r = call("update_check")
        ok("查更新不会卡住或崩掉", "ok" in r or len(r["err"]) > 4, str(r))
        print("      更新：", r)
        ok(
            "只肯打开 https 链接",
            "err" in call("open_url", url="file:///C:/Windows/System32/calc.exe") and "err" in call("open_url", url="http://example.com"),
        )
        lang("en")
        demo = next((tmp / "en").iterdir())
        p.evaluate("r => localStorage.setItem('vibec:recent', JSON.stringify([{root: r, name: 'demo'}]))", str(demo))
        p.reload()
        p.wait_for_selector(".fn")
        W(800)
        han = p.evaluate("(document.body.innerText.match(/[\\u4e00-\\u9fff]+/g) || []).slice(0, 9)")
        ok("英文示例工程、英文界面，没有中文", not han, str(han))
        p.locator(".chain .item").nth(1).click()
        p.wait_for_selector(".verdict ul")
        han = p.evaluate("(document.body.innerText.match(/[\\u4e00-\\u9fff]+/g) || []).slice(0, 9)")
        ok("英文 PR 页也没有中文", not han, str(han))
        p.screenshot(path=str(SHOTS / "real-en-pr.png"))
        ok("页面没有报错", not errs, str(errs[:3]))
finally:
    app.terminate()
    app.wait(10)
    time.sleep(1)
    shutil.rmtree(tmp, ignore_errors=True)
print(f"用时 {time.time() - T0:.0f} 秒", "，全部通过" if not BAD else f"，失败 {len(BAD)} 项")
sys.exit(bool(BAD))
