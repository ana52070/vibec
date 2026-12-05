"""在 1435 预览端口验证设置窗口与工程窗口的即时同步。"""
from pathlib import Path
from playwright.sync_api import sync_playwright, expect

base = 'http://localhost:1435'
artifacts = Path(__file__).resolve().parents[2] / 'docs' / 'settings-evidence'
artifacts.mkdir(exist_ok=True)
with sync_playwright() as p:
    browser = p.chromium.launch(channel='chrome', headless=True)
    context = browser.new_context(viewport={'width': 1440, 'height': 1000}, permissions=['clipboard-read','clipboard-write'])
    context.route('**/__vibec/write', lambda route: route.fulfill(status=200, content_type='application/json', body='123456789'))
    settings = context.new_page()
    errors = []
    settings.on('pageerror', lambda e: errors.append(str(e)))
    settings.goto(base + '/?settings=1')
    settings.set_viewport_size({'width':880,'height':620})
    expect(settings.get_by_role('heading',name='外观',exact=True)).to_be_visible()
    assert settings.locator('.set-nav').bounding_box()['width'] == 210
    settings.screenshot(path=str(artifacts / 'settings-light.png'))
    app = context.new_page()
    app.on('pageerror', lambda e: errors.append(str(e)))
    app.goto(base)
    app.wait_for_selector('.ex-explorer')
    app.wait_for_function('document.querySelectorAll("[role=treeitem]").length > 0')
    settings.get_by_label('主题',exact=True).select_option('dark')
    app.wait_for_function('document.documentElement.dataset.theme === "dark"')
    settings.get_by_label('界面字号',exact=True).fill('16')
    app.wait_for_function('getComputedStyle(document.body).fontSize === "16px"')
    settings.get_by_label('界面缩放',exact=True).fill('120')
    app.wait_for_function('document.getElementById("root").style.zoom === "1.2"')
    app.keyboard.press('Control+0')
    expect(settings.get_by_label('界面缩放',exact=True)).to_have_value('100')
    app.keyboard.press('Control+=')
    expect(settings.get_by_label('界面缩放',exact=True)).to_have_value('110')
    app.keyboard.press('Control+-')
    expect(settings.get_by_label('界面缩放',exact=True)).to_have_value('100')
    settings.screenshot(path=str(artifacts / 'settings-dark.png'))
    settings.get_by_role('button',name='编辑器',exact=True).click()
    settings.get_by_label('字号',exact=True).fill('18')
    settings.get_by_role('switch',name='自动换行',exact=True).click()
    settings.get_by_role('switch',name='显示白话说明',exact=True).click()
    settings.get_by_role('switch',name='显示 git 行标记',exact=True).click()
    settings.get_by_role('switch',name='高亮当前行',exact=True).click()
    files = app.request.get(base + '/__vibec/files').json()
    project = app.request.get(base + '/__vibec/view').json()
    rel = next(f['file'] for f in project['functions'] if f['annotation'])
    app.keyboard.press('Control+p')
    app.locator('.qo-input').fill(rel)
    expect(app.get_by_role('option').first).to_be_visible()
    app.keyboard.press('Enter')
    app.wait_for_selector('.cm-editor')
    expect(app.locator('.cm-editor')).to_have_css('font-size','18px')
    expect(app.locator('.cm-content')).to_have_class(__import__('re').compile('cm-lineWrapping'))
    assert app.locator('.ed-git-gutter').count() == 0
    assert app.locator('.ed-summary').count() == 0
    assert app.locator('.cm-activeLine').count() == 0
    app.locator('.cm-content').click()
    app.keyboard.press('Control+End')
    app.keyboard.type('// settings unsaved probe')
    before = app.locator('.cm-content').inner_text()
    settings.get_by_role('switch',name='显示 git 行标记',exact=True).click()
    settings.get_by_role('switch',name='高亮当前行',exact=True).click()
    expect(app.locator('.ed-git-gutter')).to_be_visible()
    expect(app.locator('.cm-activeLine')).to_be_visible()
    assert app.locator('.cm-content').inner_text() == before
    app.screenshot(path=str(artifacts / 'project-dark-editor.png'))
    # 撤销探针，避免自动保存测试触碰沙盒文件。
    app.locator('.cm-content').click()
    app.keyboard.press('Control+z')
    settings.get_by_role('switch',name='显示白话说明',exact=True).click()
    annotated_line = next(f['line'] for f in project['functions'] if f['file'] == rel and f['annotation'])
    app.keyboard.press('Control+p')
    app.locator('.qo-input').fill(f'{rel}:{annotated_line}')
    expect(app.get_by_role('option').first).to_be_visible()
    app.keyboard.press('Enter')
    expect(app.locator('.ed-summary').first).to_be_visible()
    # 拦截写入请求，验证自动保存触发和内容，不改动沙盒源码。
    writes = []
    def capture_write(route):
        writes.append(route.request.post_data_json)
        route.fulfill(status=200, content_type='application/json', body='123456789')
    app.route('**/__vibec/write', capture_write)
    settings.get_by_label('自动保存',exact=True).select_option('afterDelay')
    app.locator('.cm-content').click()
    app.keyboard.press('Control+End')
    app.keyboard.type('// autosave delay probe')
    app.wait_for_timeout(1400)
    assert len(writes) == 1 and writes[0]['content'].endswith('// autosave delay probe')
    settings.get_by_label('自动保存',exact=True).select_option('blur')
    app.locator('.cm-content').click()
    app.keyboard.type(' blur probe')
    app.locator('.ex-filter input').click()
    app.wait_for_timeout(300)
    assert len(writes) == 2 and ' blur probe' in writes[1]['content'], [(w['rel'],len(w['content'])) for w in writes]
    settings.get_by_label('自动保存',exact=True).select_option('off')
    settings.get_by_role('button',name='画布',exact=True).click()
    settings.get_by_label('每条泳道最多卡片数').fill('3')
    settings.get_by_label('每行泳道数').fill('3')
    settings.get_by_role('switch',name='默认展开卡片细节').click()
    app.get_by_text('画布',exact=True).first.click()
    expect(app.get_by_label('卡片显示步骤')).to_be_checked()
    app.screenshot(path=str(artifacts / 'project-dark-canvas.png'))
    settings.get_by_role('button',name='外观',exact=True).click()
    settings.get_by_label('主题',exact=True).select_option('system')
    app.emulate_media(color_scheme='light')
    app.wait_for_function('document.documentElement.dataset.theme === "light"')
    app.emulate_media(color_scheme='dark')
    app.wait_for_function('document.documentElement.dataset.theme === "dark"')
    settings.get_by_label('主题',exact=True).select_option('dark')
    settings.get_by_role('button',name='文件',exact=True).click()
    prefix = rel.split('/')[0]
    settings.get_by_label('额外排除目录').fill(prefix)
    app.wait_for_timeout(500)
    app.keyboard.press('Control+p')
    app.locator('.qo-input').fill(rel)
    app.wait_for_timeout(250)
    assert app.locator('.qo-results [role=option]').count() == 0
    app.keyboard.press('Escape')
    settings.reload()
    settings.get_by_role('button',name='文件',exact=True).click()
    expect(settings.get_by_label('额外排除目录')).to_have_value(prefix)
    settings.get_by_role('button',name='提示词',exact=True).click()
    settings.evaluate('''async () => {
      const {api} = await import('/src/api.ts');
      const original = api.saveSettings;
      window.restoreSettingsSave = () => { api.saveSettings = original; };
      api.saveSettings = async value => { await new Promise(r => setTimeout(r, 300)); return original(value); };
    }''')
    settings.get_by_label('附加要求').press_sequentially('abcdef', delay=20)
    expect(settings.get_by_label('附加要求')).to_have_value('abcdef')
    settings.wait_for_function('JSON.parse(localStorage.getItem("vibec.settings"))["prompt.extra"] === "abcdef"')
    settings.evaluate('window.restoreSettingsSave()')
    settings.get_by_label('附加要求').fill('请保留测试说明。')
    settings.get_by_role('switch',name='包含 SKILL.md 路径').click()
    app.locator('[title^="复制一段提示词给 harness"]').click()
    prompt = app.evaluate('navigator.clipboard.readText()')
    assert prompt.endswith('请保留测试说明。') and '/.vibec/SKILL.md' not in prompt
    settings.get_by_role('button',name='关于',exact=True).click()
    settings.get_by_role('button',name='恢复全部默认设置',exact=True).click()
    expect(settings.get_by_role('alertdialog')).to_be_visible()
    settings.get_by_role('button',name='取消',exact=True).click()
    app.wait_for_function('document.documentElement.dataset.theme === "dark"')
    settings.get_by_role('button',name='恢复全部默认设置',exact=True).click()
    settings.get_by_role('button',name='确认恢复',exact=True).click()
    app.wait_for_function('document.documentElement.dataset.theme === "light"')
    expect(app.locator('.cm-editor')).to_have_css('font-size','13px')
    launch = context.new_page()
    launch.goto(base + '/?launcher=1')
    with launch.expect_popup() as popup:
        launch.get_by_title('设置（Ctrl+,）').click()
    expect(popup.value.get_by_role('heading',name='外观',exact=True)).to_be_visible()
    slow = context.new_page()
    slow.goto(base)
    slow.wait_for_selector('.ex-explorer')
    slow.keyboard.press('Control+p')
    slow.locator('.qo-input').fill(rel)
    expect(slow.get_by_role('option').first).to_be_visible()
    slow.keyboard.press('Enter')
    slow.wait_for_selector('.cm-editor')
    slow.evaluate('''async rel => {
      const {api} = await import('/src/api.ts');
      const meta = await api.readFileMeta(rel);
      window.slowWrites = [];
      api.readFileMeta = async () => ({...meta});
      api.writeFile = async (_rel, content) => {
        window.slowWrites.push(content);
        await new Promise(r => setTimeout(r, 2500));
        meta.text = content;
        return meta.mtime;
      };
    }''', rel)
    settings.get_by_role('button',name='编辑器',exact=True).click()
    settings.get_by_label('自动保存',exact=True).select_option('afterDelay')
    slow.wait_for_function('JSON.parse(localStorage.getItem("vibec.settings"))["editor.autoSave"] === "afterDelay"')
    slow.locator('.cm-content').click()
    slow.keyboard.press('Control+End')
    slow.keyboard.type('// slow first')
    try:
        slow.wait_for_function('window.slowWrites.length >= 1', timeout=6000)
    except Exception:
        print(slow.evaluate('''() => ({ writes:window.slowWrites.length, settings:localStorage.getItem('vibec.settings'), toolbar:document.querySelector('.ed-toolbar')?.innerText, errors:document.querySelector('.ed-error')?.innerText, conflict:document.querySelector('.ed-conflict')?.innerText })'''))
        raise
    slow.keyboard.type(' second')
    slow.wait_for_timeout(1200)
    assert slow.evaluate('window.slowWrites.length') == 1
    slow.wait_for_function('window.slowWrites.length === 2', timeout=7000)
    assert slow.evaluate('window.slowWrites[1].endsWith(" second")')
    settings.get_by_label('自动保存',exact=True).select_option('off')
    assert not errors, errors
    print('通过：设置布局、跨窗口主题/字号/缩放、系统主题、快捷键、编辑器动态重配置保留文本、白话说明、延迟/失焦自动保存触发（拦截写入）、慢保存后补存、画布细节、目录过滤、提示词、慢设置保存逐键输入、持久化、恢复确认、启动器入口；页面异常为 0')
    browser.close()
