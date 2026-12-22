"""给 README 截图：真客户端打开示例工程，中英文各一套，写进 docs/images。
python tests/pictures.py target/debug/vibec.exe <放示例工程的空文件夹>（它的路径会出现在图里）"""

import json, os, subprocess, sys, tempfile, time
from pathlib import Path
from playwright.sync_api import sync_playwright
from PIL import Image

EXE, DEMO = Path(sys.argv[1]).resolve(), Path(sys.argv[2]).resolve()
OUT = Path(__file__).parent.parent / "docs/images"
data = tempfile.mkdtemp(prefix="vibec_pictures_")
env = {**os.environ, "VIBEC_DATA_DIR": data + "/data", "WEBVIEW2_USER_DATA_FOLDER": data + "/webview", "VIBEC_DEBUG_PORT": "9335"}
app = subprocess.Popen([str(EXE)], env=env)
try:
    with sync_playwright() as pw:
        for _ in range(40):
            try:
                b = pw.chromium.connect_over_cdp("http://127.0.0.1:9335")
                break
            except Exception:
                time.sleep(0.5)
        p = b.contexts[0].pages[0]
        p.set_default_timeout(8000)
        p.context.new_cdp_session(p).send(
            "Emulation.setDeviceMetricsOverride", {"width": 1480, "height": 900, "deviceScaleFactor": 1.5, "mobile": False}
        )

        def shot(name):
            p.wait_for_timeout(900)
            f = OUT / f"{name}-{lang}.png"
            p.screenshot(path=str(f), scale="device")
            Image.open(f).convert("RGB").quantize(256, dither=Image.Dither.NONE).save(f, optimize=True)
            print(f.name, Image.open(f).size, f.stat().st_size // 1024, "KB")

        for lang in ("zh", "en"):
            (DEMO / lang).mkdir()
            vbc = str(EXE.with_name("vbc.exe"))
            subprocess.run([vbc, "sample", str(DEMO / lang)], env={**env, "VIBEC_LANG": lang}, check=True, capture_output=True)
            root = str(DEMO / lang / "vibec-demo")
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
finally:
    app.terminate()
