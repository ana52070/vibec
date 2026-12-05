"""1434 沙盒预览验收；所有写入在 finally 中按原始字节恢复。"""
from pathlib import Path
from playwright.sync_api import sync_playwright, expect
import subprocess
import os
import re

# 被测工程：环境变量 VIBEC_ROOT（与浏览器预览相同），需是 git 仓库
ROOT = Path(os.environ["VIBEC_ROOT"])
A, B, C = "src/common/app_arguments.h", "src/common/onceToken.h", "CMakeLists.txt"
originals = {rel: (ROOT / rel).read_bytes() for rel in [A, B, C]}
before = subprocess.check_output(["git", "-C", str(ROOT), "diff", "--binary"])
OUT = Path(os.environ.get("TEMP", "/tmp")) / "vibec-tabs-evidence"
OUT.mkdir(parents=True, exist_ok=True)
try:
 with sync_playwright() as p:
    browser = p.chromium.launch(channel="chrome", headless=True)
    context = browser.new_context(viewport={"width": 1800, "height": 1100}, permissions=["clipboard-read", "clipboard-write"])
    page = context.new_page()
    errors = []
    page.on("pageerror", lambda error: errors.append(str(error)))
    page.goto("http://localhost:1434")
    page.wait_for_selector(".ex-explorer")
    def bar(g=0): return page.get_by_role("tablist", name="第一编辑组" if g == 0 else "第二编辑组")
    def tab(rel, g=0): return bar(g).locator(f'[data-rel="{rel}"]')
    def surface(g=0): return page.locator(f'.et-file-surface[data-group="{g}"]:visible')
    def editor(g=0): return surface(g).locator(".cm-content")
    def open_file(rel):
        page.keyboard.press("Control+p")
        field = page.get_by_role("combobox", name="查找文件或函数")
        field.fill(rel)
        expect(page.get_by_role("option").first).to_be_visible()
        field.press("Enter")
        page.wait_for_selector(".et-file-surface:visible .cm-content")
    def menu(rel, label, g=0):
        tab(rel, g).click(button="right")
        page.get_by_role("menuitem", name=re.compile("^" + re.escape(label) + r"(?:\s*Ctrl|$)")).click()
    def dirty(text, g=0):
        editor(g).click()
        page.keyboard.press("Control+Home")
        page.keyboard.insert_text(text)
        expect(surface(g).locator(".ed-path")).to_contain_text("●")
    def names(g=0): return bar(g).locator("[data-rel]").evaluate_all("es => es.map(e => e.dataset.rel)")
    def drag(rel, source, target, to_rel=None):
        src = tab(rel, source)
        dst = tab(to_rel, target) if to_rel else bar(target).locator(".et-tab-tail")
        src.drag_to(dst, target_position={"x": 2, "y": 15})
    for rel in [A, B, C]: open_file(rel)
    drag(C, 0, 0, A)
    assert names() == [C, A, B], names()
    assert bar().get_by_role("tab").first.inner_text() == "画布"
    tab(A).click(button="right")
    assert page.get_by_role("menuitem").all_text_contents() == ["关闭Ctrl+W", "关闭其他", "关闭右侧", "关闭已保存", "关闭全部", "保存Ctrl+S", "全部保存", "复制路径", "复制相对路径", "在资源管理器中显示", "向右拆分Ctrl+\\"]
    page.screenshot(path=str(OUT / "context-menu.png"))
    page.keyboard.press("Escape")
    menu(A, "复制相对路径")
    assert page.evaluate("navigator.clipboard.readText()") == A
    menu(A, "复制路径")
    assert page.evaluate("navigator.clipboard.readText()").replace("\\", "/").endswith("/" + A)
    page.get_by_role("textbox", name="按文件名过滤").fill("不存在")
    menu(A, "在资源管理器中显示")
    expect(page.locator(f'[role="treeitem"][title="{A}"]')).to_have_attribute("aria-selected", "true")
    assert page.get_by_role("textbox", name="按文件名过滤").input_value() == ""
    menu(C, "关闭右侧")
    assert names() == [C]
    open_file(A); open_file(B)
    tab(B).click(button="middle")
    assert names() == [C, A]
    menu(A, "关闭其他")
    assert names() == [A]
    open_file(B)
    tab(A).click(); dirty("// 标签验收一\n")
    menu(A, "关闭已保存")
    assert names() == [A]
    menu(A, "向右拆分")
    expect(bar(1)).to_be_visible()
    expect(editor(1)).not_to_contain_text("标签验收一")
    # 两组已有同路径时保留源脏实例，防止丢弃内容。
    drag(A, 0, 1)
    expect(tab(A)).to_be_visible()
    expect(editor(0)).to_contain_text("标签验收一")
    menu(A, "保存", 0)
    expect(editor(1)).to_contain_text("标签验收一", timeout=10000)
    expect(tab(A).locator(".ed-close")).not_to_have_class(re.compile("ed-dirty"))
    page.screenshot(path=str(OUT / "split-editors.png"))
    # 当前组接收快速打开，移动后 DOM 身份与撤销记录保留。
    tab(A, 1).click()
    # 资源管理器与搜索命中均在当前右组打开。
    page.get_by_role("textbox", name="按文件名过滤").fill("CMakeLists.txt")
    page.locator(f'[role="treeitem"][title="{C}"]').click()
    expect(tab(C, 1)).to_be_visible()
    page.keyboard.press("Control+w")
    page.keyboard.press("Control+Shift+f")
    search = page.get_by_role("textbox", name="搜索工程文本")
    search.fill("cmake_minimum_required")
    hit = page.locator('.sr-hit[title^="CMakeLists.txt:"]').first
    expect(hit).to_be_visible()
    hit.click()
    expect(tab(C, 1)).to_have_attribute("aria-selected", "true")
    page.keyboard.press("Control+w")
    open_file(B)
    expect(tab(B, 1)).to_be_visible()
    dirty("// 跨组内容\n", 1)
    moved_id = tab(B, 1).get_attribute("data-tab-id")
    page.locator(f'[data-editor-id="{moved_id}"] .cm-content').evaluate("e => window.movedEditor = e")
    drag(B, 1, 0)
    expect(tab(B, 0)).to_be_visible()
    assert page.locator(f'[data-editor-id="{moved_id}"] .cm-content').evaluate("e => e === window.movedEditor")
    expect(editor()).to_contain_text("跨组内容")
    editor().click()
    page.keyboard.press("Control+z")
    expect(editor()).not_to_contain_text("跨组内容")
    # 左右分隔条与键盘拆分；最多两组。
    handle = page.get_by_role("separator", name="调整编辑组宽度")
    initial = surface(0).bounding_box()["width"]
    box = handle.bounding_box(); page.mouse.move(box["x"]+2, box["y"]+80); page.mouse.down(); page.mouse.move(box["x"]+122, box["y"]+80, steps=12); page.mouse.up()
    assert surface(0).bounding_box()["width"] > initial + 60
    handle.dblclick()
    tab(A, 1).click(); page.keyboard.press("Control+\\")
    assert page.get_by_role("tablist").count() == 2
    # 双实例分别修改；保存失败时不能关闭。
    tab(A).click(); dirty("// 左组待保存\n")
    tab(A, 1).click(); dirty("// 右组独立修改\n", 1)
    menu(A, "保存", 0)
    expect(surface(1).locator(".ed-conflict")).to_be_visible(timeout=10000)
    menu(A, "关闭", 1)
    dialog = page.get_by_role("alertdialog")
    expect(dialog).to_contain_text(A)
    dialog.get_by_role("button", name="全部保存", exact=True).click()
    expect(dialog.get_by_role("alert")).to_be_visible()
    expect(tab(A, 1)).to_be_visible()
    dialog.get_by_role("button", name="取消", exact=True).click()
    menu(A, "关闭全部", 1)
    dialog.get_by_role("button", name="不保存", exact=True).click()
    expect(bar(1)).to_have_count(0)
    # 批量关闭的三条路径：取消、不保存、全部保存。
    tab(A).click(); dirty("// 批量修改甲\n")
    tab(B).click(); dirty("// 批量修改乙\n")
    menu(A, "关闭全部")
    expect(dialog).to_contain_text(A); expect(dialog).to_contain_text(B)
    page.screenshot(path=str(OUT / "batch-close.png"))
    dialog.get_by_role("button", name="取消", exact=True).click()
    assert len(names()) == 2
    # 浏览器卸载保护直接检验事件取消；原生重载提示点取消。
    assert page.evaluate("() => { const e = new Event('beforeunload', {cancelable:true}); window.dispatchEvent(e); return e.defaultPrevented; }")
    dialogs = []
    def dismiss(d): dialogs.append(d.type); d.dismiss()
    page.on("dialog", dismiss)
    page.evaluate("setTimeout(() => location.reload(), 0)")
    page.wait_for_timeout(500)
    assert dialogs == ["beforeunload"], dialogs
    page.remove_listener("dialog", dismiss)
    assert len(names()) == 2
    # 延迟真实行标记请求，让连续保存命令的重叠窗口稳定出现。
    held = []
    holding = [True]
    def hold_git(route):
        if holding[0]: held.append(route)
        else: route.continue_()
    page.route("**/__vibec/file-changes?**", hold_git)
    # 标签获得焦点时 Ctrl+S 仍保存当前文件。
    tab(A).click(); page.keyboard.press("Control+s")
    expect(tab(A).locator(".ed-close")).not_to_have_class(re.compile("ed-dirty"))
    menu(B, "全部保存")
    assert held, "单文件保存应在行标记请求处等待"
    expect(tab(B).locator(".ed-close")).to_have_class(re.compile("ed-dirty"))
    holding[0] = False
    for route in held: route.continue_()
    page.unroute("**/__vibec/file-changes?**", hold_git)
    expect(tab(A).locator(".ed-close")).not_to_have_class(re.compile("ed-dirty"))
    expect(tab(B).locator(".ed-close")).not_to_have_class(re.compile("ed-dirty"))
    tab(A).click(); dirty("// 关闭保存甲\n")
    tab(B).click(); dirty("// 关闭保存乙\n")
    menu(A, "关闭全部")
    dialog.get_by_role("button", name="全部保存", exact=True).click()
    expect(bar().locator("[data-rel]")).to_have_count(0)
    assert "关闭保存甲" in (ROOT / A).read_text(encoding="utf-8")
    assert "关闭保存乙" in (ROOT / B).read_text(encoding="utf-8")
    open_file(A); dirty("// 放弃修改\n")
    page.keyboard.press("Control+w")
    expect(dialog).to_be_visible()
    dialog.get_by_role("button", name="不保存", exact=True).click()
    assert "放弃修改" not in (ROOT / A).read_text(encoding="utf-8")
    open_file(A); open_file(B)
    tab(A).click(); page.keyboard.press("Control+Tab")
    expect(tab(B)).to_have_attribute("aria-selected", "true")
    expect(page.locator(".et-crumb-file")).to_have_text(B)
    page.keyboard.press("Control+w")
    expect(tab(B)).to_have_count(0)
    # 保存尚未结束时的关闭请求必须在完成后执行。
    tab(A).click(); dirty("// 保存期间请求关闭\n")
    held.clear(); holding[0] = True
    page.route("**/__vibec/file-changes?**", hold_git)
    page.keyboard.press("Control+s")
    expect(tab(A).locator(".ed-close")).not_to_have_class(re.compile("ed-dirty"))
    page.keyboard.press("Control+w")
    expect(tab(A)).to_be_visible()
    holding[0] = False
    for route in held: route.continue_()
    page.unroute("**/__vibec/file-changes?**", hold_git)
    expect(tab(A)).to_have_count(0)
    # 画布只提供两项关闭菜单。
    bar().locator(".et-canvas").click(button="right")
    assert page.get_by_role("menuitem").all_text_contents() == ["关闭其他", "关闭全部"]
    page.get_by_role("menuitem", name="关闭全部", exact=True).click()
    expect(bar().locator("[data-rel]")).to_have_count(0)
    assert not page.evaluate("() => { const e = new Event('beforeunload', {cancelable:true}); window.dispatchEvent(e); return e.defaultPrevented; }")
    assert errors == [], errors
    print("通过：排序、全菜单、路径复制、资源定位、中键关闭、双组与跨组拖动、撤销保留、宽度调整、保存同步与冲突、关闭三分支、快捷键、面包屑、beforeunload，无页面异常")
    browser.close()
finally:
 for rel, content in originals.items(): (ROOT / rel).write_bytes(content)
 after = subprocess.check_output(["git", "-C", str(ROOT), "diff", "--binary"])
 assert before == after, "沙盒差异必须与测试前逐字节一致"
 print("沙盒已按原始字节恢复，原有未提交差异完全保留")
