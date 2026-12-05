"""在 1433 临时工程预览中验证菜单、行内输入和画布交互。"""
from pathlib import Path
import json
import re
from playwright.sync_api import sync_playwright, expect

root = Path(Path(__file__).resolve().parents[2] / "target/menu-preview-root.txt").read_text(encoding="utf-8-sig").strip()
with sync_playwright() as p:
    browser = p.chromium.launch(channel="chrome", headless=True)
    page = browser.new_page(viewport={"width": 1900, "height": 1100})
    errors = []
    page.on("pageerror", lambda e: errors.append(str(e)))
    page.goto("http://localhost:1433/")
    page.wait_for_selector("[role=treeitem]")
    tree = page.get_by_role("tree", name="工程文件")

    for old in ["menu-test", "menu-renamed", "menu-nest"]:
        if Path(root, old).exists():
            page.request.post("http://localhost:1433/__vibec/fs-delete", data={"rel": old})
    project = page.request.get("http://localhost:1433/__vibec/view").json()
    page.request.post("http://localhost:1433/__vibec/notes", data={"notes": project["layout"].get("notes", {}), "stickies": []})
    page.request.post("http://localhost:1433/__vibec/layout", data={"view": "lanes", "positions": {}})
    page.reload()
    page.wait_for_selector("[role=treeitem]")

    def root_menu():
        tree.dispatch_event("contextmenu", {"clientX": 90, "clientY": 180})

    def choose(label):
        page.get_by_role("menuitem", name=label, exact=True).click()

    root_menu()
    choose("新建文件夹…")
    field = page.get_by_role("textbox", name="新建名称")
    field.fill("menu-test")
    field.press("Enter")
    directory = tree.get_by_title("menu-test", exact=True)
    expect(directory).to_be_visible()
    directory.click(button="right")
    choose("新建文件…")
    field.fill("a.c")
    field.press("Enter")
    file = tree.get_by_title("menu-test/a.c", exact=True)
    expect(file).to_be_visible()
    expect(page.get_by_role("tab", name="a.c")).to_be_visible()
    editor = page.locator(".ed-surface:visible .cm-content")
    editor.click()
    page.keyboard.insert_text("// 未保存内容")
    file.click()
    file.press("F2")
    page.get_by_role("textbox", name="重命名", exact=True).fill("blocked.c")
    page.get_by_role("textbox", name="重命名", exact=True).press("Enter")
    expect(page.locator(".exm-validation")).to_contain_text("请先保存")
    page.get_by_role("textbox", name="重命名", exact=True).press("Escape")
    file.press("Delete")
    page.get_by_role("button", name="移到回收站", exact=True).click()
    expect(page.locator(".ex-error")).to_contain_text("请先保存或关闭")
    assert Path(root, "menu-test/a.c").exists()
    expect(editor).to_contain_text("未保存内容")
    editor.click()
    page.keyboard.press("Control+s")
    expect(page.locator(".ed-tab .ed-dirty")).to_have_count(0)
    file.click(button="right")
    choose("新建文件…")
    field.fill("a.c")
    field.press("Enter")
    expect(page.locator(".exm-validation")).to_contain_text("目标已存在")
    field.fill("bad:name")
    field.press("Enter")
    expect(page.locator(".exm-validation")).to_contain_text("名称无效")
    field.press("Escape")
    file.click()
    file.press("F2")
    rename = page.get_by_role("textbox", name="重命名", exact=True)
    rename.fill("b.c")
    rename.press("Enter")
    expect(page.get_by_role("tab", name="b.c")).to_be_visible()
    directory.click()
    directory.press("F2")
    rename.fill("menu-renamed")
    rename.press("Tab")
    directory = tree.get_by_title("menu-renamed", exact=True)
    expect(directory).to_be_visible()
    expect(page.get_by_role("tab", name="b.c")).to_have_attribute("title", "menu-renamed/b.c")
    directory.click()
    directory.press("Delete")
    expect(page.get_by_role("alertdialog")).to_be_visible()
    page.get_by_role("button", name="取消", exact=True).click()
    expect(directory).to_be_visible()
    directory.press("Delete")
    page.get_by_role("button", name="移到回收站", exact=True).click()
    expect(directory).to_have_count(0)
    expect(page.get_by_role("tab", name="b.c")).to_have_count(0)
    assert not Path(root, "menu-renamed").exists()
    for rel in ["menu-nest", "menu-nest/deep"]:
        assert page.request.post("http://localhost:1433/__vibec/fs-create-dir", data={"rel": rel}).ok
    assert page.request.post("http://localhost:1433/__vibec/fs-create-file", data={"rel": "menu-nest/deep/seed.c"}).ok
    root_menu()
    choose("刷新")
    page.get_by_role("textbox", name="按文件名过滤").fill("seed.c")
    tree.get_by_title("menu-nest/deep/seed.c", exact=True).click(button="right")
    choose("新建文件…")
    expect(field).to_be_visible()
    field.press("Escape")
    assert page.request.post("http://localhost:1433/__vibec/fs-delete", data={"rel": "menu-nest"}).ok
    root_menu()
    choose("刷新")
    print("通过：新建目录/文件、自动开标签、重名和非法名、Esc、F2、失焦确认、目录改名更新标签、确认删除关闭标签")

    page.get_by_role("tab", name="画布", exact=True).click()
    page.wait_for_selector(".pcard")
    page.wait_for_timeout(700)
    card = page.locator(".pcard").first
    card.click(button="right")
    expect(page.get_by_role("menuitem", name="打开源码")).to_be_visible()
    expect(page.get_by_role("menuitem", name="看逻辑")).to_be_visible()
    page.keyboard.press("Escape")
    canvas = page.locator(".exm-canvas").bounding_box()
    x, y = canvas["x"] + 6, canvas["y"] + 8
    page.mouse.click(x, y, button="right")
    choose("新建便签")
    expect(page.locator(".sticky")).to_have_count(1)
    page.locator(".sticky textarea").fill("菜单测试便签")
    page.mouse.click(x, y)
    page.wait_for_timeout(250)
    assert json.loads(Path(root, ".vibec/layout.json").read_text(encoding="utf-8"))["stickies"][0]["text"] == "菜单测试便签"
    page.locator(".sticky button").click()
    page.mouse.click(x + 60, y + 60, button="right")
    choose("新建便签")
    page.mouse.move(x, y)
    page.mouse.down()
    page.mouse.move(canvas["x"] + canvas["width"] - 90, canvas["y"] + canvas["height"] - 100, steps=20)
    page.mouse.up()
    selected = page.locator(".react-flow__node.selected")
    assert selected.count() >= 2, selected.count()
    before = selected.evaluate_all("els => els.map(e => ({id:e.dataset.id, transform:e.style.transform}))")
    box = page.locator(".react-flow__node-card.selected .pcard").first.bounding_box()
    page.mouse.move(box["x"] + 60, box["y"] + 30)
    page.mouse.down()
    page.mouse.move(box["x"] + 95, box["y"] + 65, steps=12)
    page.mouse.up()
    page.wait_for_timeout(400)
    layout = json.loads(Path(root, ".vibec/layout.json").read_text(encoding="utf-8"))["views"]["lanes"]
    assert all(n["id"] in layout for n in before if not n["id"].startswith("sticky:")), (len(before), len(layout))
    after = selected.evaluate_all("els => els.map(e => ({id:e.dataset.id, transform:e.style.transform}))")
    assert all(a["transform"] != b["transform"] for a, b in zip(after, before))
    saved_sticky = json.loads(Path(root, ".vibec/layout.json").read_text(encoding="utf-8"))["stickies"][0]
    for n in after:
        pos = [round(float(v)) for v in re.findall(r"-?[\d.]+(?=px)", n["transform"])]
        assert pos == ([saved_sticky["x"], saved_sticky["y"]] if n["id"].startswith("sticky:") else layout[n["id"]])
    page.keyboard.press("Escape")
    expect(selected).to_have_count(0)
    box = page.locator(".react-flow__node-card").evaluate_all("""els => {
      for (const e of els) {
        const r = e.getBoundingClientRect();
        if (r.x > 300 && r.y > 100 && r.right < innerWidth - 60 && r.bottom < innerHeight - 120 && document.elementFromPoint(r.x - 6, r.y - 6)?.classList.contains('react-flow__pane')) return {x:r.x,y:r.y};
      }
      throw Error('没有适合验证部分相交的节点');
    }""")
    page.mouse.move(box["x"] - 6, box["y"] - 6)
    page.mouse.down()
    page.mouse.move(box["x"] + 25, box["y"] + 25, steps=5)
    page.mouse.up()
    assert selected.count() >= 1, "部分相交也应选中"
    page.mouse.click(x, y)
    expect(selected).to_have_count(0)
    # 真实浏览器鼠标事件验证右键拖动，与合成 contextmenu 分开。
    viewport = page.locator(".react-flow__viewport")
    transform = viewport.get_attribute("style")
    page.mouse.move(x, y)
    page.mouse.down(button="right")
    page.mouse.move(x + 90, y + 75, steps=15)
    assert page.locator(".exm-canvas").evaluate("e => getComputedStyle(e).cursor") == "grabbing"
    page.mouse.up(button="right")
    expect(page.get_by_role("menu")).to_have_count(0)
    assert viewport.get_attribute("style") != transform
    transform = viewport.get_attribute("style")
    box = page.locator(".pcard").first.bounding_box()
    page.mouse.move(box["x"] + 30, box["y"] + 20)
    page.mouse.down(button="right")
    page.mouse.move(box["x"] + 70, box["y"] + 55, steps=10)
    page.mouse.up(button="right")
    expect(page.get_by_role("menu")).to_have_count(0)
    assert viewport.get_attribute("style") != transform, "卡片上右键拖动也应平移"
    page.screenshot(path=str(Path(__file__).resolve().parents[2] / "target/menu-browser.png"))
    assert not errors, errors
    print(f"通过：卡片/空白菜单、便签编辑删除、混选 {sum(not n['id'].startswith('sticky:') for n in before)} 张卡片和便签、整体移动逐项保存、部分相交框选、空白点击/Esc、空白及卡片右键平移和 grabbing、拖后无菜单、无页面错误")
    browser.close()
