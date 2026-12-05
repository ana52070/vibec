"""1441 外壳回归；截图只写入系统临时目录，不写工程文件。"""
import os
import re
from pathlib import Path
from playwright.sync_api import sync_playwright, expect

BASE = os.environ.get('VIBEC_PREVIEW_URL', 'http://localhost:1441')
OUT = Path(os.environ['TEMP']) / 'vibec-shell-evidence'
OUT.mkdir(exist_ok=True)

with sync_playwright() as p:
    browser = p.chromium.launch(channel='chrome', headless=True)
    context = browser.new_context(viewport={'width': 880, 'height': 620})
    errors = []
    context.on('page', lambda page: page.on('pageerror', lambda e: errors.append(str(e))))
    settings = context.new_page()
    settings.goto(BASE + '/?settings=1')
    zoom = settings.get_by_role('combobox', name='界面缩放', exact=True)
    expect(zoom).to_be_visible()
    assert zoom.locator('option').all_text_contents() == ['80%', '90%', '100%（默认）', '110%', '125%', '150%']
    assert settings.locator('.set-foot').count() == 0
    icons = settings.locator('.set-nav svg').evaluate_all('es => es.map(e => e.innerHTML)')
    assert len(set(icons)) == 7
    all_card_icons = []
    for category in ['外观', '编辑器', '文件', '画布', '提示词', '常规', '关于']:
        settings.get_by_role('button', name=category, exact=True).click()
        assert settings.evaluate('document.documentElement.scrollWidth <= innerWidth')
        assert settings.locator('.set-content').evaluate('e => e.scrollWidth <= e.clientWidth')
        cards = settings.locator('.set-card')
        assert cards.locator('.set-current').count() == cards.count()
        card_icons = cards.locator('h2 svg').evaluate_all('es => es.map(e => e.innerHTML)')
        assert len(card_icons) == len(set(card_icons))
        all_card_icons.extend(card_icons)
        settings.screenshot(path=str(OUT / f'settings-{category}.png'))
    assert len(all_card_icons) == len(set(all_card_icons))
    settings.get_by_role('button', name='外观', exact=True).click()
    settings.get_by_role('radio', name='深色', exact=True).click()
    expect(settings.locator('html')).to_have_attribute('data-theme', 'dark')
    settings.screenshot(path=str(OUT / 'settings-dark.png'))
    settings.get_by_role('radio', name='浅色', exact=True).click()
    zoom.select_option('110')
    app = context.new_page()
    app.set_viewport_size({'width': 1600, 'height': 960})
    app.goto(BASE)
    app.wait_for_selector('.statusbar')
    def bottom(page, selector):
        page.wait_for_function('(s) => Math.abs(document.querySelector(s).getBoundingClientRect().bottom - innerHeight) < 1', arg=selector)
    def scaled(page, value):
        page.wait_for_function('(n) => Number(document.getElementById("root").style.zoom) === n / 100', arg=int(value))
    scaled(app, '110')
    bottom(app, '.statusbar')
    app.screenshot(path=str(OUT / 'project-110.png'))
    launcher = context.new_page()
    launcher.goto(BASE + '/?launcher=1')
    bottom(launcher, '.launcher-wrap')
    bottom(settings, '.set-window')
    for key, value in [('Control+=','125'), ('Control+=','150'), ('Control+=','150'), ('Control+-','125'), ('Control+0','100')]:
        app.keyboard.press(key)
        expect(zoom).to_have_value(value)
        scaled(app, value)
        bottom(app, '.statusbar')
    for value in ['80', '90', '100', '110', '125', '150']:
        zoom.select_option(value)
        for page in [app, launcher, settings]: scaled(page, value)
        bottom(app, '.statusbar')
        bottom(launcher, '.launcher-wrap')
        bottom(settings, '.set-window')
    zoom.select_option('100')
    scaled(app, '100')
    app.set_viewport_size({'width': 1500, 'height': 800})
    bottom(app, '.statusbar')
    assert app.get_by_title('回到启动器（切换工程）').count() == 0
    app.locator('.crumb-p').click()
    expect(app.get_by_role('menuitem', name='打开其他工程…', exact=True)).to_be_visible()
    expect(app.get_by_role('menuitem', name=re.compile('最近工程')) .first).to_be_visible()
    expect(app.get_by_role('menuitem', name='在文件资源管理器中显示工程目录', exact=True)).to_be_visible()
    app.keyboard.press('Escape')
    files = ['src/common/app_arguments.h', 'src/common/onceToken.h', 'CMakeLists.txt']
    def bar(group=0): return app.get_by_role('tablist', name='第一编辑组' if group == 0 else '第二编辑组')
    def tab(rel, group=0): return bar(group).locator(f'[data-rel="{rel}"]')
    def names(group=0): return bar(group).locator('[data-rel]').evaluate_all('es => es.map(e => e.dataset.rel)')
    for rel in files:
        app.keyboard.press('Control+p')
        app.get_by_role('combobox', name='查找文件或函数').fill(rel)
        expect(app.get_by_role('option').first).to_be_visible()
        app.keyboard.press('Enter')
        expect(tab(rel)).to_be_visible()
    def drag(rel, source, target, dst=None, cancel=False):
        tab(rel, source).scroll_into_view_if_needed()
        destination = tab(dst, target) if dst else bar(target).locator('.et-tab-tail')
        destination.scroll_into_view_if_needed()
        a = tab(rel, source).bounding_box()
        b = destination.bounding_box()
        app.mouse.move(a['x'] + 12, a['y'] + 16)
        app.mouse.down()
        app.mouse.move(a['x'] + 14, a['y'] + 16)
        assert app.locator('.et-drag-ghost').count() == 0
        app.mouse.move(b['x'] + 2, b['y'] + 16, steps=12)
        expect(app.locator('.et-drag-ghost')).to_be_visible()
        expect(app.locator('.et-insert-before')).to_have_count(1)
        if cancel: app.keyboard.press('Escape')
        app.mouse.up()
        expect(app.locator('.et-drag-ghost')).to_have_count(0)
    drag(files[2], 0, 0, files[0])
    assert names() == [files[2], files[0], files[1]]
    assert bar().get_by_role('tab').first.inner_text() == '画布'
    drag(files[2], 0, 0, cancel=True)
    assert names() == [files[2], files[0], files[1]]
    tab(files[0]).click(button='right')
    app.get_by_role('menuitem', name=re.compile('^向右拆分')).click()
    drag(files[2], 0, 1)
    assert names(1) == [files[0], files[2]]
    drag(files[0], 0, 1)
    assert names() == [files[0], files[1]]
    assert names(1) == [files[0], files[2]]
    drag(files[2], 1, 0, files[0])
    assert names() == [files[2], files[0], files[1]]
    # 缩放后继续使用真实鼠标指针，命中仍应与标签几何位置一致。
    zoom.select_option('110')
    scaled(app, '110')
    bottom(app, '.statusbar')
    drag(files[1], 0, 0, files[2])
    assert names() == [files[1], files[2], files[0]], names()
    app.screenshot(path=str(OUT / 'pointer-tabs.png'))
    assert not errors, errors
    browser.close()
    print(f'通过：全部分类、图标、当前值、无横向溢出、三种窗口缩放、快捷键、工程菜单、指针排序/跨组/取消/重复保护；截图：{OUT}')
