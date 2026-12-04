"""用本机 Playwright 检查预览界面；先在 1441 端口启动沙盒预览。"""
from pathlib import Path
from playwright.sync_api import sync_playwright

with sync_playwright() as p:
    browser = p.chromium.launch(channel="chrome", headless=True)
    page = browser.new_page(viewport={"width": 2000, "height": 1100})
    errors = []
    page.on("pageerror", lambda error: errors.append(str(error)))
    def ready():
        page.wait_for_selector(".ex-explorer")
        page.wait_for_function("document.querySelectorAll('[role=treeitem]').length > 0")
        page.wait_for_load_state("networkidle")

    page.goto("http://localhost:1441/")
    ready()
    files = page.request.get("http://localhost:1441/__vibec/files").json()
    project = page.request.get("http://localhost:1441/__vibec/view").json()
    stale = next(f for f in project["functions"] if f["status"] == "stale")
    page.get_by_role("textbox", name="按文件名过滤").fill(stale["file"].split("/")[-1])
    stale_row = page.get_by_title(stale["file"], exact=True)
    assert int(stale_row.locator(".ex-stale").inner_text()) == sum(f["file"] == stale["file"] and f["status"] == "stale" for f in project["functions"])
    assert int(stale_row.locator(".ex-count:not(.ex-stale)").inner_text()) == sum(f["file"] == stale["file"] and f["status"] == "missing" for f in project["functions"])
    page.get_by_role("textbox", name="按文件名过滤").fill("")

    def width(side):
        return page.locator(f".pane-{side}").bounding_box()["width"]

    def drag(side, delta):
        handle = page.locator(f".rz-{side}")
        box = handle.bounding_box()
        x, y = box["x"] + 2, box["y"] + 60
        page.mouse.move(x, y)
        page.mouse.down()
        assert page.locator(".body").evaluate("e => getComputedStyle(e).transitionDuration") == "0s"
        page.mouse.move(x + delta, y, steps=12)
        page.mouse.up()
        page.wait_for_timeout(350)

    assert len(files) == 98 and project["stats"]["files"] == 96
    drag("left", 100)
    drag("right", -100)
    assert width("left") == 364 and width("right") == 560
    page.get_by_title("src", exact=True).click()
    page.reload()
    ready()
    assert width("left") == 364 and width("right") == 560
    assert page.get_by_title("src", exact=True).get_attribute("aria-expanded") == "true"
    page.locator(".rz-left").dblclick()
    page.locator(".rz-right").dblclick()
    page.wait_for_timeout(350)
    assert width("left") == 264 and width("right") == 460
    drag("left", -1000)
    drag("right", 1000)
    assert width("left") == 180 and width("right") == 300
    drag("left", 1000)
    drag("right", -1000)
    assert width("left") == 560 and width("right") == 900
    page.set_viewport_size({"width": 1200, "height": 1000})
    page.wait_for_timeout(350)
    assert page.locator(".rail").bounding_box()["x"] + 44 <= 1200, "最大侧栏宽度不应把右侧按钮挤出视口"
    assert page.locator(".center").bounding_box()["width"] >= 180, "中间视图保持可用宽度"
    print("通过：双侧拖动、边界、持久化、双击复位、窄宽屏空间分配")

    page.set_viewport_size({"width": 1600, "height": 1100})
    page.locator(".rz-left").dblclick()
    page.locator(".rz-right").dblclick()
    directories = sorted({"/".join(f.split("/")[:i]) for f in files for i in range(1, len(f.split("/")))})
    page.evaluate("([key, dirs]) => localStorage.setItem(key, JSON.stringify(dirs))", [f"vibec.explorer.expanded:{project['root']}", directories])
    page.reload()
    ready()
    assert page.locator('[role="treeitem"]:not([aria-expanded])').count() == len(files)
    fn = sorted(project["functions"], key=lambda f: (f["file"], f["line"]))[0]
    field = page.get_by_role("textbox", name="按文件名过滤")
    field.fill(fn["file"].split("/")[-1].upper())
    page.get_by_title(fn["file"], exact=True).click()
    page.wait_for_function("document.querySelectorAll('.ex-outline .ex-fn').length > 0")
    assert page.get_by_title(fn["file"], exact=True).get_attribute("aria-selected") == "true"
    assert field.input_value() == ""
    outline = page.locator(".ex-outline .ex-fn")
    assert outline.count() == sum(f["file"] == fn["file"] for f in project["functions"])
    assert page.locator(".ex-threads .ex-fn").count() == len(project["threadMap"]["roots"])
    pane = page.locator(".ex-files .ex-content")
    pane.evaluate("e => e.scrollTop = e.scrollHeight")
    previous = pane.evaluate("e => e.scrollTop")
    page.locator(".ex-threads .ex-heading").click()
    page.wait_for_timeout(150)
    assert pane.evaluate("e => e.scrollTop") == previous, "折叠其他小节不应拉回当前文件"
    page.reload()
    ready()
    assert page.locator(".ex-threads .ex-heading").get_attribute("aria-expanded") == "false"
    page.locator(".ex-threads .ex-heading").click()
    page.locator(".ex-threads .ex-fn").first.click()
    page.wait_for_selector(".ex-outline .ex-selected")
    page.wait_for_timeout(400)
    page.locator(".ex-outline .ex-selected").dblclick()
    page.wait_for_timeout(400)
    page.wait_for_selector(".center .oview")
    print("通过：过滤、选中与祖先展开、大纲、线程、小节记忆、手动滚动")

    page.get_by_title("左侧栏", exact=True).click()
    page.wait_for_timeout(350)
    assert not page.locator(".rz-left").is_visible()
    page.get_by_title("左侧栏", exact=True).click()
    page.set_viewport_size({"width": 1000, "height": 900})
    page.wait_for_timeout(350)
    assert page.locator(".pane-left").evaluate("e => getComputedStyle(e).position") == "absolute"
    assert page.locator(".pane-right").evaluate("e => getComputedStyle(e).position") == "absolute"
    drag("left", 30)
    assert width("left") == 294
    page.screenshot(path=str(Path(__file__).resolve().parents[2] / "target/explorer-narrow.png"))
    page.set_viewport_size({"width": 1600, "height": 1100})
    page.wait_for_timeout(400)
    page.screenshot(path=str(Path(__file__).resolve().parents[2] / "target/explorer-wide.png"))
    assert not errors, errors
    print("通过：侧栏收起隐藏拖动条、窄窗口浮层及拖动、无页面运行错误")
    browser.close()
