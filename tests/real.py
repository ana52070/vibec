"""只读打开一个真实项目，量耗时、看样子。python tests/real.py <exe> <项目路径> [要打开的文件名]。不建需求、不保存、不提交。"""

import os, shutil, subprocess, sys, tempfile, time
from pathlib import Path
from playwright.sync_api import sync_playwright

exe, root = Path(sys.argv[1]).resolve(), sys.argv[2]
tmp = Path(tempfile.mkdtemp(prefix="vibec_real_"))
app = subprocess.Popen(
    [str(exe)], env={**os.environ, "VIBEC_DEBUG_PORT": "9334", "VIBEC_DATA_DIR": str(tmp / "data"), "WEBVIEW2_USER_DATA_FOLDER": str(tmp)}
)
try:
    with sync_playwright() as pw:
        for _ in range(30):
            try:
                b = pw.chromium.connect_over_cdp("http://127.0.0.1:9334")
                break
            except Exception:
                time.sleep(0.5)
        p = b.contexts[0].pages[0]
        p.set_default_timeout(30000)
        errs = []
        p.on("pageerror", lambda e: errs.append(str(e)))
        p.wait_for_selector("body.ready")
        p.evaluate("r => localStorage.setItem('vibec:recent', JSON.stringify([{root: r, name: 'x'}]))", root)
        t = time.time()
        p.reload()
        p.wait_for_selector("body.ready")
        print(f"打开用时 {time.time() - t:.1f} 秒")
        for name, a in [
            ("open", {"path": root}),
            ("list", {"root": root}),
            ("status", {"root": root}),
            ("canvas", {"root": root}),
            ("stamp", {"root": root}),
            ("graph", {"root": root, "n": 400}),
            ("symbols", {"root": root}),
            ("symbols", {"root": root}),
            ("find", {"root": root, "q": {"text": "queue", "case": False, "word": False, "regex": False, "include": "", "exclude": ""}}),
            ("empty_dirs", {"root": root}),
            ("rules", {"root": root}),
            ("git_user", {"root": root}),
        ]:
            print(
                name,
                p.evaluate(
                    "async ([n, a]) => { const t = performance.now(), r = await window.__TAURI_INTERNALS__.invoke(n, a); return [Math.round(performance.now() - t) + ' ms', Array.isArray(r) ? r.length + ' 条' : (n === 'git_user' ? '读到了' : JSON.stringify(r).slice(0, 160))] }",
                    [name, a],
                ),
            )
        p.keyboard.press("Control+p")
        p.keyboard.type(sys.argv[3] if len(sys.argv) > 3 else "main")
        p.keyboard.press("Enter")
        p.wait_for_selector(".cm-line")
        p.wait_for_timeout(500)
        p.screenshot(path=str(Path(__file__).parent / "shots" / "real-project.png"))
        frames = lambda name, js: print(
            name,
            p.evaluate(
                "(js) => new Promise(ok => { const t0 = performance.now(); new Function(js)(); const click = performance.now() - t0; let last = performance.now(), worst = 0, n = 0; (function f() { const now = performance.now(); worst = Math.max(worst, now - last); last = now; n++; now - t0 < 420 ? requestAnimationFrame(f) : ok(`点击 ${click.toFixed(0)} ms，420 ms 内 ${n} 帧，最长一帧 ${worst.toFixed(0)} ms`) })() })",
                js,
            ),
        )
        for k, t in ((0, "切到 Git"), (1, "切到画布"), (2, "切到文件"), (0, "再到 Git"), (2, "再到文件")):
            frames(t, f"document.querySelectorAll('#seg button')[{k}].click()")
            p.wait_for_timeout(200)
        frames("收左栏", "document.querySelector('#left button').click()")
        frames("开左栏", "document.querySelector('#left button').click()")
        frames("收右栏", "document.querySelector('#rail .on').click()")
        frames("开右栏", "document.querySelector('#rail button').click()")
        frames("展开文件夹", "document.querySelector('.tree .dir').click()")
        p.wait_for_timeout(300)
        p.screenshot(path=str(Path(__file__).parent / "shots" / "real-project2.png"))
        print("页面报错", errs)
finally:
    app.terminate()
    app.wait(10)
    time.sleep(1)
    shutil.rmtree(tmp, ignore_errors=True)
