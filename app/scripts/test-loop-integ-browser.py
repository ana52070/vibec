"""验证循环入口事件、旧勾选移除及亮暗主题；参数为预览 URL 和截图目录。"""
from pathlib import Path
import json
import re
import sys
from playwright.sync_api import sync_playwright, expect

url = sys.argv[1]
out = Path(sys.argv[2])
out.mkdir(parents=True, exist_ok=True)
with sync_playwright() as p:
    browser = p.chromium.launch(channel='chrome', headless=True)
    page = browser.new_page(viewport={'width': 1800, 'height': 1100})
    errors = []
    page.on('pageerror', lambda e: errors.append(str(e)))
    page.add_init_script("""window.issueEvents = []; window.loopEvents = 0;
      window.addEventListener('vibec:new-issue', e => window.issueEvents.push(e.detail));
      window.addEventListener('vibec:open-loop', () => window.loopEvents++);""")
    page.goto(url)
    expect(page.locator('.pcard').first).to_be_visible(timeout=60000)
    expect(page.get_by_role('button', name='循环 · 待审 2 · 待验收 1', exact=True)).to_be_visible(timeout=60000)
    page.get_by_role('button', name='循环 · 待审 2 · 待验收 1', exact=True).click()
    assert page.evaluate('window.loopEvents') == 1
    project = page.request.get(url + '__vibec/view').json()
    for theme in ['light', 'dark']:
        page.evaluate("async theme => { const settings = await import('/src/settings.ts'); await settings.updateSetting('appearance.theme', theme); }", theme)
        expect(page.locator('html')).to_have_attribute('data-theme', theme)
        card = page.locator('.react-flow__node-card').filter(visible=True).first
        fn_id = card.get_attribute('data-id')
        fn = next(f for f in project['functions'] if f['id'] == fn_id)
        card.locator('.pcard').click(button='right')
        expect(page.get_by_role('menuitem', name='以此新建 issue…', exact=True)).to_be_visible()
        expect(page.get_by_role('menuitem', name=re.compile('改这个函数|在下面新增|提问'))).to_have_count(0)
        page.screenshot(path=str(out / f'canvas-card-{theme}.png'))
        page.get_by_role('menuitem', name='以此新建 issue…', exact=True).click()
        assert page.evaluate('window.issueEvents.at(-1)') == {'body': f"涉及函数：{fn['name']}（{fn['file']}:{fn['line']}）"}
        pane=page.locator('.react-flow__pane')
        rect=pane.bounding_box()
        # 查找真正的空白点，避免节点或浮层挡住鼠标。
        point=page.evaluate("""r => { for (let y=r.y+120; y<r.y+r.height-30; y+=50) for(let x=r.x+30;x<r.x+r.width-30;x+=50) {
          if(document.elementFromPoint(x,y)?.classList.contains('react-flow__pane')) return {x,y}; } }""", rect)
        assert point
        page.mouse.click(point['x'],point['y'],button='right')
        expect(page.get_by_role('menuitem', name='新建 issue…', exact=True)).to_be_visible()
        page.screenshot(path=str(out / f'canvas-blank-{theme}.png'))
        page.get_by_role('menuitem', name='新建 issue…', exact=True).click()
        assert page.evaluate('window.issueEvents.at(-1)') == {}
        card.locator('.pcard').click(button='right')
        page.get_by_role('menuitem', name='打开源码', exact=True).click()
        content=page.locator('.et-file-surface:visible .cm-content').first
        expect(content).to_be_visible(timeout=30000)
        content.click()
        page.keyboard.press('Control+Home')
        page.keyboard.press('Control+Shift+ArrowDown')
        content.click(button='right', position={'x': 20, 'y': 12})
        expect(page.get_by_role('menuitem', name='以此新建 issue…', exact=True)).to_be_visible()
        page.screenshot(path=str(out / f'editor-selection-{theme}.png'))
        page.get_by_role('menuitem', name='以此新建 issue…', exact=True).click()
        body=page.evaluate('window.issueEvents.at(-1).body')
        assert body.startswith(fn['file'] + ':1-1\n') and '\n\n```' in body
        page.get_by_title('笔记', exact=True).click()
        expect(page.get_by_role('textbox',name='工程笔记')).to_be_visible()
        expect(page.get_by_text('附加到提示词',exact=True)).to_have_count(0)
        page.screenshot(path=str(out / f'notes-{theme}.png'))
        page.get_by_title('笔记', exact=True).click()
        page.get_by_role('tab',name=re.compile('画布')).click()
    assert not errors, errors
    (out / 'browser-events.json').write_text(json.dumps(page.evaluate('({issues: window.issueEvents, openLoop: window.loopEvents})'), ensure_ascii=False, indent=2), encoding='utf-8')
    print('通过：卡片/空白/编辑器选区事件、循环摘要跳转事件、笔记旧开关移除、亮暗主题、无页面错误')
    browser.close()
