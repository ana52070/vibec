"""前端操作检查。python check.py [组名...]，不写就全跑（并行）。先 npm run dev。"""

import subprocess
from concurrent.futures import ThreadPoolExecutor
from mock import *
import talks


def ok(name, cond, extra=""):
    print(("  通过  " if cond else "  失败  ") + name + (f"  {extra}" if not cond else ""), flush=True)
    BAD.append(name) if not cond else None


BAD = []


def ev(p, js):
    return p.evaluate(js)


def drag(p, a, b, steps=8):
    p.mouse.move(*a)
    p.mouse.down()
    p.mouse.move(b[0], b[1], steps=steps)
    p.mouse.move(*b)
    p.mouse.up()
    p.wait_for_timeout(120)


def mid(p, sel):
    b = p.locator(sel).first.bounding_box()
    return (b["x"] + b["width"] / 2, b["y"] + b["height"] / 2)


def near(p, step):  # 放大到能操作的比例
    for _ in range(4):
        p.mouse.move(*mid(p, f'.step[data-step="{step}"]'))
        p.mouse.wheel(0, -300)
        p.wait_for_timeout(30)


title = lambda p: p.inner_text("#bar .what")
calls = lambda p, n: ev(p, f"window.__log.filter(x => x[0] === '{n}').map(x => x[1])")
nav = lambda p, t: (p.click(f'#side .item:has-text("{t}")'), p.wait_for_timeout(250))


def edit(pw):
    b, p, e = start(pw)
    near(p, "r2")
    p.dblclick('.step[data-step="r2"]')
    p.keyboard.type("拼成一片")
    p.keyboard.press("Enter")
    ok("双击改字", "1 处改动" in title(p), title(p))
    ok("改动存成草稿", ev(p, "JSON.parse(localStorage['vibec:draft:D:/demo/greenhouse']).n") == 1)
    p.click('.step[data-step="r2"]')
    p.wait_for_timeout(200)
    p.click('#view .dock button:has-text("下面加一步")')
    p.keyboard.type("记个数")
    p.keyboard.press("Enter")
    ok("工具坞加一步", "2 处改动" in title(p), title(p))
    p.keyboard.press("Escape")
    p.keyboard.press("Control+z")
    p.keyboard.press("Control+z")
    p.wait_for_timeout(100)
    ok("撤销", "1 处改动" in title(p), title(p))
    p.keyboard.press("Control+y")
    p.keyboard.press("Control+y")
    ok("重做", "2 处改动" in title(p), title(p))
    v = p.locator("#view").bounding_box()
    s = mid(p, "#view .dock [data-new=fn]")
    drag(p, s, (v["x"] + 60, v["y"] + v["height"] - 120))
    p.keyboard.type("newThing()")
    p.keyboard.press("Enter")
    ok("拖出新函数", "3 处改动" in title(p), title(p))
    p.reload()
    p.wait_for_selector("body.ready")
    p.wait_for_timeout(400)
    ok("重开后接着画", "3 处改动" in title(p) and p.locator('.fn h2:has-text("newThing()")').count() == 1, title(p))
    ev(p, "() => { window.__d.graph.functions[0].steps[0].t = '换了一句'; window.__bump('canvas'); }")
    p.wait_for_timeout(2500)
    ok("代码变了不丢草稿", "画在旧画布上" in p.inner_text("#notice") and "3 处改动" in title(p), p.inner_text("#notice"))
    p.click("text=丢掉改动，换成新画布")
    p.wait_for_timeout(200)
    ok("换成新画布", "处改动" not in title(p) and p.locator('.step:has-text("换了一句")').count() == 1, title(p))
    f = '.fn[data-fn="readLoop"] h2'
    p.click("#view .zoom button")
    p.wait_for_timeout(100)
    a = mid(p, f)
    drag(p, a, (a[0] + 90, a[1] + 40))
    ok("挪框不算改动", "处改动" not in title(p))
    at = ev(p, "document.querySelector('[data-fn=readLoop]').style.left")
    ev(p, "() => { window.__d.graph.functions[0].steps[0].t = '又换了'; window.__bump('canvas'); }")
    p.wait_for_timeout(2500)
    ok("画布更新后保留我摆的位置", ev(p, "document.querySelector('[data-fn=readLoop]').style.left") == at)
    ev(
        p,
        "() => { const s = window.__d.graph.functions[0].steps[0]; s.bad = true; delete s.line; window.__d.problems = [{func:'main',step:s.id,text:'找不到'}]; window.__bump('canvas'); }",
    )
    p.wait_for_timeout(2500)
    ok("对不上的步骤标出来", p.locator(".step.lost").count() == 1 and "1 处和代码对不上" in p.inner_text("#notice"))
    return b, e


tab = lambda p, t: (p.click(f'.tabs button:has-text("{t}")'), p.wait_for_timeout(300))
seg = lambda p, t: (p.click(f'#seg button:has-text("{t}")'), p.wait_for_timeout(300))
rail = lambda p, t: (p.click(f'#rail [title="{t}"]'), p.wait_for_timeout(200))
PR = "入队前先清空旧任务"


def code(pw):
    b, p, e = start(pw)
    near(p, "u3")
    p.click('.step[data-step="u3"]')
    p.wait_for_timeout(300)
    ok("点步骤跳到源码", p.locator(".cm-here").count() == 1 and "table_.readings[i]" in p.inner_text(".cm-here"))
    p.click(".cm-here")
    p.keyboard.press("End")
    p.keyboard.type(" // x")
    p.wait_for_timeout(100)
    ok("改了能保存", p.locator('#ehead button.main:has-text("保存")').count() == 1)
    p.keyboard.press("Control+s")
    p.wait_for_timeout(300)
    ok("Ctrl+S 保存", len(calls(p, "save")) == 1 and "// x" in calls(p, "save")[0]["text"])
    ln = p.locator(".cm-step").first
    ln.click()
    p.wait_for_timeout(300)
    ok("点源码竖线回到画布", p.locator(".step.sel").count() == 1)
    p.click(".cm-here")
    p.keyboard.type("y")
    ev(p, "() => { window.__conflict = true }")
    p.keyboard.press("Control+s")
    p.wait_for_selector("dialog")
    ok("外部改过会问", "外面被改过" in p.inner_text("dialog"))
    p.click("text=先留着我的")
    p.wait_for_timeout(150)
    ok("留着我的内容", p.locator('#ehead button.main:has-text("保存")').count() == 1)
    p.keyboard.press("Control+p")
    p.keyboard.type("greenhouse.yaml")
    p.keyboard.press("Enter")
    p.wait_for_timeout(300)
    ok(
        "Ctrl+P 打开文件",
        "greenhouse.yaml" in p.inner_text(".tab.on")
        and p.locator("#page #editor").count() == 1
        and p.locator('#seg .on:has-text("文件")').count() == 1,
    )
    p.keyboard.press("Alt+ArrowLeft")
    p.wait_for_timeout(300)
    near(p, "u3")
    p.click('.step[data-step="u3"]')
    p.wait_for_timeout(300)
    ok("后退回画布，没保存的内容还在", p.locator('#ehead button.main:has-text("保存")').count() == 1)
    p.click('#ehead [title="打开整个文件"]')
    p.wait_for_timeout(300)
    ok(
        "整个文件里也是没保存的状态",
        p.locator('#tabs button.main:has-text("保存")').count() == 1
        and p.locator(".tab.on.dirty:not(.soft)").count() == 1
        and "画布上的函数" in p.inner_text("#panel"),
    )
    p.click("#panel .pair .ib >> nth=0")
    p.wait_for_timeout(400)
    ok("从文件回到画布上的函数", p.locator(".fn.sel").count() == 1 and p.locator("#panel #editor").count() == 1)
    p.click('#right [title^="右侧面板"]')
    shut = lambda: ev(p, "document.querySelector('#aside').offsetWidth") == 54
    ok("收起右侧面板，图标条还在", shut() and p.locator("#rail").is_visible())
    p.click(".fn.sel .step >> nth=0")
    p.wait_for_timeout(700)
    ok("收着时点画布，右栏自动展开看源码", not shut() and p.locator(".cm-here").count() == 1)
    p.click('#right [title^="右侧面板"]')
    p.wait_for_timeout(300)
    rail(p, "源码")
    ok("点图标展开，看到刚点的那步", not shut() and p.locator(".cm-here").count() == 1)
    rail(p, "概览")
    ok("点别的图标是切换", not shut() and p.locator('#rail .on[title="概览"]').count() == 1)
    rail(p, "概览")
    ok("再点一次缩回去", shut() and p.locator("#rail .on").count() == 0)
    p.reload()
    p.wait_for_selector("body.ready")
    ok("重开还是收着", shut())
    p.keyboard.press("Control+n")
    p.wait_for_timeout(200)
    ok("写需求时自动展开", not shut() and p.locator(".form textarea").is_visible())
    return b, e


def views(pw):
    b, p, e = start(pw)
    seg(p, "Git")
    ok(
        "Git 树画出来",
        p.locator(".gtree .row").count() == 31 and p.locator(".lanes path").count() >= 30,
        str(p.locator(".gtree .row").count()),
    )
    ok("PR 是树上的方块", p.locator(".lanes rect").count() == 3 and p.locator(".lanes rect.wait").count() == 1)
    ok("主干在最左边一直连着", ev(p, "[...document.querySelectorAll('.lanes path.t0')].every(x => x.getAttribute('d').startsWith('M14 '))"))
    p.click('.gtree .row:has-text("合入需求 #1")')
    p.wait_for_timeout(300)
    ok("点提交看详情", "合入需求 #1" in p.inner_text("#panel") and "logger.cpp" in p.inner_text("#panel"))
    p.click('#panel .fl:has-text("logger.cpp")')
    p.wait_for_timeout(300)
    ok("提交里的文件差异", p.locator("#panel .plus").count() == 6)
    p.click(".ref.pr.review")
    p.wait_for_selector(".verdict ul")
    ok("从树上点进 PR，仍在 Git 视角", "PR 2" in title(p) and p.locator('#seg .on:has-text("Git")').count() == 1)
    p.click('#left [title^="后退"]')
    p.wait_for_timeout(300)
    ok("后退回到树", p.locator(".gtree").is_visible())
    p.click('#left [title^="前进"]')
    p.wait_for_timeout(300)
    ok("前进回到 PR", "PR 2" in title(p))
    seg(p, "画布")
    nav(p, PR)
    seg(p, "Git")
    seg(p, "画布")
    ok("切回画布还是刚才的 PR", "PR 2" in title(p) and p.locator('#seg .on:has-text("画布")').count() == 1)
    seg(p, "Git")
    ev(
        p,
        "() => { window.__d.nodes.unshift({...window.__d.nodes[2], hash: 'f'.repeat(40), parents: [window.__d.nodes[2].hash], title: '刚长出来的', refs: []}); window.__bump('refs'); }",
    )
    seg(p, "画布")
    seg(p, "Git")
    nav(p, "整棵树")
    p.wait_for_timeout(2300)
    ok("新提交自动长出来", p.locator('.gtree .row:has-text("刚长出来的")').count() == 1)
    seg(p, "画布")
    p.click("#seg .on")
    ok("画布下拉能选图", p.locator('#menu button:has-text("%s")' % PR).count() == 1)
    p.click('#menu button:has-text("%s")' % PR)
    p.wait_for_timeout(500)
    ok("直接到画布改动", p.locator('.tabs .on:has-text("画布改动")').count() == 1 and p.locator(".step.k-new").count() == 1)
    p.keyboard.press("Control+b")
    ok("收起左栏，视角切换搬到顶上", p.locator("#nav").is_hidden() and p.locator("#seg2").is_visible())
    p.keyboard.press("Control+1")
    p.wait_for_timeout(200)
    ok("Ctrl+1 切到 Git", p.locator(".gtree").is_visible())
    p.keyboard.press("Control+b")
    ok("左栏回来", p.locator("#nav #seg").is_visible())
    seg(p, "画布")
    nav(p, "现在的代码")
    rail(p, "函数、线程和共享变量")
    ok("目录按线程分组", "传感器线程" in p.inner_text("#panel") and "处用到" in p.inner_text("#panel"))
    p.click('#panel .ln:has-text("photoWorker")')
    p.wait_for_timeout(300)
    ok("点目录画布过去，面板不换", p.locator(".fn.sel").count() == 1 and p.locator('#rail .on[title^="函数"]').count() == 1)
    p.click('[title="换成黑框"]')
    p.reload()
    p.wait_for_selector("body.ready")
    ok("配色记得住", ev(p, "document.body.dataset.theme") == "dark")
    return b, e


def review(pw):
    b, p, e = start(pw)
    nav(p, PR)
    p.wait_for_selector(".verdict ul")
    ok("先看对话", "改了什么" in p.inner_text("#page") and "还有 4 处没看" in p.inner_text(".verdict"), p.inner_text(".verdict"))
    ok("图没变和画布外都标出来", "图没变" in p.inner_text(".verdict") and "画布外改了 1 个文件" in p.inner_text(".verdict"))
    tab(p, "画布改动")
    n = lambda k: p.locator(f"#view .step.k-{k}").count()
    ok(
        "新加、改过、删掉、挪动都在一张图上",
        [n(k) for k in ("new", "chg", "gone", "move")] == [1, 1, 1, 1],
        str([n(k) for k in ("new", "chg", "gone", "move")]),
    )
    ok("改过的带着原来的字", "旧写法" in p.inner_text("#view .step.k-chg .was"))
    ok("删掉的放在原来的位置", ev(p, "document.querySelector('.step.k-gone').closest('.fn').dataset.fn") == FN["id"])
    ok("审查时不能改画布", p.locator(".port").count() == 0 and p.locator("[data-new]").count() == 0)
    p.keyboard.press("Enter")
    p.wait_for_timeout(350)
    ok(
        "看过了走到下一处",
        p.locator("#view .step .badge.seen").count() == 1
        and calls(p, "seen")[0]["func"] == "step:" + CHG
        and "启动传感器" in p.inner_text(".dock"),
        p.inner_text(".dock"),
    )
    p.click('#view [title="看全图"]')
    p.wait_for_timeout(500)
    p.click("#view .step.k-gone")
    p.wait_for_timeout(300)
    ok("点删掉的那步也能看", "打印一行调试日志" in p.inner_text(".dock") and "enqueuePhoto" in p.inner_text("#panel h2"))
    p.click("#view .step.k-new")
    p.wait_for_timeout(300)
    ok("差异里标出对应行", p.locator("#panel .src .on").count() == 1 and p.locator("#panel .src .plus").count() == 1)
    r = ev(
        p,
        "(() => { const s = document.querySelector('.step.sel').getBoundingClientRect(), v = document.querySelector('#view').getBoundingClientRect(); return s.left >= v.left && s.right <= v.right })()",
    )
    ok("画布上看得见", r)
    p.click('.modes [title="左右对照"]')
    p.wait_for_timeout(400)
    ok(
        "左右两张图",
        p.locator("#view2 .step.k-gone").count() == 1
        and p.locator("#view .step.k-gone").count() == 0
        and p.locator("#view .step.k-new").count() == 1
        and p.locator("#view2 .step.k-new").count() == 0,
    )
    v = p.locator("#view2").bounding_box()
    p.mouse.move(v["x"] + 100, v["y"] + 200)
    p.mouse.wheel(0, 200)
    p.wait_for_timeout(150)
    ok(
        "两边一起动",
        ev(p, "document.querySelector('#view .world').style.transform === document.querySelector('#view2 .world').style.transform"),
    )
    p.click('.modes [title="叠在一起"]')
    p.wait_for_timeout(300)
    p.click("#view .step.k-new")
    p.wait_for_timeout(300)
    lab = p.inner_text(".talk label")
    p.fill(".talk textarea", "这里要不要打日志")
    p.keyboard.press("Control+Enter")
    p.wait_for_timeout(200)
    c = calls(p, "comment")[0]
    ok("意见挂在点的那一步上", c["step"] == new_id and c["label"] in lab, str(c))
    p.fill(".talk textarea", "半句话")
    ev(p, "() => window.__bump('issues')")
    p.wait_for_timeout(2400)
    ok("后台刷新不清掉正在写的字", p.input_value(".talk textarea") == "半句话")
    tab(p, "代码改动")
    ok(
        "代码改动按文件列出来",
        p.locator(".fcard").count() == 2 and p.locator(".fcard .plus").count() == 9 and p.locator('.fcard:has-text("画布外")').count() == 1,
    )
    p.click(".fcard[data-file*=logger] input")
    p.wait_for_timeout(200)
    ok(
        "勾上看过了就收起来",
        p.locator(".fcard[data-file*=logger] .fbody").is_hidden() and calls(p, "seen")[-1]["func"] == "file:src/common/logger.cpp",
    )
    p.reload()
    p.wait_for_selector(".fcard")
    ok("重开回到这一页", "PR 2" in title(p))
    tab(p, "对话")
    p.wait_for_selector(".verdict ul")
    p.fill("#say", "这里要不要打日志")
    p.click("text=写下意见")
    p.wait_for_timeout(300)
    ok(
        "意见列在对话里，打回点亮",
        "这里要不要打日志" in p.inner_text("#page") and p.locator('.verdict button.main:has-text("打回 1 条意见")').count() == 1,
    )
    p.click('.verdict button:has-text("打回")')
    p.wait_for_timeout(400)
    ok("打回后复制修改提示词", ev(p, "navigator.clipboard.readText()") == "PROMPT fix 3" and p.locator("#side .node.changes").count() == 1)
    ok("时间线上多一条打回", "你打回了，1 条意见" in p.inner_text("#page") and "等 AI 改" in p.inner_text(".meta"))
    return b, e


def merge(pw):
    d = payload()
    d["issues"][0]["prs"][2] = {**pr(3, "review", "日志里写明丢了几份"), "head": "h" * 40}
    b, p, e = start(pw, d)
    nav(p, PR)
    p.wait_for_selector(".verdict ul")
    tab(p, "画布改动")
    for _ in range(7):
        p.keyboard.press("Enter")
        p.wait_for_timeout(200)
    ok("看完引到合入", "都看过了，去合入" in p.inner_text(".dock"), p.inner_text(".dock"))
    p.click(".dock .go")
    p.wait_for_timeout(300)
    ok("合入点亮", p.locator('.verdict button.good:has-text("合入")').count() == 1 and "都看过了" in p.inner_text(".verdict"))
    p.click('.verdict button:has-text("合入")')
    p.wait_for_timeout(400)
    m = calls(p, "merge")[0]
    ok("合入带上正在看的版本", m["head"] == hx(1) and m["n"] == 2)
    ok("时间线上写着合入", "你把它合入了" in p.inner_text("#page") and "已合入" in p.inner_text(".meta"))
    p.click("text=看下一个 PR")
    p.wait_for_selector(".verdict ul")
    ok("接着看下一个", "PR 3" in title(p))
    p.click('.verdict button:has-text("合入")')
    p.wait_for_timeout(300)
    p.click('.verdict button.main:has-text("去验收")')
    p.wait_for_timeout(300)
    ok("都合完要先验收", "自己实际跑一遍" in p.inner_text("#page") and p.locator('button:has-text("合进 main")').count() == 0)
    p.click('.ubar button:has-text("跳过")')
    p.fill("dialog textarea", "设备不在手边")
    p.click("dialog button.main")
    p.wait_for_timeout(400)
    p.click('button:has-text("合进 main")')
    p.wait_for_timeout(500)
    ok("需求收进结束的", len(calls(p, "finish")) == 1 and "结束的 2" in p.inner_text("#side"))
    ev(
        p,
        "() => { const i = window.__d.issues.find(i => i.id === 2); i.prs.push({...structuredClone(window.__d.issues.find(i => i.id === 3).prs[1]), n: 1, status: 'review', seen: []}); window.__bump('issues'); }",
    )
    p.wait_for_timeout(2400)
    ok("新 PR 交来会提示", "需求 #2 交来 PR 1" in p.inner_text("#toasts"))
    p.click('.toast button:has-text("去看")')
    p.wait_for_timeout(500)
    ok("从提示直接去看", "#2 PR 1" in title(p), title(p))
    nav(p, "温度偶尔跳变")
    p.click("text=关掉需求")
    p.wait_for_timeout(300)
    ok("关掉需求", "已关掉" in p.inner_text(".meta"))
    p.click("text=重新打开")
    p.wait_for_timeout(300)
    ok("重新打开", "进行中" in p.inner_text(".meta"))
    d = payload()
    d["issues"][0]["prs"][0]["status"] = "changes"
    b2, p, e2 = start(pw, d)
    p.click("#side .issue .ib")
    p.wait_for_timeout(300)
    nav(p, PR)
    p.wait_for_selector(".verdict ul")
    ok(
        "前面的没合，后面的合不了",
        p.locator('.verdict button:has-text("合入")').last.is_disabled() and "先处理 PR 1" in p.inner_text(".verdict"),
    )
    b2.close()
    return b, e + e2


def compose(pw):
    b, p, e = start(pw)
    p.keyboard.press("Control+n")
    p.wait_for_timeout(200)
    p.click("text=建需求，复制提示词")
    p.wait_for_timeout(100)
    ok("什么都没说不能建", len(calls(p, "create")) == 0 and "写几句说明" in p.inner_text("#toasts"))
    ok("没有标题框，名字由 AI 起", p.locator(".form input").count() == 0 and "AI" in p.inner_text(".form>.dim"))
    p.fill(".form textarea", "超过 3 米就报警。这边听不见，要响一点")
    near(p, "r2")
    p.dblclick('.step[data-step="r2"]')
    p.keyboard.type("改一下")
    p.keyboard.press("Enter")
    p.wait_for_timeout(200)
    ok("边写边画，文字不丢", p.input_value(".form textarea").startswith("超过 3 米就报警") and "共 1 处" in p.inner_text("#drawn"))
    p.reload()
    p.wait_for_selector("body.ready")
    p.wait_for_timeout(300)
    p.click('#bar button:has-text("变成需求")')
    p.wait_for_timeout(200)
    ok("被打断后草稿还在", "响一点" in p.input_value(".form textarea"))
    p.click("text=建需求，复制提示词")
    p.wait_for_timeout(400)
    c = calls(p, "create")[0]
    ok("需求带上文字和画的改动", "超过 3 米" in c["body"] and "改一下" in c["body"] and "cd36dab" in c["body"], c["body"])
    ok(
        "先拿第一句话顶着名字",
        c["title"] == "超过 3 米就报警" and c["unnamed"] and "待起名" in p.inner_text(".meta") and p.locator("#side .t.temp").count() == 1,
        c["title"],
    )
    ok("画的图一起存进需求", c["drawing"] and len(c["drawing"]["doc"]["fns"]) == 12)
    ok("提示词进了剪贴板", ev(p, "navigator.clipboard.readText()") == "PROMPT issue 4")
    p.click("text=看我当时画的图")
    p.wait_for_timeout(300)
    ok("能看回我画的样子", p.locator("#view .step.edited").count() == 1)
    nav(p, "现在的代码")
    ok("画布回到代码的样子", "处改动" not in title(p) and p.locator("#view .step.edited").count() == 0)
    ev(
        p,
        "() => { const i = window.__d.issues.find(i => i.id === 4); i.prs.push({...structuredClone(window.__d.issues.find(i => i.id === 3).prs[1]), n: 1, status: 'review', seen: []}); window.__bump('issues'); }",
    )
    p.wait_for_timeout(2400)
    p.click('.toast button:has-text("去看")')
    p.wait_for_timeout(500)
    tab(p, "画布改动")
    p.click('.modes [title="我画的 / AI 做的"]')
    p.wait_for_timeout(400)
    ok(
        "我画的和 AI 做的并排",
        p.locator("#view2 .step.edited").count() == 1
        and p.locator("#view .step.k-new").count() == 1
        and ev(p, "document.querySelector('#view2').dataset.cap") == "我画的",
    )
    p.screenshot(path=str(HERE / "shots" / "light_16我画的和AI做的.png"))
    return b, e


def commit(pw):
    b, p, e = start(pw)
    seg(p, "文件")
    ok("文件树不露内部文件", ".vibec" not in p.inner_text("#side .tree"))
    seg(p, "Git")
    p.click("#lead")
    p.wait_for_timeout(250)
    ok("默认看第一个文件", p.locator("#page .plus").count() == 3)
    p.click('.pick:has-text("greenhouse.yaml") input')
    p.fill(".commit input", "调阈值")
    p.click("text=提交 2 个文件")
    p.keyboard.press("Control+,")
    p.wait_for_timeout(400)
    ok("提交完自动跳页，不会关掉刚打开的设置", p.locator(".setpage").count() == 1)
    p.keyboard.press("Escape")
    p.wait_for_timeout(300)
    c = calls(p, "commit")[0]
    ok("只提交选中的", c["paths"] == ["src/control/climate.cpp", ".vibec/canvas.json"] and c["message"] == "调阈值", str(c))
    ok("提交后回到树", p.locator(".gtree").is_visible())
    b2, p, e2 = start(pw, recent=False)
    p.wait_for_timeout(2300)
    ok("没有项目时是欢迎页", "打开一个项目" in p.inner_text("#page"))
    ev(p, "() => localStorage.setItem('vibec:recent', JSON.stringify([{root: 'D:/demo/x', name: 'x'}]))")
    n = len(calls(p, "stamp"))
    ok("没有项目时不去问后台", n == 0)
    b2.close()
    return b, e + e2


def size(pw):
    b, p, e = start(pw, size=(1080, 640))

    def fits(name):
        r = ev(
            p,
            "[...document.querySelectorAll('#bar button,#tabs button,#panel button,.view .dock,#rail button')].filter(n => n.offsetParent && getComputedStyle(n).visibility === 'visible' && !n.closest('.body,.src')).filter(n => { const a = n.getBoundingClientRect(); return a.left < 0 || a.right > innerWidth || a.bottom > innerHeight || a.width < 20 }).map(n => n.textContent || n.title)",
        )
        over = ev(
            p,
            "[...document.querySelectorAll('#bar .do,#tabs,.view .dock,#side .item,#panel>header')].filter(n => n.offsetParent && n.scrollWidth > n.clientWidth + 1).map(n => n.className + n.id)",
        )
        ok(f"小窗口：{name}", not r and not over, f"{r} {over}")

    fits("画布")
    nav(p, "叶片分析只看最新的照片")
    fits("需求")
    nav(p, PR)
    p.wait_for_selector(".verdict ul")
    fits("对话")
    tab(p, "画布改动")
    fits("画布改动")
    p.click('.modes [title="左右对照"]')
    p.wait_for_timeout(200)
    fits("左右对照")
    tab(p, "代码改动")
    fits("代码改动")
    seg(p, "Git")
    fits("树")
    p.click("#lead")
    p.wait_for_timeout(250)
    fits("提交")
    seg(p, "文件")
    fits("空文件页")
    p.click('.file:has-text("CMakeLists")')
    p.wait_for_timeout(200)
    fits("文件")
    p.keyboard.press("Control+n")
    p.wait_for_timeout(200)
    fits("新需求")
    return b, e


def side(pw):
    b, p, e = start(pw)
    lead = lambda: p.inner_text("#lead")
    S = lambda: p.inner_text("#side")
    ok("画布的左栏", "新需求" in lead() and all(x in S() for x in ("现在的代码", "需求", "线程")) and S().index("需求") < S().index("线程"))
    ok("画布上不再压着线程表", p.locator(".legend").count() == 0)
    th = lambda t: (p.click(f'.th[data-name*="{t}"] > .item'), p.wait_for_timeout(350))
    inside = "(q => { const v = document.querySelector('#view').getBoundingClientRect(); return [...document.querySelectorAll(q)].every(n => { const r = n.getBoundingClientRect(); return r.left >= v.left - 1 && r.right <= v.right + 1 && r.top >= v.top - 1 && r.bottom <= v.bottom + 1 }) })"
    th("照片")
    ok(
        "点线程：只亮它的函数，画布移过去",
        p.locator("#view .fn.hot").count() == 1
        and p.locator("#view .fn.dim").count() == 11
        and ev(p, inside + "('.fn.hot')")
        and p.locator('.fn.hot[data-fn="photoWorker"]').count() == 1,
    )
    ok("左栏列出它的函数", p.locator(".th.on .wrap .item").count() == 1 and p.locator(".th.on .wrap .item").is_visible())
    th("主线程")
    ok("换一个线程", p.locator("#view .fn.hot").count() == 10 and p.locator(".th.on").count() == 1)
    p.click('.th.on .wrap .item:has-text("decide")')
    p.wait_for_timeout(350)
    ok("点函数定位到它", p.locator('.fn.sel[data-fn="decide"]').count() == 1)
    p.keyboard.press("Control+b")
    p.wait_for_timeout(100)
    ok("左栏收着时画布角上说明只看谁", "主线程" in p.inner_text("#only"))
    p.click("#only button")
    p.wait_for_timeout(350)
    ok("从那里能取消", p.locator(".fn.dim").count() == 0 and p.locator("#only").count() == 0 and ev(p, inside + "('#view .fn')"))
    p.keyboard.press("Control+b")
    th("主线程")
    th("主线程")
    ok("再点一次取消，回到全图", p.locator(".fn.dim").count() == 0 and p.locator(".th.on").count() == 0 and ev(p, inside + "('#view .fn')"))
    rail(p, "概览")
    ok(
        "收起右栏后全图重新居中",
        ev(
            p,
            "(() => { const v = document.querySelector('#view').getBoundingClientRect(), x = [...document.querySelectorAll('#view .fn')].map(n => n.getBoundingClientRect()); return Math.abs((Math.min(...x.map(r => r.left)) + Math.max(...x.map(r => r.right))) / 2 - (v.left + v.right) / 2) < 4 })()",
        ),
    )
    rail(p, "概览")
    nav(p, PR)
    p.wait_for_selector(".verdict ul")
    ok("看对话时没有线程表", p.locator(".th").count() == 0)
    tab(p, "画布改动")
    p.click('.modes [title="左右对照"]')
    p.wait_for_timeout(300)
    th("传感器")
    ok("PR 的画布也能只看线程，左右一起", p.locator("#view .fn.hot").count() == 1 and p.locator("#view2 .fn.hot").count() == 1)
    th("传感器")
    ok("左右一起取消", p.locator(".fn.dim").count() == 0)
    p.click('#side .ghead:has-text("需求")')
    p.wait_for_timeout(100)
    ok("分组能折叠", p.locator(".chain").first.is_hidden())
    p.click('#side .ghead:has-text("需求")')
    seg(p, "Git")
    ok(
        "Git 的左栏",
        "提交改动" in lead()
        and "2" in lead()
        and all(x in S() for x in ("整棵树", "分支", "try-filter", "PR"))
        and "线程" not in S()
        and "vibec/" not in S(),
        lead() + S(),
    )
    p.click('#side .item:has-text("%s")' % PR)
    p.wait_for_selector(".verdict ul")
    ok("从 Git 左栏进 PR", p.locator('#seg .on:has-text("Git")').count() == 1)
    seg(p, "文件")
    ok("文件的左栏", "查找文件" in lead() and p.locator(".explorer .ficon").count() > 8)
    p.click("#lead")
    ok("查找文件", p.locator("#search input").is_visible())
    return b, e


def tabs(pw):
    b, p, e = start(pw)
    seg(p, "文件")
    T = lambda: [x.split("\n")[0] for x in p.locator(".tab").all_inner_texts()]
    f = lambda t: p.click(f'.file:has-text("{t}")')
    w = lambda: p.wait_for_timeout(250)
    ok("没开文件时教怎么用", "双击" in p.inner_text(".idle"))
    p.click('.dir[title="config"]')
    w()
    ok("改过的文件有标记", p.locator('.file.g-mod:has-text("greenhouse.yaml") em').inner_text() == "M")
    f("greenhouse.yaml")
    w()
    f("relay.json")
    w()
    ok("单击是预览，下一个顶替它", T() == ["relay.json"] and p.locator(".tab.soft").count() == 1, str(T()))
    p.wait_for_timeout(500)
    p.dblclick('.file:has-text("relay.json")')
    w()
    ok("双击固定", p.locator(".tab.soft").count() == 0)
    f("README")
    w()
    f("CMakeLists")
    w()
    ok("固定的留着", T() == ["relay.json", "CMakeLists.txt"], str(T()))
    p.click(".cm-content")
    p.keyboard.type("hi")
    w()
    ok(
        "一改就固定，标出没保存",
        p.locator(".tab.on.dirty:not(.soft)").count() == 1 and p.locator('#tabs button.main:has-text("保存")').count() == 1,
    )
    f("README")
    w()
    ok("三个标签", T() == ["relay.json", "CMakeLists.txt", "README.md"], str(T()))
    p.keyboard.press("Control+Tab")
    w()
    ok("Ctrl+Tab 切换", "relay.json" in p.inner_text(".tab.on"))
    p.click('.tab:has-text("CMakeLists")')
    w()
    ok("切回来没保存的字还在", "hi" in p.inner_text(".cm-content"))
    p.keyboard.press("Control+w")
    p.wait_for_selector("dialog")
    ok("关没保存的会问", "没保存" in p.inner_text("dialog"))
    p.click('dialog button:has-text("取消")')
    w()
    ok("取消就不关", len(T()) == 3)
    p.keyboard.press("Control+w")
    p.click('dialog button:has-text("保存并关闭")')
    w()
    ok("保存并关闭", T() == ["relay.json", "README.md"] and "hi" in calls(p, "save")[0]["text"], str(T()))
    a, c = mid(p, '.tab:has-text("README")'), mid(p, '.tab:has-text("relay.json")')
    drag(p, a, (c[0] - 40, c[1]))
    ok("拖动换位置", T() == ["README.md", "relay.json"], str(T()))
    p.reload()
    p.wait_for_selector(".tab")
    w()
    ok("重开后标签还在", T() == ["README.md", "relay.json"], str(T()))
    p.click('.dir[title="docs"]')
    w()
    f("布局.png")
    w()
    ok("图片能直接看", "160 × 100" in p.inner_text(".picture"))
    p.click('.dir[title="data"]')
    w()
    f("points.bin")
    w()
    ok("看不了的文件说清楚", "不是文本文件" in p.inner_text(".idle"))
    p.click(".tab.on .x")
    w()
    ok("× 关闭，跳到旁边的", len(T()) == 2 and p.locator(".tab.on").count() == 1)
    p.click('.dir[title="src"]')
    w()
    p.click('.dir[title="src/control"]')
    w()
    f("climate.cpp")
    w()
    p.click(".crumbs .now button")
    p.click('#menu button:has-text("decide")')
    w()
    ok("从路径栏跳到函数", "decide" in p.inner_text(".cm-here") and "decide" in p.inner_text(".crumbs"))
    p.click('.tools button:has-text("在画布上看"), #tabs button:has-text("在画布上看")')
    p.wait_for_timeout(300)
    ok("去画布上看这个函数", p.locator('.fn.sel[data-fn="decide"]').count() == 1)
    seg(p, "文件")
    ok("回到文件还是刚才那个", "climate" in p.inner_text(".tab.on"))
    p.click(".tab.on", button="right")
    p.click('#menu button:has-text("全部关闭")')
    w()
    ok("右键全部关闭", p.locator(".tab").count() == 0 and p.locator(".idle").is_visible())
    return b, e


def motion(pw):  # 动画要真的在动、按时停、不挡操作
    b, p, e = start(pw, motion=True)
    p.wait_for_timeout(400)

    def watch(do, read, ms=420):
        return p.evaluate(
            "([d, r, ms]) => new Promise(ok => { const get = () => new Function('return ' + r)(), out = [get()], t = performance.now(); new Function(d)(); (function f() { out.push(get()); performance.now() - t < ms ? requestAnimationFrame(f) : ok(out) })() })",
            [do, read, ms],
        )

    def moves(name, do, read):
        o = watch(do, read)
        lo, hi = sorted((o[0], o[-1]))
        between = {round(x, 1) for x in o if lo + 1 < x < hi - 1}
        ok(name, hi - lo > 1 and len(between) >= 3, f"{o[0]} → {o[-1]}，中间 {len(between)} 个")

    W = lambda s: f"document.querySelector('{s}').getBoundingClientRect().width"
    seat = "document.querySelector('#seg .thumb').getBoundingClientRect().left"
    moves("右栏收起", "document.querySelector('#rail .on').click()", W("#aside"))
    moves("右栏展开", "document.querySelector('#rail button').click()", W("#aside"))
    moves("左栏收起", "document.querySelector('#left button').click()", W("#nav"))
    moves("左栏展开", "document.querySelector('#left button').click()", W("#nav"))
    [(ev(p, f"document.querySelectorAll('#seg button')[{k}].click()"), p.wait_for_timeout(600)) for k in (0, 1)]
    moves("视角切换，底色滑过去", "document.querySelectorAll('#seg button')[0].click()", seat)
    o = watch("document.querySelectorAll('#seg button')[2].click()", "+getComputedStyle(document.querySelector('#page')).opacity")
    ok("切过来的内容淡入", min(o) < 0.6 and o[-1] == 1, str(o[:4]))
    moves(
        "文件夹展开",
        "document.querySelector('.dir[title=src]').click()",
        "document.querySelector('.dir[title=src]').nextElementSibling.getBoundingClientRect().height",
    )
    ok("动画都停了", ev(p, "document.getAnimations().filter(a => a.playState === 'running').length") == 0)
    ok(
        "动画期间也能点",
        watch(
            "document.querySelectorAll('#seg button')[1].click(); document.querySelectorAll('#seg button')[0].click()",
            "document.querySelector('#seg .on').textContent.length",
            60,
        )[-1]
        == 3
        and p.locator(".gtree").is_visible(),
    )
    p.wait_for_timeout(500)
    p.keyboard.press("Control+`")
    p.wait_for_selector(".xterm-helper-textarea", state="attached")
    p.wait_for_timeout(700)
    p.keyboard.type("dir")
    p.wait_for_timeout(200)
    ok("终端滑开以后马上能打字", got(p) == "dir", str(got(p)))
    p.keyboard.press("Control+`")
    p.wait_for_timeout(400)
    p.keyboard.press("Control+`")
    p.wait_for_timeout(400)
    p.keyboard.type("x")
    p.wait_for_timeout(200)
    ok("收起再打开也能接着打", got(p) == "dirx", str(got(p)))
    b.close()
    # AI 视角
    b, p, e2 = start(pw, init=talks.INIT, motion=True)
    p.keyboard.press("Control+4")
    p.wait_for_timeout(500)
    top = lambda i: f"document.querySelector('.convo[data-id={i}]').getBoundingClientRect().top"
    tall = lambda q: f"(document.querySelector('{q}')?.getBoundingClientRect().height || 0)"
    push = lambda x: f"window.__agent('t1', {json.dumps(x)})"
    # 全新的浏览器第一次画某种效果，显卡要现编着色器，会停一两百毫秒；之后有缓存。先做一遍再量
    for _ in range(2):
        ev(p, "document.querySelector('.convo[data-id=t5] .tgo').click()")
        p.wait_for_timeout(500)
    moves("置顶后列表滑过去", "document.querySelector('.convo[data-id=t5] .tgo').click()", top("t5"))
    o = watch("document.querySelector('.convo[data-id=t1]').click()", "+getComputedStyle(document.querySelector('#page')).opacity")
    ok("打开对话淡入", min(o) < 0.6 and o[-1] == 1, str(o[:4]))
    o = watch(
        "document.querySelector('.convo[data-id=t2]').click()",
        "[document.querySelector('#bar').getAnimations().length, +getComputedStyle(document.querySelector('.clist')).opacity]",
    )
    ok("换对话只换正文，标签条不闪", max(x[0] for x in o) == 0 and min(x[1] for x in o) < 0.6 and o[-1][1] == 1, str(o[:4]))
    ev(p, "document.querySelector('.convo[data-id=t1]').click()")
    p.wait_for_timeout(500)
    moves("过程展开", "document.querySelector('.whead').click()", tall(".round .wrap"))
    moves("过程收起", "document.querySelector('.whead').click()", tall(".round .wrap"))
    ev(p, push({"k": "user", "blocks": [{"type": "text", "text": "x"}]}) + ";" + push({"k": "turn", "state": "start"}))
    p.wait_for_timeout(400)
    plan = lambda a, b: up(sessionUpdate="plan", entries=[{"content": "一", "status": a}, {"content": "二", "status": b}])
    for x in ("in_progress", "completed"):
        ev(p, push(plan("completed", x)))
        p.wait_for_timeout(500)
    moves("计划条冒出来", push(plan("completed", "in_progress")), tall(".planbar"))
    moves("权限卡冒出来", push(MAY), tall("section.ask"))
    moves("答完收回去", "document.querySelector('.ask .main').click()", tall("section.ask"))
    moves("计划做完收回去", push(plan("completed", "completed")), tall(".planbar"))
    p.wait_for_timeout(300)
    idle = "document.getAnimations().filter(a => a.playState === 'running' && a.effect.getTiming().iterations !== Infinity).length"
    ok("AI 视角的动画都停了", ev(p, idle) == 0)
    return b, e + e2


def agent(pw):  # PR 是哪个工具写的
    d = payload()
    P = d["issues"][0]["prs"]
    P[1]["round"] = 2
    P[1]["comments"] = [{"id": "c1", "fn": "", "step": "", "label": "整个 PR", "text": "改一下", "round": 1, "reply": "改好了"}]
    P[1]["events"] += [
        {"kind": "reject", "at": now - H, "round": 1, "head": "", "text": ""},
        {"kind": "submit", "at": now - H / 2, "round": 2, "head": P[1]["head"], "text": "", "by": "Codex"},
    ]
    b, p, e = start(pw, d)
    T = lambda s="#page": " ".join(p.inner_text(s).split())
    nav(p, PR)
    p.wait_for_selector(".verdict ul")
    loaded = "[...document.querySelectorAll('%s')].every(i => i.complete && i.naturalWidth > 0)"
    ok("标题写着现在是谁写的", "Codex 想把改动合进" in T(".meta"), T(".meta"))
    ok(
        "两轮各写各的",
        "Claude Code 开始做" in T()
        and "Claude Code 交上来" in T()
        and "Codex 改完，又交上来（第 2 轮）" in T()
        and "改好了" in ev(p, "[...document.querySelectorAll('#page .rich')].map(r => r.shadowRoot.textContent).join()"),
        T()[:500],
    )
    ok("头像是工具的图标", p.locator("#page .face.bot img").count() == 2 and ev(p, loaded % ".face img"))
    p.screenshot(path=str(HERE / "shots" / "light_17谁写的.png"))
    nav(p, "叶片分析只看最新的照片")
    ok("需求页每个 PR 都有", "Codex PR 1" in T() and p.locator(".prcard .who img").count() == 2, T())
    p.screenshot(path=str(HERE / "shots" / "light_18需求页谁写的.png"))
    seg(p, "Git")
    r = lambda t: T(f'.gtree .row:has-text("{t}")')
    ok(
        "Git 树上的提交也有",
        "Codex" in r("入队前先清空旧任务")
        and "Google Antigravity" in T(".gtree")
        and " 我 " in r("调高日志级别")
        and ev(p, loaded % ".gtree .who img"),
        r("入队前先清空旧任务"),
    )
    ok(
        "不是 PR 里的提交不乱标",
        p.locator(".gtree .row:has(.who)").count() == 5 and p.locator('.gtree .row:has-text("较早的提交"):has(.who)').count() == 0,
        str(p.locator(".gtree .row:has(.who)").all_inner_texts()),
    )
    p.screenshot(path=str(HERE / "shots" / "light_19树谁写的.png"))
    p.click('.gtree .row:has-text("入队前先清空旧任务") .t')
    p.wait_for_timeout(300)
    ok("提交详情里也是", "Codex" in T("#panel .big"))
    d = payload()
    d["issues"][0]["prs"][1]["events"][1]["by"] = "我的小工具"
    b2, p, e2 = start(pw, d)
    nav(p, PR)
    p.wait_for_selector(".verdict ul")
    ok("没收录的工具：名字加首字", p.inner_text(".face.ai") == "我" and "我的小工具 交上来" in " ".join(p.inner_text("#page").split()))
    b2.close()
    d = payload()
    d["issues"][0]["prs"][1]["events"][1].pop("by")
    b3, p, e3 = start(pw, d)
    nav(p, PR)
    p.wait_for_selector(".verdict ul")
    ok("以前的 PR 仍写 AI", p.inner_text(".face.ai") == "AI" and "AI 想把改动合进" in " ".join(p.inner_text(".meta").split()))
    b3.close()
    return b, e + e2 + e3


def cover(pw):  # 画布外的差异、审查页点步骤看源码
    b, p, e = start(pw)
    shut = lambda: ev(p, "document.querySelector('#aside').offsetWidth") == 54
    rail(p, "概览")
    nav(p, PR)
    p.wait_for_selector(".verdict ul")
    p.click('.verdict li:has-text("画布外") button')
    p.wait_for_selector("#cover .plus")
    p.wait_for_timeout(300)
    ok(
        "从合入框直接到画布外的差异",
        "logger.cpp" in p.inner_text("#cover header")
        and p.locator("#cover .plus").count() == 4
        and p.locator("#cover .minus").count() == 2,
    )
    box = lambda q: p.locator(q).bounding_box()
    v, d, t = box("#views"), box("#view .dock"), box(".csay textarea")
    ok(
        "差异铺满中间，审查条不挡写意见",
        box("#cover")["width"] > v["width"] - 2 and t["y"] + t["height"] <= d["y"] and d["y"] + d["height"] <= v["y"] + v["height"],
        f"{t} {d}",
    )
    p.fill(".csay textarea", "这里会不会拖慢")
    p.keyboard.press("Escape")
    p.wait_for_timeout(200)
    ok("还在输入时 Esc 不关，字也在", p.locator("#cover").count() == 1 and p.input_value(".csay textarea") == "这里会不会拖慢")
    p.focus(".csay textarea")
    p.keyboard.press("Control+Enter")
    p.wait_for_timeout(200)
    c = calls(p, "comment")[0]
    ok("意见挂在这个文件上", c["label"] == "src/common/logger.cpp" and "这里会不会拖慢" in p.inner_text(".csay"))
    p.click('#cover header button:has-text("回到画布")')
    p.wait_for_timeout(200)
    ok("能回到画布", p.locator("#cover").count() == 0)
    ok("这时右栏还收着", shut())
    p.click(".dock .txt")
    p.wait_for_timeout(400)
    ok("点审查条上的名字，差异和右栏都出来", p.locator("#cover").count() == 1 and not shut() and "画布外的改动" in p.inner_text("#panel"))
    ev(p, "document.activeElement.blur()")
    p.keyboard.press("Escape")
    ok("Esc 回到画布", p.locator("#cover").count() == 0)
    p.click(".dock .txt")
    p.wait_for_timeout(200)
    p.click('.dock [title^="下一处"]')
    p.wait_for_timeout(300)
    ok("走到下一处，差异自动收起", p.locator("#cover").count() == 0 and p.locator("#view .sel").count() == 1)
    p.click("#rail .on")
    p.wait_for_timeout(300)
    ok("先把右栏收起", shut())
    q = p.evaluate(
        "(() => { const v = document.querySelector('#view').getBoundingClientRect(), n = [...document.querySelectorAll('#view .step:not([class*=\" k-\"])')].find(n => { const r = n.getBoundingClientRect(), x = r.left + r.width / 2, y = r.top + r.height / 2; return x > v.left && x < v.right && y > v.top && y < v.bottom - 90 && n.contains(document.elementFromPoint(x, y)); }), r = n.getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height / 2, n.dataset.step] })()"
    )
    p.mouse.click(q[0], q[1])
    p.wait_for_timeout(450)
    ok(
        "点没改过的步骤，源码自己滑出来",
        not shut() and p.locator("#panel .src .on").count() == 1 and p.locator(f'.step.sel[data-step="{q[2]}"]').count() == 1,
    )
    p.click('.modes [title="左右对照"]')
    p.wait_for_timeout(300)
    for _ in range(9):
        if p.locator("#cover").count():
            break
        p.click('.dock [title^="下一处"]')
        p.wait_for_timeout(120)
    p.wait_for_timeout(300)
    ok("左右对照时也铺满", abs(box("#cover")["width"] - box("#views")["width"]) < 2 and p.locator("#view2").is_hidden())
    p.screenshot(path=str(HERE / "shots" / "light_20画布外.png"))
    p.click(".dock .go")
    p.wait_for_timeout(200)
    ok("还有一段，先不算看过", not calls(p, "seen") and p.locator("#cover").count() == 1)
    p.click(".dock .go")
    p.wait_for_timeout(400)
    ok("看过了，接着走", calls(p, "seen")[-1]["func"] == "file:src/common/logger.cpp" and p.locator("#cover").count() == 0)
    return b, e


def rich(pw):  # AI 写的 Markdown + HTML
    evil = """前面 **粗**

<style>body{display:none!important} .card{background:red!important} .hi{color:rgb(1,2,3)}</style><div class="hi" onclick="window.__bad=1" style="position:fixed;inset:0;z-index:999">盖住全屏<script>window.__bad=2</script><img src=x onerror="window.__bad=3"><iframe src="https://example.com"></iframe></div>

<svg viewBox="0 0 100 20" width="300"><defs><marker id="m"></marker></defs><rect x="1" y="1" width="40" height="18" fill="#eee"></rect><text x="5" y="14">框</text></svg>

看 [文档](https://example.com/a) 和 https://example.com/b ，还有 <a href="javascript:window.__bad=4">点我</a>

`std::map<int, T>` 与 std::vector<string> 和 a < b

```cpp
std::queue<Photo> q;
```

<label><input type="radio" name="t">一</label><input type="text" value="x"><form action="https://example.com"><button>交</button></form>"""
    d = payload()
    d["issues"][0]["prs"][1]["desc"]["what"] = evil
    b, p, e = start(pw, d)
    nav(p, PR)
    p.wait_for_selector(".verdict ul")
    R = "[...document.querySelectorAll('.desc .rich')]"
    one = R + "[0].shadowRoot"
    T = ev(p, one + ".querySelector('.in').innerText")
    H = ev(p, one + ".querySelector('.in').innerHTML")
    n = lambda q: ev(p, one + f".querySelectorAll('{q}').length")
    ok(
        "Markdown 和 HTML 都渲染",
        n("strong") == 1
        and n(".hi") == 1
        and n("svg rect") == 1
        and n("pre code") == 1
        and ev(p, f"getComputedStyle({one}.querySelector('.hi')).color") == "rgb(1, 2, 3)",
    )
    ok(
        "脚本、图片、框架、表单都去掉",
        n("script,img,iframe,form,button,[onclick],[onerror]") == 0 and n("input") == 1 and not ev(p, "window.__bad"),
        H[:900],
    )
    ok("网址不能点，但看得到", n("a") == 0 and "https://example.com/a" in T and "https://example.com/b" in T)
    ok("尖括号代码不丢字", "std::map<int, T>" in T and "std::vector<string>" in T and "a < b" in T and "std::queue<Photo> q;" in T, T)
    r = p.locator(".desc .rich").first.bounding_box()
    w = ev(p, f"(() => {{ const r = {one}.querySelector('.hi').getBoundingClientRect(); return [r.left, r.top, r.width, r.height] }})()")
    ok(
        "它的样式出不来，也盖不住界面",
        p.locator("#page").is_visible()
        and ev(p, "getComputedStyle(document.querySelector('.card')).backgroundColor") != "rgb(255, 0, 0)"
        and w[0] >= r["x"] - 1
        and w[2] <= r["width"] + 1
        and w[3] <= r["height"] + 1,
        f"{w} {r}",
    )
    det = R + ".find(r => r.shadowRoot.querySelector('details')).shadowRoot.querySelector('details')"
    ev(p, det + ".open = true")
    ev(p, "() => { window.__d.issues[1].title = '改了名'; window.__bump('issues'); }")
    p.wait_for_timeout(2400)
    ok("后台刷新不合上点开的折叠", "改了名" in p.inner_text("#side") and ev(p, det + ".open"))
    ok(
        "改前改后并排",
        ev(
            p,
            "(() => { const g = "
            + R
            + ".map(r => r.shadowRoot.querySelector('[style*=grid]')).find(Boolean), [a, b] = g.children; return a.getBoundingClientRect().top === b.getBoundingClientRect().top })()",
        ),
    )
    return b, e


def uat(pw):  # 人工验收
    def one():
        d = payload()
        i = d["issues"][0]
        i["prs"] = i["prs"][:2]
        i["prs"][1]["status"] = "merged"
        i["uat"]["steps"] = [
            {"id": f"u{k + 1}", "pr": 2, "mine": False, "result": "", "note": "", "pics": [], **s} for k, s in enumerate(UAT)
        ]
        return d

    d = one()
    d["issues"][0]["prs"][1]["status"] = "review"
    d["issues"][0]["uat"]["steps"] = []
    b, p, e = start(pw, d)
    nav(p, PR)
    p.wait_for_selector(".verdict ul")
    ok("PR 说明里先看到要怎么实测", p.locator(".uplan>li").count() == 2 and "应该看到" in p.inner_text(".uplan"))
    ev(p, "() => { const i = window.__d.issues[0]; i.prs[1].seen = []; }")
    p.click('.verdict button:has-text("合入") >> nth=-1')
    p.wait_for_timeout(300)
    p.click("text=去验收")
    p.wait_for_selector(".uat")
    ok("合完就引到验收", p.locator(".ustep").count() == 2 and p.locator('#side [title="等你验收"]').count() == 1)
    btn = lambda t: p.locator(f'.ubar button:has-text("{t}")')
    ok("没测不能合", p.locator('button:has-text("合进 main")').count() == 0 and btn("验收通过").is_disabled() and btn("没过").is_disabled())
    W = lambda t=250: p.wait_for_timeout(t)
    p.click(".judge .ok >> nth=0")
    p.click(".judge .bad >> nth=1")
    p.keyboard.type("涨到 12 就停了")
    ev(p, "() => { window.__d.issues[1].title = '改了名'; window.__bump('issues'); }")
    W(2500)
    ok("后台刷新不清掉正在填的", p.input_value(".ustep textarea >> nth=1") == "涨到 12 就停了" and "改了名" in p.inner_text("#side"))
    ok("边填边存", calls(p, "uat_save")[-1]["steps"][1]["note"] == "涨到 12 就停了")
    p.evaluate(
        """() => { const t = document.querySelectorAll('.ustep textarea')[1], c = new DataTransfer(); c.items.add(new File([new Uint8Array([1, 2, 3])], 'a.png', {type: 'image/png'})); t.dispatchEvent(new ClipboardEvent('paste', {clipboardData: c, bubbles: true, cancelable: true})); }"""
    )
    W(400)
    ok(
        "粘贴截图",
        p.locator(".ustep:nth-child(2) .upic img").count() == 1
        and calls(p, "uat_save")[-1]["steps"][1]["pics"] == [".vibec/issues/3.uat/1.png"],
    )
    p.click("text=加一步")
    p.keyboard.type("拔掉探头网线")
    p.click("text=改好了")
    W(700)
    s = calls(p, "uat_save")[-1]["steps"]
    ok(
        "自己加一步",
        len(s) == 3
        and s[2]["mine"]
        and s[2]["do"] == "拔掉探头网线"
        and s[2]["id"] == "u3"
        and "我加的" in p.inner_text(".ustep >> nth=2"),
        str(s[-1]),
    )
    p.click('.ustep >> nth=2 >> [title="改这一步"]')
    p.fill(".uedit textarea >> nth=1", "报警灯亮")
    p.click("text=改好了")
    W(700)
    ok("步骤能改", calls(p, "uat_save")[-1]["steps"][2]["see"] == "报警灯亮")
    p.screenshot(path=str(HERE / "shots" / "light_21验收.png"))
    btn("没过").click()
    W(400)
    c = calls(p, "uat_submit")[-1]
    ok(
        "没过：提交并复制提示词",
        c["status"] == "fail"
        and c["head"] == "u" * 40
        and ev(p, "navigator.clipboard.readText()") == "PROMPT uat 3"
        and "验收没过" in p.inner_text(".uat")
        and "涨到 12 就停了" in p.inner_text(".uat")
        and p.locator(".ustep").count() == 1,
    )
    ev(p, "() => { const i = window.__d.issues.find(i => i.id === 3); i.uat.status = 'stale'; window.__bump('issues'); }")
    W(2500)
    ok("又合入新东西就作废", "要重测" in p.inner_text(".uat") and p.locator('button:has-text("合进 main")').count() == 0)
    btn("开始重测").click()
    W(300)
    ok(
        "重测：对错清掉，现象和照片留着",
        p.locator(".judge .on").count() == 0
        and p.input_value(".ustep textarea >> nth=1") == "涨到 12 就停了"
        and p.locator(".upic").count() == 1,
    )
    p.click('.ustep >> nth=2 >> [title="删掉这一步"]')
    W(400)
    ok("步骤能删", p.locator(".ustep").count() == 2)
    p.click(".judge .ok >> nth=0")
    p.click(".judge .ok >> nth=1")
    btn("验收通过").click()
    W(400)
    ok(
        "全对才能过，过了出现合并",
        calls(p, "uat_submit")[-1]["status"] == "pass" and p.locator('button.good:has-text("合进 main")').count() == 1,
    )
    p.click('button:has-text("合进 main")')
    W(500)
    ok("合进主分支", len(calls(p, "finish")) == 1)
    d = one()
    d["issues"][0]["uat"]["steps"][1].update(UAT[0])
    b2, p, e2 = start(pw, d, size=(1080, 640))
    nav(p, "叶片分析只看最新的照片")
    ok(
        "两步文字一样，各显示各的",
        ev(p, "[...document.querySelectorAll('.ustep .trio')].map(t => t.querySelectorAll('.rich').length).join()") == "2,2",
    )
    ok("小窗口里写现象的框够宽", ev(p, "document.querySelector('.ustep textarea').offsetWidth") >= 150)
    p.click('.ubar button:has-text("跳过")')
    ok("跳过要写理由", p.locator("dialog button.main").is_disabled())
    p.fill("dialog textarea", "设备不在手边")
    p.click("dialog button.main")
    W(400)
    ok(
        "跳过后能合，理由看得见",
        calls(p, "uat_submit")[-1]["say"] == "设备不在手边"
        and "设备不在手边" in p.inner_text(".uat")
        and p.locator('button:has-text("合进 main")').count() == 1,
    )
    b2.close()
    d = one()
    d["issues"][0]["prs"] = d["issues"][0]["prs"][:1]
    d["issues"][0]["uat"]["steps"] = []
    b3, p, e3 = start(pw, d, size=(1080, 640))
    nav(p, "叶片分析只看最新的照片")
    ok(
        "没东西可测：列出理由，点一下确认",
        "没有可实测的内容" in p.inner_text(".uat") and p.locator('button:has-text("确认，不用实测")').is_enabled(),
    )
    ok("小窗口不溢出", ev(p, "[...document.querySelectorAll('.uat,.ubar,.uwhere')].every(n => n.scrollWidth <= n.clientWidth + 1)"))
    b3.close()
    return b, e + e2 + e3


def needs(pw):  # 需求列表：左栏和总览
    def data(**uat):
        d = payload()
        I = d["issues"]
        cp = lambda i, **k: {**json.loads(json.dumps(I[0])), "id": i, **k}
        one = lambda n, s, t: {
            **json.loads(json.dumps(I[0]["prs"][1])),
            "n": n,
            "status": s,
            "desc": {**I[0]["prs"][1]["desc"], "title": t},
        }
        I[0]["prs"][2]["desc"] = {"title": "日志里写明丢了几份"}
        I += [
            cp(4, title="断线自动重连", prs=[one(1, "merged", "重连收进一处"), one(2, "changes", "断了就重试")]),
            cp(5, title="日志按天分", prs=[one(1, "merged", "零点换文件")]),
            cp(6, title="这边说会卡一下", prs=[], unnamed=True),
        ]
        I[-2]["uat"] = {**I[-2]["uat"], **uat}
        return d

    b, p, e = start(pw, data())
    T = lambda q: [" ".join(x.split()) for x in p.locator(q).all_inner_texts()]
    heads = "#side .issue:not(.done) .ihead .item"
    ST = lambda q: ev(p, f"[...document.querySelectorAll('{q} .sti')].map(s => s.title)")
    W = lambda t=300: p.wait_for_timeout(t)
    ok(
        "轮到我的排最前，每条写着轮到谁",
        T(heads) == ["#5 日志按天分", "#3 叶片分析只看最新的照片", "#4 断线自动重连", "#6 这边说会卡一下", "#2 温度偶尔跳变"]
        and ST(heads) == ["等你验收", "等你看", "等 AI 改", "还没开工", "还没开工"],
        str(ST(heads)),
    )
    ok(
        "状态只有图标，悬停和读屏有文字",
        ev(
            p,
            "[...document.querySelectorAll('.sti')].every(s => !s.textContent.trim() && s.title && s.getAttribute('aria-label') === s.title && s.querySelector('svg'))",
        )
        and p.locator("#side .chain .sti").count() == 7,
        str(p.locator("#side .chain .sti").count()),
    )
    segs = ev(p, "[...document.querySelectorAll('#side .segs')].map(s => [...s.children].map(i => i.className).join())")
    ok("短条一格一个 PR", segs == ["merged", "merged,review,doing", "merged,changes"], str(segs))
    I = lambda t: p.locator(f'#side .issue:has-text("{t}")')
    ok(
        "轮到我的自动展开，别的收着",
        I("叶片分析").locator(".chain").is_visible() and not I("断线自动").locator(".chain .item").first.is_visible(),
    )
    ok("在做的 PR 也有名字", "日志里写明丢了几份" in I("叶片分析").inner_text())
    I("断线自动").locator(".ib").click()
    W()
    ok(
        "能手动展开，不离开当前页",
        I("断线自动").locator(".chain .item").count() == 2
        and I("断线自动").locator(".chain .item").first.is_visible()
        and "现在的代码" in title(p),
    )
    ev(p, "() => { window.__d.issues[1].title = '改了名'; window.__bump('issues'); }")
    W(2400)
    ok("后台刷新不会又收回去", I("断线自动").locator(".chain .item").first.is_visible() and "改了名" in p.inner_text("#side"))
    p.click("#side .fold")
    W()
    ok("结束的能看", p.locator("#side .issue.done .item").first.is_visible())
    g = p.locator("#side .ghead").first
    ok(
        "看全部不和标题打架",
        (lambda a, c: a["x"] >= c["x"] + c["width"] - 1)(p.locator("#nav .all").bounding_box(), g.locator("span").bounding_box())
        if g.locator("span").count()
        else True,
    )
    p.click("#nav .all")
    W()
    ok(
        "总览按轮到谁分组",
        [x.split()[0] for x in T(".ilist .ghead")] == ["轮到你", "AI", "还没开工", "结束的"] and p.locator(".il").count() == 6,
        str(T(".ilist .ghead")),
    )
    ok(
        "PR 挂在自己的需求下面",
        T('.il:has-text("叶片分析") .ilp button') == ["把队列操作收进一个函数", "入队前先清空旧任务", "日志里写明丢了几份"]
        and p.locator('.il:has-text("叶片分析") .by img').count() == 2,
    )
    ok(
        "右边是最近动静",
        "最近动静" in p.inner_text("#panel") and "Claude Code 交来「入队前先清空旧任务」" in p.inner_text("#panel"),
        p.inner_text("#panel")[:300],
    )
    p.screenshot(path=str(HERE / "shots" / "light_22需求总览.png"))
    ok(
        "没有东西溢出",
        ev(p, "[...document.querySelectorAll('.il,.ilb,#side .ihead,#side .issues')].every(n => n.scrollWidth <= n.clientWidth + 1)"),
    )
    p.click('.il:has-text("会卡一下") button:has-text("复制提示词")')
    W()
    ok("还没开工的能直接复制提示词", ev(p, "navigator.clipboard.readText()") == "PROMPT issue 6")
    r = p.locator('.il:has-text("断线自动")').bounding_box()
    p.mouse.click(r["x"] + r["width"] - 200, r["y"] + 12)
    W()
    ok("点一行进需求", "断线自动重连" in title(p))
    p.keyboard.press("Alt+ArrowLeft")
    W()
    ok("后退回总览", p.locator(".ilist").is_visible())
    p.click('.ilp button:has-text("入队前先清空")')
    W()
    ok("点 PR 进 PR", "#3 PR 2" in title(p))
    p.click("#nav .all")
    p.click('.il:has-text("日志按天分") button:has-text("去验收")')
    W()
    ok("去验收", p.locator(".uat").count() == 1)
    seg(p, "Git")
    side_ = p.inner_text("#side")
    ok(
        "Git 左栏是同一份列表，PR 不再平铺",
        T(heads)[0].startswith("#5")
        and side_.index("需求") < side_.index("分支")
        and p.locator('#side .ghead:has-text("PR")').count() == 0,
    )
    p.click("#nav .all")
    W()
    ok("从 Git 看全部，留在 Git", p.locator('#seg .on:has-text("Git")').count() == 1 and p.locator(".ilist").is_visible())
    p.keyboard.press("Control+p")
    p.keyboard.type("全部需求")
    p.keyboard.press("Enter")
    W()
    ok("搜索也能到", p.locator(".ilist").is_visible())
    ev(
        p,
        "() => { const i = window.__d.issues.find(i => i.id === 6); i.title = '换班时屏幕不卡'; delete i.unnamed; window.__bump('issues'); }",
    )
    W(2400)
    ok("AI 起好名自动换上", "换班时屏幕不卡" in p.inner_text(".ilist") and "待起名" not in p.inner_text(".ilist"))
    b.close()
    es = []
    for s, t in (("stale", "要重测"), ("fail", "等 AI 修"), ("pass", "可以合了"), ("skip", "可以合了")):
        b, p, e2 = start(pw, data(status=s, at=now))
        es += e2
        ok(f"验收 {s} 后写着「{t}」", p.locator(f'#side .ihead:has-text("日志按天分") [title="{t}"]').count() == 1)
        b.close()
    d = payload()
    d["issues"] = []
    b, p, e3 = start(pw, d, size=(1080, 640))
    ok("没有需求时不放看全部", p.locator("#nav .all").count() == 0 and "还没有进行中的需求" in p.inner_text("#side"))
    return b, e + es + e3


YAML = ["config/greenhouse.yaml", 3, 2]


def two():
    d = payload()
    rv = d["review"]["review"]
    rv["outside"].append({"file": YAML[0], "line": 2, "add": 3, "cut": 2})
    rv["files"].append(YAML)
    return d


def outer(pw, d=None):
    b, p, e = start(pw, d or two())
    nav(p, PR)
    p.wait_for_selector(".verdict ul")
    p.click('.verdict li:has-text("画布外") button')
    p.wait_for_selector("#cover .hk")
    p.wait_for_timeout(300)
    return b, p, e


def segment(pw):  # 画布外的代码：分段、批注、影响小图、数值表、不闪
    b, p, e = outer(pw)
    W = lambda t=250: p.wait_for_timeout(t)
    hk = "#cover .hk"
    ok(
        "分成两段要看的，可以略过的收起",
        p.locator(hk).count() == 2
        and p.locator("#cover .hq").all_inner_texts()[0].startswith("只动了引用的头文件")
        and p.locator("#cover .hq").count() == 2
        and "可以略过" in p.inner_text("#panel"),
    )
    ok(
        "AI 的批注贴在那一段上",
        "写之前先看文件有没有打开" in p.locator(hk).first.locator(".rich").evaluate("e => e.shadowRoot.textContent")
        and p.locator(hk).first.locator(".hsay img").count() == 1,
    )
    ok("没解释的说出来", p.locator(hk).nth(1).locator(".hsay.none").count() == 1)
    p.locator(hk).nth(1).locator('button:has-text("问它")').click()
    ok("问它：意见替我起好头", "第 18 行" in p.input_value(".csay textarea"))
    p.fill(".csay textarea", "")
    ok(
        "只标真正变了的字",
        p.locator(hk).nth(1).locator(".minus mark").count() + p.locator(hk).nth(1).locator(".plus mark").count() >= 1
        and p.locator(hk).nth(1).locator(".plus mark").all_inner_texts() == [".%3f"],
        str(p.locator(hk).nth(1).locator("mark").all_inner_texts()),
    )
    ok(
        "影响小图：谁在用它",
        p.locator(".imp .irow").count() == 2
        and p.locator(".imp button.iu").count() == 2
        and p.locator(".imp .iu.off").count() == 2
        and "还有 2 处" in p.inner_text(".imp"),
    )
    p.locator("#cover .hq").first.click()
    ok("收起的点开能看", p.locator(hk).count() == 3 and p.locator("#cover .plus").count() == 5)
    ev(p, "document.activeElement.blur()")
    p.keyboard.press("Enter")
    W()
    ok(
        "回车先走下一段",
        p.locator(hk + ".on").inner_text().startswith("2") and "第 2 / 2 段" in p.inner_text(".dock") and not calls(p, "seen"),
    )
    p.click('#panel .ln:has-text("写之前先看")')
    W()
    ok("右边点一段也能跳", p.locator(hk + ".on").inner_text().startswith("1"))
    p.keyboard.press("Enter")
    W()
    ev(
        p,
        "() => { window.__slow = 400; window.__seen = []; const c = document.querySelector('#cover'); (function look() { const n = document.querySelector('#cover'); window.__seen.push([n === c, n ? +getComputedStyle(n).opacity : 0, n ? n.querySelector('.cbody').textContent.length > 20 : false]); if (window.__seen.length < 60) requestAnimationFrame(look); })(); }",
    )
    p.keyboard.press("Enter")
    W(1300)
    fr = ev(p, "window.__seen")
    ok(
        "画布外走到画布外，中间一帧都没露出画布",
        len(fr) == 60 and all(a and o == 1 and t for a, o, t in fr),
        str([x for x in fr if not (x[0] and x[1] == 1 and x[2])][:3]),
    )
    ok("换成了下一个文件", "greenhouse.yaml" in p.inner_text("#cover header"))
    ok(
        "配置直接看数值",
        p.locator("#cover .vals tr").count() == 3 and "photo.enabled" in p.inner_text("#cover") and p.locator("#cover .src").count() == 0,
    )
    p.locator('#cover button:has-text("看原文")').first.click()
    ok("能换回原文", p.locator("#cover .src").count() == 1)
    p.click('#cover button:has-text("整份差异")')
    W(700)
    ok("能看整份差异", p.locator("#cover .hk").count() == 0 and p.locator("#cover .plus").count() == 3)
    p.click('#cover button:has-text("分段看")')
    W(700)
    ok("再换回来", p.locator("#cover .hk").count() == 2)
    p.click('#panel .ln:has-text("logger.cpp")')
    W(700)
    p.click(".imp button.iu >> nth=0")
    W(500)
    ok("点小图上的调用处，跳到画布那一步", p.locator("#cover").count() == 0 and p.locator("#view .step.sel").count() == 1)
    b.close()
    d = two()
    [h.update(say=[]) for f in d["outside"]["files"] for h in f["hunks"]]
    b, p, e2 = outer(pw, d)
    ok("整个 PR 都没写说明，只提醒一次", p.locator(".hsay.none").count() == 0 and "没带逐段说明" in p.inner_text(".gtip"))
    p.click(".gtip button")
    ok("能让 AI 补上", "补一句说明" in p.input_value(".csay textarea"))
    b.close()
    d = two()
    d["outside"] = {"files": []}
    b, p, e3 = outer(pw, d)
    ok("后台说不清时，照样能分段看", p.locator("#cover .hk").count() >= 3 and p.locator("#cover .plus").count() == 6)
    return b, e + e2 + e3


def files(pw):  # 文件树：新建、改名、删除、复制、拖动
    b, p, e = start(pw)
    seg(p, "文件")
    W = lambda t=300: p.wait_for_timeout(t)
    row = lambda t: p.locator(f'.tree [data-path="{t}"]')
    pick = lambda t, m: (row(t).click(button="right"), p.click(f'#menu button:has(b:text-is("{m}"))'), W())
    L = lambda: ev(p, "window.__d.files")
    pick("docs", "新建文件")
    p.keyboard.type("笔记.md")
    p.keyboard.press("Enter")
    W(500)
    ok("在文件夹里新建文件并打开", "docs/笔记.md" in L() and "笔记.md" in p.inner_text(".tab.on") and row("docs/笔记.md").count() == 1)
    p.click(".cm-content")
    p.keyboard.type("没保存的字")
    W()
    pick("docs/笔记.md", "重命名")
    ok(
        "改名时只选中名字，不选后缀",
        ev(
            p,
            "getSelection().toString() || document.activeElement.value.slice(document.activeElement.selectionStart, document.activeElement.selectionEnd)",
        )
        == "笔记",
    )
    p.keyboard.type("备忘")
    p.keyboard.press("Enter")
    W(500)
    ok(
        "改名后标签和没保存的字都跟着",
        "docs/备忘.md" in L()
        and "docs/笔记.md" not in L()
        and "备忘.md" in p.inner_text(".tab.on")
        and "没保存的字" in p.inner_text(".cm-content")
        and p.locator(".tab").count() == 1,
        str(p.locator(".tab").all_inner_texts()),
    )
    pick("docs/备忘.md", "重命名")
    p.keyboard.type("a:b")
    p.keyboard.press("Enter")
    W(100)
    ok("名字不合适当场说", "不能有" in p.inner_text(".naming"))
    p.keyboard.press("Escape")
    W()
    ok("Esc 不改了", row("docs/备忘.md").is_visible())
    a, z = row("docs/备忘.md").bounding_box(), row("scripts").bounding_box()
    p.mouse.move(a["x"] + 60, a["y"] + 12)
    p.mouse.down()
    p.mouse.move(z["x"] + 60, z["y"] + 12, steps=8)
    W(100)
    ok("拖着的时候目标文件夹亮起来", row("scripts").get_attribute("class").find("drop") > 0 and p.locator(".fghost").count() == 1)
    p.mouse.up()
    W(600)
    ok("松手就搬过去，字还在", "scripts/备忘.md" in L() and "没保存的字" in p.inner_text(".cm-content"))
    p.click('.toast button:has-text("撤销")')
    W(600)
    ok("能撤销", "docs/备忘.md" in L())
    row("config/greenhouse.yaml").count() or row("config").click()
    W()
    row("config/greenhouse.yaml").click()
    W()
    row("config/greenhouse.yaml").focus()
    p.keyboard.press("Control+c")
    p.keyboard.press("Control+v")
    W(600)
    ok("复制粘贴出一个副本", "config/greenhouse - 副本.yaml" in L())
    row("config/greenhouse.yaml").focus()
    p.keyboard.press("F2")
    W(100)
    ok("F2 改名", p.locator(".naming input").count() == 1)
    p.keyboard.press("Escape")
    W()
    row("docs/备忘.md").focus()
    p.keyboard.press("Delete")
    W()
    ok("删之前先问，说清会去回收站", "回收站" in p.inner_text("dialog") and "没保存" in p.inner_text("dialog"))
    p.click('dialog button:has-text("删除")')
    W(600)
    ok(
        "删掉，标签也关了",
        "docs/备忘.md" not in L() and "备忘.md" not in p.inner_text("#bar"),
        str(("docs/备忘.md" in L(), p.inner_text("#bar"))),
    )
    pick("src", "新建文件夹")
    p.keyboard.type("新模块")
    p.keyboard.press("Enter")
    W(600)
    ok("空文件夹也看得见", row("src/新模块").is_visible())
    pick("src", "复制路径")
    ok("复制完整路径", ev(p, "navigator.clipboard.readText()").endswith("greenhouse\\src"))
    pick("src", "复制相对路径")
    ok("复制相对路径", ev(p, "navigator.clipboard.readText()") == "src")
    pick("src", "在资源管理器里显示")
    ok("在资源管理器里显示", calls(p, "reveal")[-1]["path"] == "src")
    pick("src", "在这个文件夹里搜")
    ok("右键能只搜这个文件夹", p.locator(".fmore input").first.input_value() == "src/")
    return b, e


def hunt(pw):  # 在所有文件里搜、跳转、快速打开
    b, p, e = start(pw)
    W = lambda t=300: p.wait_for_timeout(t)
    p.keyboard.press("Control+Shift+F")
    W(200)
    p.keyboard.type("photo_")
    W(600)
    ok(
        "搜出结果，按文件归好",
        p.locator(".ffile").count() == 1
        and p.locator(".fhit").count() == 7
        and p.locator(".fhit mark").count() == 8
        and "1 个文件" in p.inner_text(".fout"),
        p.inner_text("#nav"),
    )
    n = p.locator(".fhit").count()
    p.locator(".fhit").nth(2).click()
    W(500)
    ok("点结果跳到那行，字选中", p.locator(".cm-here").count() == 1 and "选中 6 个字符" in p.inner_text("#ebar"), p.inner_text("#ebar"))
    ok("搜索栏还在", p.locator(".finder").is_visible())
    p.click('[aria-label="整个词才算"]')
    W()
    ok("整词", p.locator(".fhit").count() < n)
    p.click("#findtext")
    p.keyboard.press("Escape")
    W()
    ok("Esc 回到文件树", p.locator(".explorer").is_visible())
    p.keyboard.press("Control+Shift+T")
    p.keyboard.press("Control+p")
    p.keyboard.type(":80")
    p.keyboard.press("Enter")
    W()
    ok("输 :行号 跳过去", "行 80" in p.inner_text("#ebar"))
    p.keyboard.press("Control+g")
    p.keyboard.type("72")
    p.keyboard.press("Enter")
    W()
    ok("Ctrl+G 跳行", "行 72" in p.inner_text("#ebar"))
    p.keyboard.press("Control+Shift+O")
    W()
    ok("Ctrl+Shift+O 列出本文件函数", p.locator(".hits button").count() == 4)
    p.keyboard.press("Escape")
    p.keyboard.press("Control+t")
    p.keyboard.type("Logger")
    W()
    ok("Ctrl+T 找类", "Logger" in p.inner_text(".hits button.on"))
    p.keyboard.press("Enter")
    W(400)
    ok("跳到类的文件", "logger.h" in p.inner_text(".tab.on"))
    return b, e


def write(pw):  # 编辑器：提示、配对、注释、折叠、跳转、改动标记、右键
    d = payload()
    F = "src/control/climate.cpp"
    b, p, e = start(pw, d)
    W = lambda t=300: p.wait_for_timeout(t)
    body = lambda: ev(p, "document.querySelector('.cm-content').innerText")
    base = ev(p, f"window.__TAURI_INTERNALS__.invoke('read', {{path: '{F}'}}).then(r => r.text)")
    p.evaluate("([f, t]) => window.__d.heads = {[f]: t.replace('std::move(photo)', 'photo')}", [F, base])
    p.keyboard.press("Control+p")
    p.keyboard.type("climate.cpp")
    p.keyboard.press("Enter")
    W(500)
    p.keyboard.press("Control+g")
    p.keyboard.type("76")
    p.keyboard.press("Enter")
    W()
    p.keyboard.press("End")
    p.keyboard.press("Enter")
    p.keyboard.type("enq")
    W(700)
    ok("打字出提示，项目里的函数在里面", "enqueuePhoto" in p.inner_text(".cm-tooltip-autocomplete"))
    p.keyboard.press("Enter")
    ok("回车补全", "    enqueuePhoto\n" in body())
    p.keyboard.type("(")
    W(100)
    ok("括号自动配对", "enqueuePhoto()" in body())
    p.keyboard.type(")")
    ok("右括号不会多打一个", "enqueuePhoto()" in body() and "enqueuePhoto())" not in body())
    p.keyboard.press("Control+/")
    W(100)
    ok("Ctrl+/ 注释", "// enqueuePhoto()" in body())
    p.keyboard.press("Control+/")
    p.keyboard.press("Control+Shift+K")
    W(100)
    ok("删整行", body().count("enqueuePhoto") == 2)
    p.keyboard.press("Enter")
    p.keyboard.type("forr")
    W(500)
    p.keyboard.press("Enter")
    W(100)
    ok("片段", "for (const auto& x : list) {" in body())
    p.keyboard.press("Escape")
    [p.keyboard.press("Control+z") for _ in range(12)]
    W()
    ok("能一路撤回来", not p.locator(".tab.dirty").count())
    ok("改过的行有标记", p.locator(".cm-diffs .g-chg").count() == 1 and "~1" in p.inner_text("#ebar"))
    p.locator(".cm-diffs .g-chg").click()
    W()
    ok("点标记看原来的", "push(photo)" in p.inner_text(".peek"))
    p.click('.peek button:has-text("还原")')
    W()
    ok("单独还原这一处", "push(photo)" in body() and p.locator(".cm-diffs .g-chg").count() == 0)
    p.keyboard.press("Control+z")
    W()
    p.keyboard.press("Alt+z")
    W()
    ok("Alt+Z 自动换行", p.locator(".cm-lineWrapping").count() == 1)
    p.click('#ebar button:has-text("自动换行")')
    W()
    ok("状态栏也能切", p.locator(".cm-lineWrapping").count() == 0)
    p.locator(".cm-gutters").hover()
    p.locator(".cm-chev:not(.shut)").nth(1).click()
    W()
    ok("能折起来", p.locator(".cm-more").count() == 1)
    p.locator(".cm-more").click()
    W()
    ok("再展开", p.locator(".cm-more").count() == 0)
    p.keyboard.press("Control+g")
    p.keyboard.type("71")
    p.keyboard.press("Enter")
    W()
    w = p.locator('.cm-line:has-text("enqueuePhoto") >> nth=1')
    x, y = w.evaluate(
        "e => { const t = document.createTreeWalker(e, 4); while (t.nextNode()) { const i = t.currentNode.data.indexOf('enqueuePho'); if (i >= 0) { const r = document.createRange(); r.setStart(t.currentNode, i + 2); r.setEnd(t.currentNode, i + 3); const b = r.getBoundingClientRect(); return [b.x, b.y + 5]; } } }"
    )
    p.mouse.click(x, y, button="right")
    W()
    ok(
        "编辑区有右键菜单",
        all(t in p.inner_text("#menu") for t in ("转到定义", "找所有用到它的地方", "剪切", "粘贴", "在画布上看这个函数")),
    )
    p.click('#menu button:has-text("找所有用到")')
    W(600)
    ok(
        "找所有用到它的地方",
        p.locator("#findtext").input_value() == "enqueuePhoto" and p.locator(".fhit").count() == 2,
        str(p.locator(".fhit").count()),
    )
    p.locator(".fhit").first.click()
    W(400)
    p.keyboard.press("F12")
    W(400)
    ok("F12 到定义", "行 71" in p.inner_text("#ebar"), p.inner_text("#ebar"))
    p.keyboard.press("Control+Home")
    p.keyboard.press("Control+Alt+s")
    W(100)
    ev(p, "navigator.clipboard.writeText('粘来的')")
    w = p.locator(".cm-line").first
    w.click(button="right")
    W(100)
    p.click('#menu button:has-text("粘贴")')
    W()
    ok("右键粘贴", "粘来的" in body(), body()[:200] + p.inner_text("#toasts"))
    p.keyboard.press("Control+s")
    W()
    ok("保存", "粘来的" in calls(p, "save")[-1]["text"])
    return b, e


def prefs(pw):  # 设置
    b, p, e = start(pw)
    W = lambda t=300: p.wait_for_timeout(t)
    page = lambda t: (p.click(f'.setnav button:has-text("{t}")'), W())
    var = lambda v: ev(p, f"getComputedStyle(document.body).getPropertyValue('{v}').trim()")
    r = lambda t: p.locator(f'.setrow:has(b:text-is("{t}"))')
    p.click('#right [title^="设置"]')
    W()
    ok("设置盖在主界面上，底下点不到", p.locator("#settings").is_visible() and ev(p, "document.querySelector('#stage').inert"))
    p.click('.looks button:has-text("黑框")')
    W()
    ok("配色立刻换", ev(p, "document.body.dataset.theme") == "dark")
    p.emulate_media(color_scheme="light")
    p.click('.looks button:has-text("跟随系统")')
    W()
    a = ev(p, "document.body.dataset.theme")
    p.emulate_media(color_scheme="dark")
    W()
    ok("跟随系统真的跟着变", a == "light" and ev(p, "document.body.dataset.theme") == "dark")
    p.click('.looks button:has-text("浅色")')
    p.click('.swatches button:has-text("松绿")')
    W()
    ok("主题颜色", var("--accent") == "#1a7f56")
    page("编辑器")
    r("字号").locator('[aria-label*="大一点"]').click()
    r("自动换行").locator(".switch").click()
    r("输入提示").locator(".switch").click()
    W()
    ok(
        "字号立刻变，能单独恢复",
        var("--code-size") == "14px"
        and r("字号").locator('[title="恢复默认"]').is_visible()
        and not r("行号").locator('[title="恢复默认"]').is_visible(),
    )
    r("自动保存").locator(".setpick").click()
    p.click('#menu button:has-text("停下 1 秒后")')
    W()
    page("画布与审查")
    r("一个 PR 最多动几步").locator('[aria-label*="多一点"]').click()
    W()
    ok("PR 尺度写进项目", calls(p, "set_rules")[-1]["rules"] == {"waiting": 3, "steps": 9, "lines": 250})
    r("点画布上的东西，右栏自动展开").locator(".switch").click()
    page("AI 工具")
    ok("列出干过活的工具", all(t in p.inner_text(".makers") for t in ("Codex", "Claude Code", "Google Antigravity")))
    p.fill('[aria-label="附加要求"]', "注释写中文")
    page("Git")
    W()
    p.locator(".setform input").first.fill("小组")
    p.click(".setend button")
    W()
    ok("Git 名字只改这个项目", calls(p, "set_git_user")[-1]["name"] == "小组" and "这个项目自己的" in p.inner_text(".setend"))
    page("快捷键")
    r("新需求").locator(".keycap").click()
    p.keyboard.press("Control+p")
    W()
    ok("撞了就让出来，并说清", "搜索文件" in p.inner_text(".toast") and "没有" in r("搜索文件、函数、步骤、需求").inner_text())
    r("新需求").locator('[title^="恢复"]').click()
    W()
    r("搜索文件、函数、步骤、需求").locator('[title^="恢复"]').click()
    W()
    r("切到 Git").locator(".keycap").click()
    p.keyboard.press("Control+c")
    W(100)
    ok("占了编辑用的键不让改", "换一个" in r("切到 Git").inner_text())
    p.keyboard.press("Control+Alt+g")
    W()
    page("关于")
    ok("关于", "版本" in p.inner_text(".aboutme"))
    p.keyboard.press("Escape")
    W(400)
    ok("Esc 关掉设置", p.locator(".setpage").count() == 0 and not ev(p, "document.querySelector('#stage').inert"))
    p.keyboard.press("Control+Alt+g")
    W()
    ok("新快捷键管用，提示也跟着换", p.locator(".gtree").is_visible() and p.locator('#seg [title="Git  Ctrl+Alt+G"]').count() == 1)
    seg(p, "画布")
    p.click('.issue .item:has-text("温度偶尔")')
    W()
    p.click('.verdict button:has-text("复制提示词")')
    W()
    ok("附加要求接在提示词后面", ev(p, "navigator.clipboard.readText()").endswith("注释写中文"))
    nav(p, "现在的代码")
    p.click('#right [title^="右侧面板"]')
    W()
    p.click(".fn .step >> nth=0")
    W(600)
    ok("关掉自动展开后，右栏不弹", ev(p, "document.querySelector('#aside').offsetWidth") == 54)
    seg(p, "文件")
    p.keyboard.press("Control+p")
    p.keyboard.type("CMakeLists")
    p.keyboard.press("Enter")
    W(400)
    ok("自动换行在编辑器里生效", p.locator(".cm-lineWrapping").count() == 1)
    p.click(".cm-content")
    p.keyboard.type("enq")
    W(500)
    ok("关了提示就不弹", p.locator(".cm-tooltip-autocomplete").count() == 0)
    W(1300)
    ok("停下一会儿自动保存", len(calls(p, "save")) == 1 and p.locator(".tab.dirty").count() == 0)
    p.keyboard.press("Control+=")
    W()
    p.keyboard.press("Control+,")
    W()
    page("外观")
    ok("快捷键放大，设置里看得到", "110%" in p.inner_text(".setbody"))
    page("关于")
    p.click('.setcard button:has-text("全部恢复默认")')
    p.click("dialog button.main")
    W()
    ok("全部恢复默认", var("--accent") == "#c9532d" and var("--code-size") == "13px")
    p.reload()
    p.wait_for_selector("body.ready")
    W()
    ok("重开还记得快捷键", p.locator('#seg [title="Git  Ctrl+Alt+G"]').count() == 1)
    return b, e


# ---------- 1.0 新加的 ----------
TOOLS = "window.__tools = [{id:'claude',name:'Claude Code',path:'C:/x/claude.cmd'},{id:'other',name:'Other CLI',path:'C:/x/other.exe'}];"
got = lambda p, k=-1: ev(p, f"Object.values(window.__terms).at({k})?.got")
screen = lambda p: ev(
    p, "[...document.querySelectorAll('.dbody > .term:not([hidden]) .xterm-rows > div')].map(d => d.textContent).join('\\n')"
)


def term(pw):  # 终端、SSH、交给 AI
    b, p, e = start(pw, init=TOOLS)
    W = lambda t=300: p.wait_for_timeout(t)
    dt = lambda: p.locator(".dtab").count()
    opened = lambda: ev(p, "document.body.classList.contains('docked')")
    p.keyboard.press("Control+`")
    p.wait_for_selector(".xterm-helper-textarea", state="attached")
    W(500)
    a = calls(p, "term_open")[0]["opts"]
    ok(
        "快捷键打开终端，在项目目录里",
        opened() and a["cwd"] == "D:/demo/greenhouse" and a["program"].endswith("pwsh.exe") and a["cols"] > 40,
        str(a),
    )
    p.keyboard.type("dir")
    p.keyboard.press("Enter")
    W()
    ok("打字送到程序里", got(p) == "dir\r", str(got(p)))
    p.keyboard.press("Control+p")
    p.keyboard.press("Control+w")
    W(100)
    ok("Ctrl+字母归终端里的程序", got(p) == "dir\r\x10\x17" and not p.locator("#search").count(), repr(got(p)))
    p.click('.dtools [aria-label="新建终端或连接"]')
    W()
    m = p.inner_text("#menu")
    ok(
        "“＋”里有各种终端、AI 工具和 SSH",
        all(t in m for t in ("PowerShell 7", "CMD", "Git Bash", "Claude Code", "pi", "build-box", "新建 SSH 连接")),
        m,
    )
    p.click('#menu button:has-text("CMD")')
    W(500)
    ok("再开一个", dt() == 2 and calls(p, "term_open")[-1]["opts"]["program"].endswith("cmd.exe"))
    p.locator(".dtab").first.locator("[role=tab]").click()
    W()
    ok("切标签", p.locator(".dtab.on").inner_text().startswith("PowerShell"))
    p.keyboard.type("x")
    W(100)
    ok("切过来就能打字", got(p, 0).endswith("x"))
    ev(p, "Object.values(window.__terms)[0].exit(3)")
    W()
    ok("程序结束了会说", p.locator(".dtab.done").count() == 1)
    p.keyboard.press("Enter")
    W(400)
    ok("按回车重新开始", p.locator(".dtab.done").count() == 0 and len(calls(p, "term_open")) == 3)
    p.keyboard.press("Control+f")
    W(100)
    ok("终端里能找", p.locator(".tfind:visible input").count() == 1)
    p.keyboard.press("Escape")
    p.click('.dtools [aria-label="放大"]')
    W()
    ok("能放大", ev(p, "document.querySelector('#dock').offsetHeight > innerHeight - 70"))
    p.click('.dtools [aria-label="恢复大小"]')
    W()
    h0 = p.locator(".dcard").bounding_box()
    g = mid(p, ".dsplit")
    drag(p, g, (g[0], g[1] - 90))
    h1 = p.locator(".dcard").bounding_box()
    ok("拖边框改高度", abs(h1["height"] - h0["height"] - 90) < 4, f"{h0['height']} {h1['height']}")
    W(200)
    ok("改了大小会告诉程序", len(calls(p, "term_resize")) > 0)
    p.keyboard.press("Control+`")
    W()
    ok("再按收起，程序还在", not opened() and len(ev(p, "Object.keys(window.__terms)")) == 2)
    p.keyboard.press("Control+`")
    W()
    ok("再开还是那些标签", opened() and dt() == 2)
    p.locator('.dtab.on [aria-label^="关闭"]').click()
    W()
    ok("关标签就结束程序", dt() == 1 and len(calls(p, "term_kill")) == 1)
    # 远程连接
    p.click('#rail [title="远程连接"]')
    W()
    ok("列出 SSH 配置里的主机", "build-box" in p.inner_text("#panel") and "dev@10.0.0.8:2222" in p.inner_text("#panel"))
    p.click('.sshline:has-text("pi") button')
    W(500)
    ok("点一下就连", calls(p, "ssh_open")[0]["target"] == {"alias": "pi"} and "pi" in p.inner_text(".dtab.on"))
    p.click(".sshnew")
    W(100)
    p.keyboard.press("Enter")
    W(100)
    ok("没写主机不能存", p.locator(".sshdialog").count() == 1)
    p.fill("[name=host]", "10.1.1.9")
    p.fill("[name=user]", "root")
    p.fill("[name=name]", "开发板")
    p.fill("[name=dir]", "/opt/app")
    p.click('.sshdialog button:has-text("只保存")')
    W(400)
    ok("存下来列在上面", p.locator('.sshline:has-text("开发板")').count() == 1 and calls(p, "ssh_save")[0]["conn"]["dir"] == "/opt/app")
    ok("没有存密码的地方", "密码" not in str(calls(p, "ssh_save")))
    p.hover('.sshline:has-text("开发板")')
    p.click('.sshline:has-text("开发板") [aria-label="修改"]')
    p.fill("[name=port]", "2200")
    p.click(".sshdialog button.main")
    W(500)
    ok("改完保存并连接", calls(p, "ssh_save")[-1]["conn"]["port"] == 2200 and calls(p, "ssh_open")[-1]["target"]["conn"]["port"] == 2200)
    # 交给 AI
    nav(p, "温度偶尔")
    p.locator('.hand button:has-text("交给 Claude Code")').first.click()
    W(600)
    a = calls(p, "term_open")[-1]["opts"]
    ok(
        "一键交给 Claude Code",
        a["program"].endswith("claude.cmd")
        and len(a["args"]) == 1
        and ".vibec/prompts/issue-2.md" in a["args"][0]
        and "\n" not in a["args"][0]
        and "#2" in p.inner_text(".dtab.on"),
        str(a),
    )
    p.locator('.hand [aria-label="换一个工具"]').first.click()
    W(200)
    p.click('#menu button:has-text("Other CLI")')
    W(600)
    ok(
        "不认识的工具改成复制提示词",
        ev(p, "navigator.clipboard.readText()").startswith("PROMPT")
        and calls(p, "term_open")[-1]["opts"]["args"] == []
        and "粘贴" in p.inner_text("#toasts"),
    )
    ok("记住选的工具", p.locator('.hand button:has-text("交给 Other CLI")').count() > 0)
    return b, e


PLUG = ROOT / "examples" / "plugins" / "todo-list"
MIME = {".html": "text/html", ".js": "text/javascript", ".css": "text/css", ".svg": "image/svg+xml"}


AGENTS = "window.__withagents = 1;"
up = lambda **k: {"k": "up", "u": k}
said = lambda t, m="m": up(sessionUpdate="agent_message_chunk", content={"type": "text", "text": t}, messageId=m)
used = lambda i, kind, title, status="completed", **k: up(
    sessionUpdate="tool_call", toolCallId=i, kind=kind, title=title, status=status, **{"content": [], **k}
)
END = {"k": "turn", "state": "end", "stop": "end_turn", "error": None}
MAY = {
    "k": "ask",
    "req": "r1",
    "method": "session/request_permission",
    "params": {
        "toolCall": {"toolCallId": "t9", "kind": "execute", "title": "git push", "status": "pending", "rawInput": {"command": "git push"}},
        "options": [
            {"optionId": "always", "name": "Always", "kind": "allow_always"},
            {"optionId": "once", "name": "Yes", "kind": "allow_once"},
            {"optionId": "no", "name": "No", "kind": "reject_once"},
        ],
    },
}
FORM = {
    "k": "ask",
    "req": "r2",
    "method": "elicitation/create",
    "params": {
        "mode": "form",
        "message": "有件事要你定",
        "requestedSchema": {
            "type": "object",
            "required": ["q0"],
            "properties": {
                "q0": {
                    "type": "string",
                    "description": "积压时怎么办？",
                    "oneOf": [{"const": "x", "title": "只留最新"}, {"const": "y", "title": "最多留 3 份"}],
                },
                "q0_custom": {"type": "string", "title": "Other"},
                "q1": {
                    "type": "array",
                    "description": "改哪些？",
                    "items": {"anyOf": [{"const": "p", "title": "照片"}, {"const": "s", "title": "传感器"}]},
                },
            },
        },
    },
}


def chat(pw):  # 和 AI 对话
    b, p, e = start(pw, init=TOOLS + AGENTS)
    W = lambda t=250: p.wait_for_timeout(t)
    push = lambda *es, c="window.__chats.at(-1).id": ev(p, f"window.__agent({c}, ...{json.dumps(es)})")
    text = lambda sel=".aichat": p.inner_text(sel)
    sent = lambda: calls(p, "chat_send")
    p.keyboard.press("Control+Alt+i")
    W()
    ok("快捷键打开对话，列出能用的 Agent", p.locator(".agents button").all_inner_texts() == ["Claude Agent", "Google Antigravity"])
    ok("还没说话时给几句话头，不会先建一个空对话", p.locator(".csays button").count() == 3 and not calls(p, "chat_new"))
    p.click('.agents button:has-text("Google Antigravity")')
    p.click('.agents button:has-text("Claude Agent")')
    ok("选好 Agent，光标在输入框里", ev(p, "document.activeElement.matches('.cbox textarea')"))
    p.keyboard.type("第一行")
    p.keyboard.press("Shift+Enter")
    p.keyboard.type("第二行")
    p.keyboard.press("Enter")
    W()
    ok("回车发送，Shift+回车换行", sent()[0]["blocks"] == [{"type": "text", "text": "第一行\n第二行"}], str(sent()))
    ok("说了第一句才真的新建", [c["issue"] for c in calls(p, "chat_new")] == [None] and calls(p, "chat_new")[0]["agent"] == "claude-acp")
    ok("启动好就能选模式和模型，常见的模式名写成中文", p.locator(".cpick").all_inner_texts() == ["默认", "Opus 5.6"])
    ok("拿第一句当名字", text(".ctitle h2") == "第一行")
    push(
        up(sessionUpdate="agent_thought_chunk", content={"type": "text", "text": "**先看代码**"}),
        up(sessionUpdate="plan", entries=[{"content": "读代码", "status": "completed"}, {"content": "改", "status": "in_progress"}]),
        used("t1", "read", "Read", locations=[{"path": "D:/demo/greenhouse/src/common/logger.cpp", "line": 9}]),
        used(
            "t2",
            "edit",
            "Edit",
            content=[
                {"type": "diff", "path": "D:\\demo\\greenhouse\\src\\common\\logger.cpp", "oldText": "a\nb\nc", "newText": "a\nB\nB2\nc"}
            ],
        ),
        used("t3", "execute", "make", "in_progress", rawInput={"command": "make all"}),
        said("看"),
        said("完了，"),
        said("在 `src/common/logger.cpp:9`。<img src=x onerror=window.__bad=1>"),
    )
    W()
    rows = [" ".join(t.split()) for t in p.locator(".pline .phead").all_inner_texts()]
    ok(
        "过程一行一件事，路径写成项目里的",
        rows == ["思考 先看代码", "计划 1 / 2 · 改", "读 src/common/logger.cpp", "改 src/common/logger.cpp +2 −1", "make all"],
        str(rows),
    )
    ok("计划贴在输入框上面，看得到做到哪", "计划 1 / 2" in text(".planbar > button") and "改" in text(".planbar > button"))
    p.click(".planbar > button")
    W(120)
    ok("计划点开看全部", p.locator(".planbar .plist").is_visible() and "读代码" in text(".planbar .plist"))
    p.click(".planbar > button")
    ok(
        "一段话分几次来，接成一段",
        p.locator(".act.reply").count() == 1
        and "看完了，在" in ev(p, "document.querySelector('.act.reply .rich').shadowRoot.querySelector('.in').innerText"),
    )
    ok("AI 写的 HTML 跑不了脚本", not ev(p, "window.__bad"))
    ok("图标上有正在做的数", text("#rail button.on i") == "1" and p.locator(".cgo.halt").count() == 1)
    p.locator('.phead:has-text("+2")').click()
    W(120)
    ok("点开看改了什么", p.locator(".tdiff .plus").count() == 2 and p.locator(".tdiff .minus").count() == 1)
    push(MAY)
    W()
    ok(
        "要同意时弹在输入框上面，命令写全",
        "git push" in text(".ask pre") and p.locator(".askrow button").all_inner_texts() == ["允许这一次", "以后都允许", "不允许"],
    )
    ok("图标变红", p.locator("#rail button.on i.hot").count() == 1)
    p.click('.askrow button:has-text("不允许")')
    W()
    p.locator('.phead:has-text("make all")').click()
    W()
    ok(
        "回答原样送回去，记在那一步上",
        calls(p, "chat_answer")[0]["result"] == {"outcome": {"outcome": "selected", "optionId": "no"}}
        and not p.locator("section.ask").count()
        and "不允许" in text(".pline"),
    )
    push(FORM)
    W()
    p.click('.askrow button:has-text("回答")')
    W(100)
    ok("必答的没答会提醒", p.locator("section.ask").count() == 1 and "还有没回答的问题" in p.inner_text("#toasts"))
    p.click('.opt:has-text("只留最新")')
    p.click('.opt:has-text("照片")')
    p.click('.opt:has-text("传感器")')
    p.click('.askrow button:has-text("回答")')
    W()
    ok(
        "它问的问题能选能答",
        calls(p, "chat_answer")[1]["result"] == {"action": "accept", "content": {"q0": "x", "q1": ["p", "s"]}}
        and "只留最新" in text(".act.qa"),
    )
    p.fill(".cbox textarea", "接着改第二处")
    p.keyboard.press("Enter")
    W()
    ok("忙着的时候说的话先排队", len(sent()) == 1 and "接着改第二处" in text(".queue"))
    push(said("都改好了。", "m2"), END)
    W()
    ok("做完自动发排队的", len(sent()) == 2 and sent()[1]["blocks"][0]["text"] == "接着改第二处" and not text(".queue").strip())
    ok(
        "做完后过程收成一行，回答留着",
        "做了 4 步" in p.locator(".whead").first.inner_text()
        and p.locator(".final .act.reply").count() >= 1
        and not p.locator(".pline .phead").first.is_visible(),
        p.locator(".whead").first.inner_text(),
    )
    ok("改了哪些文件单独列出来", "改了 1 个文件" in text(".tmade") and "logger.cpp" in text(".tmade") and "+2" in text(".tmade"))
    p.keyboard.press("Escape")
    W()
    ok("Esc 停下", len(calls(p, "chat_cancel")) == 1 and "你停下了这一轮" in text())
    p.click(".cpick >> nth=0")
    W(120)
    p.click('#menu button:has-text("计划")')
    W()
    ok(
        "换模式用它自己的选项",
        calls(p, "chat_option")[0]["option"] == "mode" and calls(p, "chat_option")[0]["value"] == "plan" and "计划" in text(".cpicks"),
    )
    # 引用、图片、命令
    p.click(".cbox textarea")
    p.keyboard.type("看 @logger.c")
    W(120)
    p.keyboard.press("Enter")
    ok("@ 选文件", "logger.cpp" in text(".cbox .refs") and p.input_value(".cbox textarea") == "看 ")
    ev(
        p,
        "(() => { const d = new DataTransfer(); d.items.add(new File([new Uint8Array([137,80,78,71])], 'a.png', {type: 'image/png'})); document.querySelector('.cbox textarea').dispatchEvent(new ClipboardEvent('paste', {clipboardData: d, bubbles: true, cancelable: true})); })()",
    )
    W()
    p.keyboard.press("Enter")
    W()
    ok(
        "引用和贴的图一起发出去",
        [x["type"] for x in sent()[-1]["blocks"]] == ["resource_link", "image", "text"]
        and sent()[-1]["blocks"][0]["uri"] == "file:///D:/demo/greenhouse/src/common/logger.cpp",
        str(sent()[-1])[:300],
    )
    push(END)
    W()
    p.keyboard.type("/com")
    W(120)
    p.keyboard.press("Tab")
    ok("/ 选命令", p.input_value(".cbox textarea") == "/compact ")
    p.fill(".cbox textarea", "没写完的话")
    # 跳文件
    ev(p, "document.querySelector('.act.reply .rich').shadowRoot.querySelector('code.a').click()")
    W(500)
    ok(
        "点文件名：中间打开那一行，对话还在右边",
        ev(p, "document.querySelector('#editor')?.offsetWidth > 100") and p.locator(".aichat").is_visible(),
    )
    ok("换了页面，没写完的话还在", p.input_value(".cbox textarea") == "没写完的话")
    # 不在眼前时提醒
    p.click("#rail button >> nth=0")
    W()
    push({"k": "turn", "state": "start"}, MAY)
    W()
    ok("看着别处时提醒", "在等你回答" in p.inner_text("#toasts"))
    p.click('#toasts button:has-text("去看")')
    W()
    ok("点提醒回到对话，还没回答的还在", p.locator("section.ask").count() == 1 and p.input_value(".cbox textarea") == "没写完的话")
    p.click(".askrow button.main")
    push({"k": "state", "state": "closed", "code": 1, "text": "boom", "auth": False, "methods": []})
    W()
    ok("断了会说原因，能重新连", "boom" in text(".cstop") and p.locator('.cstop button:has-text("重新连接")').count() == 1)
    push({"k": "state", "state": "closed", "code": 0, "text": "", "auth": True, "methods": [{"id": "term", "name": "Log in"}]})
    W()
    p.click('.cstop button:has-text("Log in")')
    W(500)
    t = calls(p, "term_open")[-1]["opts"]
    ok("要登录就在终端里登", t["program"] == "C:/x/agent.exe" and t["args"] == ["login"] and t["env"] == [["A", "1"]], str(t))
    p.keyboard.press("Control+`")
    p.click('.cstop button:has-text("重新连接")')
    W()
    ok("重新连上", not p.locator(".cstop").is_visible())
    # 从需求页交活
    p.keyboard.press("Control+2")
    W()
    p.locator(".issue .item").first.click()
    W()
    p.click("#rail button >> nth=0")
    W()
    p.locator('.hand button:has-text("交给 Claude Agent")').first.click()
    W(400)
    n = calls(p, "chat_new")
    ok(
        "需求交给 Agent，直接开聊",
        n[-1]["issue"] == 3 and "需求 #3" in text(".ctitle") and sent()[-1]["id"] == ev(p, "window.__chats.at(-1).id"),
    )
    push(END)
    W()
    p.click("#rail button >> nth=0")
    W()
    p.locator('.hand button:has-text("交给 Claude Agent")').first.click()
    W(400)
    ok("再交一次，接着原来的对话", len(calls(p, "chat_new")) == len(n) and p.locator(".round").count() == 2)
    push(END)
    p.click('.aichat [aria-label="所有对话"]')
    W()
    ok(
        "列表里这个需求的排在前面",
        p.locator(".aichat .group").count() == 2 and "这个需求的对话" in p.locator(".aichat .group").first.inner_text(),
    )
    p.click('.crowline:has-text("第一行")')
    W()
    p.click('.aichat [aria-label="更多"]')
    W(120)
    p.click('#menu button:has-text("删除")')
    W(150)
    p.click("dialog button.main")
    W()
    ok("删除后回到列表", len(calls(p, "chat_delete")) == 1 and "第一行" not in text())
    # 装 Agent
    p.click('.aichat [aria-label="管理 Agent"]')
    W()
    ok(
        "有新版本能更新，缺东西会说",
        p.locator('.arow:has-text("Claude Agent") button:has-text("更新")').count() == 1
        and "Node.js 22" in p.inner_text('.arow:has-text("Codex")'),
    )
    p.click('.arow:has-text("Gemini CLI") button:has-text("安装")')
    W(60)
    ok("看得到下载进度", p.locator(".aprog:not([hidden])").count() == 1)
    W(400)
    ok("装好就能用", p.locator('.alist >> nth=0 >> .arow:has-text("Gemini CLI")').count() == 1)
    p.click('[aria-label="启用 Google Antigravity"]')
    p.click('button:has-text("自己加一个")')
    p.fill(".sshform input >> nth=0", "Mine")
    p.fill(".sshform input >> nth=1", "C:/mine.exe")
    p.fill(".sshform textarea >> nth=1", "坏的一行")
    p.click('dialog button:has-text("保存")')
    W(150)
    ok("写错的环境变量会拦下", p.locator("dialog").count() == 1 and not calls(p, "acp_custom"))
    p.fill(".sshform textarea >> nth=1", "KEY=a=b")
    p.click('dialog button:has-text("保存")')
    W(300)
    c = calls(p, "acp_custom")[0]["agent"]
    ok("自己加的 Agent", c == {"name": "Mine", "command": "C:/mine.exe", "args": [], "env": [["KEY", "a=b"]]}, str(c))
    p.keyboard.press("Escape")
    W()
    ok(
        "关掉的不出现，新装的出现",
        p.locator(".agents button > span").all_inner_texts() == ["Claude Agent", "Gemini CLI", "Mine"],
        str(p.locator(".agents button").all_inner_texts()),
    )
    b.close()
    # 重新打开：接着上次的对话；一个 Agent 都没有时先教怎么装
    old = "window.__chats = [{id:'c1',agent:'claude-acp',title:'旧对话',issue:null,created:1,updated:2,session:'s',turns:1}]; window.__logs = {c1: [{k:'user',t:1,blocks:[{type:'text',text:'以前问的'}]},{k:'turn',t:1,state:'start'},{k:'up',t:2,u:{sessionUpdate:'agent_message_chunk',content:{type:'text',text:'以前答的'}}}]};"
    b, p, e2 = start(pw, init=AGENTS + old, size=(1080, 640))
    p.keyboard.press("Control+Alt+i")
    W()
    p.click(".crowline")
    W(300)
    ok(
        "旧对话读得回来，没说完的不算还在做",
        "以前问的" in text() and p.locator(".final .act.reply").count() == 1 and not p.locator(".cgo.halt").count(),
    )
    ok(
        "窄窗里不撑破",
        ev(
            p,
            "[...document.querySelectorAll('.aichat *')].filter(n => n.offsetParent && n.getBoundingClientRect().right > document.querySelector('.aichat').getBoundingClientRect().right + 1).length",
        )
        == 0,
    )
    b.close()
    b, p, e3 = start(pw, init="window.__withagents = 2;")
    p.keyboard.press("Control+Alt+i")
    W()
    ok("一个都没装时，当场就能装", "直接在这里和 AI 对话" in text() and p.locator(".arow").count() == 4, text())
    p.click('.arow:has-text("Claude Agent") button:has-text("安装")')
    p.wait_for_selector(".agents button")
    ok("装完马上能开聊", p.locator(".agents button").count() == 1 and p.locator(".cbox textarea").is_visible())
    b.close()
    # DeepSeek 的选项名写死成中文，英文界面里要换成英文；没配密钥时给登录按钮，也看得到它的原话
    old = "window.__chats = [{id:'c1',agent:'deepseek-acp',title:'x',issue:null,created:1,updated:2,session:'s',turns:1}]; window.__agents = [{id:'deepseek-acp',name:'DeepSeek Harness',description:'',website:'',icon:'',source:'registry',installed:{how:'system',version:'',path:'x'},latest:'0.14.0',needs:'',enabled:true,env:[],command:'',args:[]}];"
    b, p, e4 = start(pw, init=old, lang="en")
    p.keyboard.press("Control+Alt+i")
    W()
    if p.locator(".crowline").count():
        p.locator(".crowline").first.click()
        W()
    ev(
        p,
        """window.__agent('c1', {k:'state',state:'ready',how:'new'}, {k:'opts',options:[
          {id:'mode',name:'模式',category:'mode',type:'select',currentValue:'default',options:[{value:'default',name:'常规'},{value:'plan',name:'计划'}]},
          {id:'model',name:'模型',category:'model',type:'select',currentValue:'deepseek-flash',options:[{value:'my-model',name:'我的模型'}]},
          {id:'reasoning',name:'推理档位',category:'thought_level',type:'select',currentValue:'high',options:[{value:'off',name:'关闭'},{value:'high',name:'高'}]},
          {id:'sandbox',name:'文件权限',category:'mode',type:'select',currentValue:'workspace-write',options:[{value:'workspace-write',name:'可写工作区'}]}]})""",
    )
    W()
    picks = p.locator(".cpick").all_inner_texts()
    ok(
        "选项多时底栏不重叠、模型名看得到",
        ev(
            p,
            """(() => { const r = [...document.querySelectorAll('.crow > .ib, .cpick, .gauge:not([hidden]), .cgo')].map(n => n.getBoundingClientRect());
              return r.some((a, i) => r.some((b, j) => i < j && a.left < b.right - 1 && b.left < a.right - 1 && a.top < b.bottom - 1 && b.top < a.bottom - 1))
                || document.querySelector('.cpick.wide > span').offsetWidth < 40 || document.querySelector('.cpicks').offsetHeight > 34; })()""",
        )
        is False,
    )
    ok("DeepSeek 的选项跟着界面语言", picks == ["Normal", "This project", "deepseek-flash", "High"], str(picks))
    ev(
        p,
        """window.__agent('c1', {k:'state',state:'closed',auth:true,code:-32000,text:'no API key for provider route',
          methods:[{id:'terminal',type:'terminal',name:'在终端里登录',args:['--setup']}]})""",
    )
    W()
    stop = p.inner_text(".cstop")
    ok("没配密钥时能去登录，也看得到原话", "Enter key in terminal" in stop and "no API key" in stop, stop)
    ev(
        p,
        """window.__agent('c1', {k:'user',blocks:[{type:'text',text:'hi'}]}, {k:'turn',state:'start'}, {k:'turn',state:'end',stop:'error',error:{text:'no API key for x',auth:true}},
          {k:'state',state:'closed',auth:true,code:-32000,text:'no API key for x',methods:[]})""",
    )
    W()
    room = p.inner_text(".croom")
    ok("要登录时只出一张卡，报错不写两遍", room.count("no API key") == 1 and "false" not in room and not p.locator(".twrong").count(), room)
    return b, e + e2 + e3 + e4


def trust(pw):  # 每次问我 / 全部允许，和右栏的宽窄
    b, p, e = start(pw, init=TOOLS + talks.INIT)
    W = lambda t=250: p.wait_for_timeout(t)
    push = lambda *es, c="t1": ev(p, f"window.__agent({json.dumps(c)}, ...{json.dumps(es)})")
    p.keyboard.press("Control+Alt+i")
    W()
    p.click('#panel .crowline:has-text("风扇")')
    W()
    now = lambda: p.inner_text(".ctrust").strip()
    ok("默认每次都问", now() == "每次问我" and not p.locator(".ctrust.open").count())
    push({"k": "user", "blocks": [{"type": "text", "text": "推上去"}]}, {"k": "turn", "state": "start"}, MAY)
    W()
    ok("要动手时先问", p.locator("section.ask").count() == 1)
    p.click(".ctrust")
    p.click('#menu button:has-text("全部允许")')
    W(500)
    ok("改成全部允许，按 Agent 记", calls(p, "acp_trust") == [{"id": "claude-acp", "on": True}] and now() == "全部允许", str(calls(p, "acp_trust")))
    ok("正等着的那件也一起放行", not p.locator("section.ask").count())
    call = {"toolCallId": "auto1", "kind": "delete", "title": "old.log", "status": "pending", "rawInput": {"path": "old.log"}}
    push({"k": "auto", "req": "r8", "call": call, "option": {"optionId": "y", "name": "Yes", "kind": "allow_once"}})
    W()
    p.locator('.phead:has-text("old.log")').last.click()
    W()
    ok("替你点头的那步留了记录，不弹卡片", "自动允许" in p.inner_text(".pline .tauto") and not p.locator("section.ask").count())
    push(FORM)
    W()
    ok("它提的问题照样问", "它有问题问你" in p.inner_text("section.ask"))
    p.click("section.ask .no")
    W()
    p.click('#panel [title="所有对话"]')
    W()
    ok("新开对话时也看得到，跟着选的 Agent 变", now() == "全部允许")
    p.click('.agents button:has-text("Google Antigravity")')
    W()
    ok("别的 Agent 不受影响", now() == "每次问我")
    # 宽窄：拖多宽就是多宽，两种视角各记各的
    wide = lambda: ev(p, "document.querySelector('#panel').offsetWidth + document.querySelector('#rail').offsetWidth")
    ok("右栏默认够宽", wide() >= 540, str(wide()))
    x, y = mid(p, "#split")
    drag(p, (x, y), (x - 200, y))
    a = wide()
    drag(p, mid(p, "#split"), (100, y))
    ok("能一直拖到中间只剩 360", a >= 740 and ev(p, "document.querySelector('#view').offsetWidth") in range(350, 372), f"{a}")
    w = wide()
    p.click('#seg button:has-text("AI")')
    W(400)
    ok("整页对话时右栏让出地方", wide() <= 390, str(wide()))
    p.click('#seg button:has-text("画布")')
    W(400)
    ok("回来还是原来拖的宽度", wide() == w, f"{wide()} {w}")
    p.click('#rail [title="概览"]')
    W(400)
    ok("别的栏目还是原来的宽度，不挤中间", wide() == 438, str(wide()))
    p.reload()
    p.wait_for_selector("body.ready")
    W(400)
    p.click('#rail [title^="和 AI 对话"]')
    W(400)
    ok("重开也记得", wide() == w, f"{wide()} {w}")
    return b, e


def talk(pw):  # AI 视角：对话列表、标签页、正文、分叉、改了重问、导入
    b, p, e = start(pw, init=TOOLS + talks.INIT)
    W = lambda t=250: p.wait_for_timeout(t)
    push = lambda c, *es: ev(p, f"window.__agent({json.dumps(c)}, ...{json.dumps(es)})")
    names = lambda: [" ".join(x.split()) for x in p.locator(".talks .block > button").all_inner_texts()]
    row = lambda i: p.locator(f".convo[data-id={i}]").first
    tabs = lambda: [x.strip() for x in p.locator("#bar .tab[data-id]").all_inner_texts()]
    ink = lambda sel: ev(p, f"document.querySelector({json.dumps(sel)}).shadowRoot.querySelector('.in').innerText")
    p.keyboard.press("Control+4")
    W()
    ok("Ctrl+4 进 AI 视角，左边是全部对话", p.locator(".convo").count() == 8 and p.locator(".lobby.mid").count() == 1)
    heads = names()
    ok(
        "置顶的在最上面，其余按时间分",
        heads[0] == "置顶的 1" and any(x.startswith("今天") for x in heads) and heads[-1].startswith("前 30 天"),
        str(heads),
    )
    ok("没看过的回答有蓝点", row("t2").locator(".cmood[data-m=new]").count() == 1 and row("t3").locator(".cmood[data-m=done]").count() == 1)
    ok(
        "每一行都露全，没有被裁掉",
        ev(
            p,
            "[...document.querySelectorAll('.convo')].every(n => n.closest('.wrap').getBoundingClientRect().bottom >= n.getBoundingClientRect().bottom - 0.5)",
        ),
    )
    # 正文
    row("t1").click()
    W(400)
    ok("点一下在中间打开，标签页多一个", tabs() == ["风扇在设定温度附近来回开关"] and p.locator(".round").count() == 2)
    head = p.locator(".whead").first.inner_text()
    ok(
        "过程收成一行，数得对",
        "做了 11 步" in head and "4 条命令" in head and "3 次编辑" in head and "读了 3 个文件" in head and "1 个子 Agent" in head,
        head,
    )
    ok("失败过又修好的会说明", "1 次失败，后来好了" in p.locator(".wbad").first.inner_text())
    p.locator(".wbad").first.click()
    W(400)
    ok("点失败直接跳到那一步", p.locator(".act.lit").count() == 1 and "cmake --build build" in p.locator(".act.lit").inner_text())
    rows = [" ".join(t.split()) for t in p.locator(".round").first.locator(".pline:not(.pline .pline) > .act > .phead").all_inner_texts()]
    ok(
        "连着看的、连着跑的各收成一行",
        "查看 2 个文件，1 次查找" in rows and "运行了 3 条命令 17 秒" in rows and any(x.startswith("子 Agent") for x in rows),
        str(rows),
    )
    p.locator('.phead:has-text("运行了 3 条命令")').click()
    W(120)
    ok(
        "grep 没找到不算失败",
        "没找到" in p.locator('.phead:has-text("grep -rn")').inner_text() and p.locator('.prow.bad:has-text("grep -rn")').count() == 0,
    )
    p.locator('.phead:has-text("ctest")').last.click()
    W(120)
    ok(
        "命令输出里的颜色码去掉了",
        "100% tests passed" in p.inner_text(".tterm >> nth=-1") and "[32m" not in p.inner_text(".tterm >> nth=-1"),
    )
    ok(
        "压缩过上下文会标出来",
        "152k → 21k" in p.inner_text(".round >> nth=1") or "压缩过了" in ev(p, "document.querySelectorAll('.round')[1].textContent"),
    )
    bad = p.inner_text(".twrong")
    ok("出错说人话，给下一步", "它的服务暂时不可用" in bad and "再试一次" in bad and "Overloaded" not in bad, bad)
    ok(
        "每轮写明模型、用量、时间",
        "Opus 5.6" in p.locator(".tfoot").first.inner_text() and "48.3k tokens" in p.locator(".tfoot").first.inner_text(),
    )
    side = p.inner_text(".cinfo")
    ok(
        "右栏是这个对话的底细",
        "95.9k" in side and "它改过的文件" in side and "climate.cpp" in side and "24%" in side and "1:14" in side,
        side[:300],
    )
    # 图
    row("t2").click()
    p.wait_for_function(
        "[...document.querySelectorAll('.final .rich')].some(r => r.shadowRoot.querySelector('.chart img'))", polling=100, timeout=20000
    )
    ok(
        "流程图画出来；写错的留源码并说原因",
        ev(
            p,
            "(() => { const c = [...document.querySelector('.final .rich').shadowRoot.querySelectorAll('.chart')]; return c.length === 2 && c[0].querySelector('img').naturalWidth > 100 && !c[0].classList.contains('src'); })()",
        ),
    )
    p.wait_for_function(
        "document.querySelector('.final .rich').shadowRoot.querySelectorAll('.chart')[1].querySelector('.tip').hidden === false",
        polling=100,
    )
    ok("打开看过就不算新的了", row("t2").locator(".cmood[data-m=new]").count() == 0 and len(tabs()) == 2)
    # 接着说：还是这个对话，不新开
    n = len(calls(p, "chat_new"))
    p.fill(".cbox textarea", "窗口改成 8")
    p.keyboard.press("Enter")
    W()
    ok("旧对话里接着说，发到这个对话", calls(p, "chat_send")[-1]["id"] == "t2" and len(calls(p, "chat_new")) == n)
    ok("正在做的排到上面单独一组", "正在做 1" in names() and row("t2").locator(".cmood[data-m=busy]").count() == 1, str(names()))
    # 排队：改、插队、不要
    for t in ("第一句", "第二句", "第三句"):
        p.fill(".cbox textarea", t)
        p.keyboard.press("Enter")
        W(60)
    ok("忙的时候接着写会排队", [x.strip() for x in p.locator(".qrow span").all_inner_texts()] == ["第一句", "第二句", "第三句"])
    x, y = mid(p, ".qrow >> nth=0 >> span")
    drag(p, mid(p, ".qrow >> nth=2 >> span"), (x, y - 5))
    W(300)
    line = [x.strip() for x in p.locator(".qrow[data-key] span").all_inner_texts()]
    ok("排队的顺序能拖", line == ["第三句", "第一句", "第二句"] and not p.locator(".qrow.held").count(), str(line))
    x, y = mid(p, ".qrow >> nth=2 >> span")
    drag(p, mid(p, ".qrow >> nth=0 >> span"), (x, y + 5))
    W(300)
    p.locator(".qrow").nth(0).locator('[aria-label="拿回来改"]').click()
    W(60)
    ok("排着的话能拿回来改", p.input_value(".cbox textarea") == "第一句" and p.locator(".qrow:not([inert])").count() == 2)
    p.fill(".cbox textarea", "")
    p.locator(".qrow:not([inert])").nth(0).locator('[aria-label="不发了"]').click()
    W(200)
    p.locator(".qrow").nth(0).locator('[aria-label^="停下手上的"]').click()
    W(300)
    ok(
        "马上发：先停下，再发这一句",
        len(calls(p, "chat_cancel")) == 1 and calls(p, "chat_send")[-1]["blocks"][0]["text"] == "第三句" and not p.locator(".qrow").count(),
    )
    push("t2", MAY)
    W()
    ok(
        "等你回答时标签和列表都变红",
        p.locator("#bar .cmood[data-m=ask]").count() == 1 and row("t2").locator(".cmood[data-m=ask]").count() == 1,
    )
    p.click('.askrow button:has-text("允许这一次")')
    push("t2", said("改好了。", "m9"), {"k": "turn", "state": "end", "stop": "end_turn", "error": None})
    W(300)
    ok("做完回到“等你看”", "等你看" in p.inner_text(".cstate"))
    # 管理
    row("t5").hover()
    row("t5").locator(".tgo").nth(0).click()
    W(300)
    ok("悬停就能置顶", names()[0] == "置顶的 2" and calls(p, "chat_mark")[-1]["change"] == {"pinned": True})
    row("t5").hover()
    row("t5").locator(".tgo").nth(1).click()
    W()
    ok(
        "悬停就能标完成",
        calls(p, "chat_mark")[-1]["change"] == {"status": "done"} and row("t5").locator(".cmood[data-m=done]").count() == 1,
    )
    row("t6").focus()
    p.keyboard.press("F2")
    p.fill(".convo .retitle", "接线表")
    p.keyboard.press("Enter")
    W()
    ok("F2 改名", calls(p, "chat_rename")[-1]["title"] == "接线表" and "接线表" in row("t6").inner_text())
    # 菜单开着的时候列表刷新了，也要改得成
    row("t6").click(button="right")
    ev(p, "document.querySelector('.convo[data-id=t6]').old = true")
    ev(p, "window.__agent('t1', {k: 'turn', state: 'start'})")
    W(300)
    fresh = not ev(p, "!!document.querySelector('.convo[data-id=t6]').old")
    p.click('#menu button:has(b:text-is("改名字"))')
    ok("菜单开着时列表刷新，照样能改名", fresh and p.locator(".convo[data-id=t6] .retitle").count() == 1, str(fresh))
    p.keyboard.press("Escape")
    ev(p, "window.__agent('t1', {k: 'turn', state: 'end', reason: 'end_turn'})")
    W(300)
    p.click('[aria-label="分组和排序"]')
    p.click('#menu button:has-text("按 Agent")')
    W()
    ok(
        "能按 Agent 分组",
        any(x.startswith("Claude Agent") for x in names()) and any(x.startswith("Google Antigravity") for x in names()),
        str(names()),
    )
    p.click('[aria-label="分组和排序"]')
    p.click('#menu button:has-text("显示已完成")')
    W()
    ok("能藏起已完成的，置顶的不藏", p.locator(".convo").count() == 4 and row("t3").count() == 1, str(p.locator(".convo").count()))
    p.click('[aria-label="分组和排序"]')
    p.click('#menu button:has-text("显示已完成")')
    p.fill(".talks header input", "kGap")
    p.wait_for_selector(".convo .hit")
    ok("内容里的字也搜得到，标出来", "kGap" in p.inner_text(".convo .hit mark") and "内容里有 1" in names())
    p.click(".convo:has(.hit)")
    W(600)
    ok("点搜到的，跳到那一轮", p.locator(".lit").count() >= 1 and p.locator(".tab.on").inner_text().strip().startswith("风扇"))
    p.focus(".talks header input")
    p.keyboard.press("Escape")
    W()
    ok("Esc 清掉搜索", p.input_value(".talks header input") == "" and p.locator(".convo").count() == 8)
    # 分叉、改了重问
    p.locator('.round >> nth=0 >> .tfoot [aria-label="从这里分出一个新对话"]').click()
    W(500)
    f = calls(p, "chat_fork")[-1]
    ok(
        "从某一轮分出去，新对话接着打开",
        (f["id"], f["turn"]) == ("t1", 0) and p.locator(".round").count() == 1 and "从哪分来" in p.inner_text(".cinfo"),
        str(f),
    )
    row("t1").click()
    W(300)
    p.locator(".said").last.hover()
    p.locator('.said >> nth=-1 >> [aria-label^="改一改重新问"]').click()
    W()
    ok(
        "改以前的话：先说清楚会分出新对话",
        "改第 2 句" in p.inner_text(".rewrite") and p.input_value(".cbox textarea") == "再加一个手动模式",
    )
    p.fill(".cbox textarea", "再加一个定时模式")
    p.keyboard.press("Enter")
    W(500)
    f, x = calls(p, "chat_fork")[-1], calls(p, "chat_send")[-1]
    ok(
        "改完发到新对话，原来的不动",
        f["turn"] == 0
        and x["id"] != "t1"
        and x["blocks"][0]["text"] == "再加一个定时模式"
        and ev(p, "window.__logs.t1.filter(e => e.k === 'user').length") == 2,
    )
    push(x["id"], {"k": "turn", "state": "end", "stop": "end_turn", "error": None})
    # 选中引用
    row("t1").click()
    W(400)
    ev(
        p,
        """(() => { const r = document.querySelector('.final .rich').shadowRoot, t = r.querySelector('p'), g = document.createRange(); g.selectNodeContents(t);
          const s = (r.getSelection ? r : document).getSelection(); s.removeAllRanges(); s.addRange(g);
          t.dispatchEvent(new PointerEvent('pointerup', {bubbles: true, composed: true})); })()""",
    )
    W(200)
    p.click('.selbar button:has-text("引用着问")')
    ok("选中一段能引用着问", p.input_value(".cbox textarea").startswith("> 修好了"), p.input_value(".cbox textarea")[:60])
    p.fill(".cbox textarea", "写到一半")
    W(400)
    # 标签页
    n = len(tabs())
    old, x, y = tabs(), *mid(p, "#bar .tab[data-id] >> nth=0")
    drag(p, mid(p, "#bar .tab[data-id] >> nth=1"), (x - 20, y))
    W(300)
    ok("标签能拖着换位置", tabs()[:2] == [old[1], old[0]], f"{old} → {tabs()}")
    row("t1").click()
    W(300)
    p.keyboard.press("Control+w")
    W(300)
    ok("Ctrl+W 关标签，对话还在", len(tabs()) == n - 1 and row("t1").count() == 1)
    row("t1").click()
    W(300)
    ok("没发出去的话留着", p.input_value(".cbox textarea") == "写到一半")
    p.fill(".cbox textarea", "")
    # 放到右栏、再放回来
    p.click('.cinfo button:has-text("放到右栏")')
    W(500)
    ok("放到右栏：回到画布，对话在右边", p.locator(".aichat .round").count() == 2 and p.locator("#views").is_visible())
    p.click('.aichat [aria-label="放到中间，用 AI 视角看"]')
    W(500)
    ok("再放回中间", p.locator(".croom.mid .round").count() == 2 and not p.locator(".aichat").count())
    # 导入
    p.click("#bar .tab.add")
    W()
    p.click(".cbring")
    p.wait_for_selector(".blist label")
    ok("列出这个 Agent 以前的会话，没名字的也列", p.locator(".blist label").count() == 3 and "没有名字" in p.inner_text(".blist"))
    p.keyboard.press("Escape")
    p.wait_for_selector("dialog", state="detached")
    p.click(".cbring")
    p.wait_for_selector(".blist label")
    p.fill('dialog input[type="text"]', "日志")
    W(100)
    ok("会话多时能按名字找", p.locator(".blist label:visible").count() == 1)
    p.fill('dialog input[type="text"]', "")
    ev(p, "window.__badimport = 's2'")
    p.locator(".blist label").nth(0).click()
    p.locator(".blist label").nth(1).click()
    p.click("dialog button.main")
    p.wait_for_selector("dialog", state="detached")
    W()
    ok(
        "拿进来的能打开，没成的说原因",
        "1 个拿进来了，1 个没成" in p.inner_text("#toasts") and p.locator('.convo:has-text("修好温控的抖动")').count() == 1,
        p.inner_text("#toasts"),
    )
    b.close()
    # 重开：标签页还在；删掉正开着的，换到旁边那个；一个对话都没有时
    b, p, e2 = start(
        pw,
        init=TOOLS + talks.INIT + "localStorage.setItem('vibec:talktabs:D:/demo/greenhouse', JSON.stringify(['t1','t2']));",
        size=(1040, 700),
    )
    p.keyboard.press("Control+4")
    W()
    ok("重开以后标签页还在", len(p.locator("#bar .tab[data-id]").all()) == 2)
    row("t1").click()
    W(400)
    p.locator(".whead").first.click()
    W(300)
    wide = "(sel) => [...document.querySelectorAll(sel + ' *')].filter(n => n.offsetParent && n.getBoundingClientRect().right > document.querySelector(sel).getBoundingClientRect().right + 1 && !n.closest('.tdiff,.tterm,pre,.strip')).length"
    row("t1").click(button="right")
    p.click('#menu button:has-text("删除")')
    p.click("dialog button.main")
    W(400)
    ok(
        "删掉正开着的对话，换到旁边那个标签",
        tabs() == ["给传感器读数加滤波"] and p.locator(".tab.on").count() == 1 and p.locator(".convo").count() == 7,
        str(tabs()),
    )
    row("t2").click()
    ok("窄窗里正文、列表、右栏都不撑破", [p.evaluate(wide, x) for x in (".croom.mid", ".talks", ".cinfo")] == [0, 0, 0])
    # 跟着最新的一句走：往上翻就不拽，回到底部接着跟
    gap = lambda: ev(
        p,
        "(() => { const l = document.querySelector('.croom.mid .clist'); return Math.round(l.scrollHeight - l.scrollTop - l.clientHeight) })()",
    )
    more = lambda k: push("t2", said("\n\n".join(f"第 {i} 段" for i in range(30)), f"tail{k}"))
    push("t2", {"k": "user", "blocks": [{"type": "text", "text": "说长一点"}]}, {"k": "turn", "state": "start"})
    more(1)
    W(500)
    ok("新的话一直贴在最下面", gap() < 5, str(gap()))
    p.locator(".croom.mid .clist").hover()
    p.mouse.wheel(0, -400)
    W(300)
    seen = ev(p, "document.querySelector('.croom.mid .clist').scrollTop")
    more(2)
    W(500)
    ok(
        "往上翻着看，不会被拽回去",
        gap() > 400 and abs(ev(p, "document.querySelector('.croom.mid .clist').scrollTop") - seen) < 2,
        str(gap()),
    )
    ev(p, "document.querySelector('.croom.mid .clist').scrollTop = 1e7")
    W(200)
    more(3)
    W(500)
    ok("回到底部又接着跟", gap() < 5, str(gap()))
    return b, e + e2


def say(x, lang="zh"):
    return (
        x[lang]
        if isinstance(x, dict) and set(x) == {"zh", "en"}
        else {k: say(v, lang) for k, v in x.items()}
        if isinstance(x, dict)
        else [say(v, lang) for v in x]
        if isinstance(x, list)
        else x
    )


def serve(p):  # 用真的 SDK 和示例插件，代替后台的 vibec-plugin 协议
    def go(route):
        path = route.request.url.split("vibec-plugin.localhost/")[1].split("?")[0]
        head = {"access-control-allow-origin": "*"}
        A = ROOT / "src-tauri" / "assets"
        if path.endswith("/__main__"):
            return route.fulfill(
                content_type="text/html",
                headers=head,
                body='<script src="/_vibec/sdk.js"></script><script type="module" src="main.js"></script>',
            )
        f = {"_vibec/sdk.js": A / "plugin-sdk.js", "_vibec/ui.css": A / "plugin-ui.css"}.get(path) or PLUG / path.split("/", 1)[1]
        route.fulfill(content_type=MIME[f.suffix], headers=head, body=f.read_bytes())

    p.context.route("**://vibec-plugin.localhost/**", go)


def plug(pw):  # 插件：装、用、权限、停、卸载
    m = say(json.loads((PLUG / "plugin.json").read_text(encoding="utf-8")))
    b, p, e = start(
        pw,
        init=f"window.__pack = {json.dumps(m)}; window.__disk = {{'src/main.cpp': 'int main() {{\\n  // TODO: 处理退出\\n}}', 'README.md': 'FIXME 补说明'}};",
    )
    serve(p)
    W = lambda t=300: p.wait_for_timeout(t)
    p.keyboard.press("Control+Shift+P")
    W(100)
    p.keyboard.type("管理插件")
    p.keyboard.press("Enter")
    W()
    ok("命令面板能打开插件页", "自带的" in p.inner_text(".setbody"))
    add = lambda: (p.click('button:has-text("安装插件")'), W(150), p.click('#menu button:has-text("从文件夹")'), W(400))
    add()
    ok("装之前列出权限", "读这个项目里的文件" in p.inner_text(".plugask") and "没有核实" in p.inner_text(".plugask"))
    p.click('.plugask button:has-text("取消")')
    W()
    ok("取消就不装", not calls(p, "plugin_install"))
    add()
    p.click(".plugask button.main")
    W(500)
    ok("装好了", calls(p, "plugin_install")[0]["permissions"] == ["project.read"] and "TODO 清单" in p.inner_text(".plugs"))
    p.click('.setnav button:has-text("外观")')
    W()
    p.click('.looks button:has-text("松林")')
    W()
    ok("插件带的配色能用", ev(p, "getComputedStyle(document.body).getPropertyValue('--accent').trim()") == "#2f7d46")
    p.click('.looks button:has-text("浅色")')
    W()
    p.keyboard.press("Escape")
    W(400)
    p.click('#rail [title="TODO 清单"]')
    f = p.frame_locator(".pluginframe")
    f.locator("#list button").first.wait_for(timeout=6000)
    ok(
        "插件面板读到了项目里的 TODO",
        f.locator("#list button").count() == 2 and "处理退出" in f.locator("#list").inner_text(),
        f.locator("#list").inner_text(),
    )
    f.locator('#list button:has-text("处理退出")').click()
    W(500)
    ok("跳过去以后插件面板还开着", p.locator(".pluginframe").count() == 1)
    ok("在插件里点一下跳到文件", "main.cpp" in p.inner_text(".tab.on") and "行 2" in p.inner_text("#ebar"), p.inner_text("#ebar"))
    fr = next(x for x in p.frames if x.url.endswith("panel.html"))
    no = lambda js: fr.evaluate(f"async () => {{ try {{ await {js}; return 'ok'; }} catch (x) {{ return x.message; }} }}")
    ok(
        "没给的权限用不了",
        all(
            "not granted" in no(j)
            for j in (
                "vibec.project.write('a', 'b', '')",
                "vibec.git.status()",
                "vibec.terminal.open({})",
                "vibec.canvas.get()",
                "vibec.issues.list()",
                "vibec.clipboard.write('x')",
            )
        ),
        no("vibec.git.status()"),
    )
    ok(
        "读不到项目外面和 .git",
        all(
            "Not a project path" in no(f"vibec.project.read('{x}')")
            for x in ("../secret", "C:/Windows/win.ini", "/etc/passwd", ".git/config", ".vibec/canvas.json")
        ),
    )
    ok(
        "碰不到界面和后台",
        fr.evaluate(
            "() => { let r = []; try { parent.document.title; r.push('dom') } catch (e) {} try { localStorage.length; r.push('storage') } catch (e) {} if (window.__TAURI_INTERNALS__?.invoke && location.host !== 'vibec-plugin.localhost') r.push('ipc'); return r.length }"
        )
        == 0,
    )
    f.locator("#title").click()
    p.keyboard.press("Control+Shift+P")
    W(200)
    ok("焦点在插件里，客户端快捷键照样能用", p.locator("#search").count() == 1)
    p.keyboard.type("数一数")
    W(150)
    p.keyboard.press("Enter")
    p.wait_for_selector('.toast:has-text("还有 2 处")')
    ok("插件的命令能用", True)
    p.keyboard.press("Control+Shift+P")
    W(100)
    p.keyboard.type("管理插件")
    p.keyboard.press("Enter")
    W()
    p.locator(".plug input[type=text]").fill("FIXME")
    p.locator(".plug input[type=text]").blur()
    W(500)
    p.keyboard.press("Escape")
    W(600)
    ok("改插件设置马上生效", p.frame_locator(".pluginframe").locator("#list button").count() == 1)
    p.keyboard.press("Control+Shift+P")
    W(100)
    p.keyboard.type("管理插件")
    p.keyboard.press("Enter")
    W()
    p.click(".plug .switch")
    W(400)
    ok("停用后面板和命令都收走", p.locator('#rail [title="TODO 清单"]').count() == 0 and p.locator(".pluginframe").count() == 0)
    p.click(".plug .switch")
    W(400)
    ok("再打开就回来", p.locator('#rail [title="TODO 清单"]').count() == 1)
    p.locator('.setcard:has-text("自带的") .switch').first.click()
    W()
    ok(
        "自带的终端也能关",
        p.locator('#rail [title="远程连接"]').count() == 0 and p.locator('#right [title^="终端"]').count() == 0,
        p.locator("#right").inner_html()[:400],
    )
    p.click('.plug button:has-text("卸载")')
    W(200)
    p.click("dialog button.main")
    W(400)
    ok("卸载", p.locator(".plug").count() == 0 and calls(p, "plugin_uninstall")[0]["id"] == "vibec.todo-list")
    return b, e


HAN = "(() => { const out = [], w = document.createTreeWalker(document.body, 4), han = /[\\u4e00-\\u9fff]/; while (w.nextNode()) { const n = w.currentNode, e = n.parentElement; if (han.test(n.data) && e.offsetParent && !e.closest('script,style,.xterm')) out.push(n.data.trim().slice(0, 40)); } for (const e of document.querySelectorAll('[title],[aria-label],[placeholder]')) if (e.offsetParent) for (const k of ['title', 'aria-label', 'placeholder']) if (han.test(e.getAttribute(k) || '')) out.push(k + '=' + e.getAttribute(k).slice(0, 40)); return out; })()"


def english(pw):  # 英文界面：不残留中文，不撑破。数据全换成英文，剩下的中文就是漏翻的
    d = json.loads(re.sub(r"[\u4e00-\u9fff\u3000-\u303f\uff00-\uffef]+", "text ", json.dumps(payload(), ensure_ascii=False)))
    left = {}
    old = re.sub(r"[\u4e00-\u9fff\u3000-\u303f\uff00-\uffef]+", "text ", talks.INIT)
    b, p, e = start(
        pw, d, lang="en-US", init=TOOLS + AGENTS + old + "window.__sessions = [['s1', 'Fix jitter', 2], ['s2', '', 30]];", size=(1180, 760)
    )
    W = lambda t=250: p.wait_for_timeout(t)

    def see(where):
        W()
        left.update({where: x} if (x := ev(p, HAN)) else {})
        wide = ev(
            p,
            "[...document.querySelectorAll('button,.tabs *,.setrow b,.pill')].filter(n => n.offsetParent && n.scrollWidth > n.clientWidth + 2 && getComputedStyle(n).overflow === 'visible' && !n.closest('.xterm,.view')).map(n => n.innerText.slice(0, 30))",
        )
        left.update({where + " 撑破": wide} if wide else {})

    see("画布")
    ok(
        "跟着系统用英文",
        p.locator('#seg button:has-text("Canvas")').count() == 1
        and ev(p, "document.documentElement.lang") == "en"
        and ev(p, "window.__lang") == "en",
    )
    for t in ("Git", "Files"):
        p.click(f'#seg button:has-text("{t}")')
        see(t)
    p.keyboard.press("Control+Shift+F")
    p.keyboard.type("photo")
    W(500)
    see("搜索")
    p.keyboard.press("Control+2")
    p.keyboard.press("Control+p")
    see("快速打开")
    p.keyboard.press("Escape")
    p.keyboard.press("Control+Shift+P")
    see("命令面板")
    p.keyboard.press("Escape")
    p.click('.step[data-step="u3"]')
    see("源码")
    p.locator(".chain .item").nth(1).click()
    p.wait_for_selector(".verdict ul")
    see("PR")
    [(p.locator(".tabs button").nth(k).click(), see(f"PR {k}")) for k in range(p.locator(".tabs button").count())]
    p.locator(".issue .item").first.click()
    see("需求")
    [(p.locator(".tabs button").nth(k).click(), see(f"需求 {k}")) for k in range(p.locator(".tabs button").count())]
    p.click("#nav .all")
    see("需求总览")
    p.keyboard.press("Control+n")
    see("新需求")
    p.keyboard.press("Control+Alt+i")
    see("对话")
    p.click(".agents button >> nth=0")
    p.keyboard.type("hello")
    p.keyboard.press("Enter")
    W()
    ev(p, f"window.__agent(window.__chats.at(-1).id, ...{json.dumps([used('t1', 'execute', 'make', 'failed'), MAY])})")
    see("对话中")
    p.click(".askrow button.main")
    p.keyboard.press("Control+4")
    see("AI 视角")
    p.locator(".convo[data-id=t1]").click()
    W(400)
    p.locator(".whead").first.click()
    [(x.click(), W(60)) for x in p.locator(".round >> nth=0 >> .pline:not(.pline .pline) > .act > .phead").all()]
    see("对话正文")
    p.click(".gauge")
    see("用量")
    p.keyboard.press("Escape")
    p.click(".crow .ib >> nth=0")
    see("附件")
    p.keyboard.press("Escape")
    p.click('.talks [aria-label="Group and sort"]')
    see("筛选")
    p.keyboard.press("Escape")
    p.locator(".convo[data-id=t2]").click(button="right")
    see("右键")
    p.keyboard.press("Escape")
    p.click("#bar .tab.add")
    see("新开页")
    p.click(".cbring")
    p.wait_for_selector(".blist label")
    see("拿进会话")
    p.keyboard.press("Escape")
    p.keyboard.press("Control+`")
    W(500)
    see("终端")
    p.click(".dtools .ib")
    see("加号")
    p.keyboard.press("Escape")
    p.keyboard.press("Control+,")
    for k in range(p.locator(".setnav button").count()):
        p.locator(".setnav button").nth(k).click()
        see(f"设置 {k}")
    ok("没有残留中文，没有撑破", not left, json.dumps(left, ensure_ascii=False)[:1500])
    p.locator(".setnav button").first.click()
    W()
    p.click('.setpick[aria-label="Language"]')
    W(150)
    p.click('#menu button:has-text("简体中文")')
    W(200)
    ok("有终端开着会先问", "terminals" in p.inner_text("dialog"))
    p.click("dialog button.main")
    p.wait_for_selector('.setpage h1:has-text("外观")', timeout=8000)
    W(300)
    ok("切回中文，还停在设置页", "外观" in p.inner_text(".setpage h1") and ev(p, "window.__lang") == "zh")
    return b, e


def first(pw):  # 第一次用、更新、报错记录
    b, p, e = start(
        pw, recent=False, init="window.__nogit = 1; window.__fresh = {version: '9.9.9', notes: '## 新功能\\n- 更快', date: ''};"
    )
    W = lambda t=300: p.wait_for_timeout(t)
    W()
    t = p.inner_text("#page")
    ok("首次打开讲清三件事", all(x in t for x in ("打开文件夹", "看看示例工程", "画", "交", "审")))
    ok("没装 Git 会提醒", "没找到 Git" in p.inner_text("#notice"))
    p.keyboard.press("Control+Shift+P")
    W(100)
    ok("没开项目也能用命令面板", "打开项目文件夹" in p.inner_text("#search"))
    p.keyboard.press("Escape")
    p.wait_for_selector('.toast:has-text("9.9.9")', timeout=9000)
    ok("有新版本会提醒", True)
    p.click('.toast button:has-text("更新")')
    W(500)
    ok("点一下就更新", len(calls(p, "update_install")) == 1)
    p.click('button:has-text("看看示例工程")')
    W(600)
    ok("示例工程一点就开", ev(p, "!document.body.classList.contains('alone')") and title(p) != "", title(p))
    ev(p, "() => { setTimeout(() => { throw new Error('boom') }) }")
    W()
    ok("界面报错会记进日志", any("boom" in x for x in ev(p, "window.__logged || []")))
    e[:] = [x for x in e if "boom" not in x]
    b.close()
    # 窄窗口里等 AI 画：画好以后自动出现，而且能看见全图
    d = payload()
    done, d["graph"] = d["graph"], {"project": "greenhouse", "root": "", "functions": []}
    b, p, e2 = start(pw, d, size=(1080, 640))
    ok("还没画布时等着", "还没有画布" in p.inner_text("#page"))
    p.evaluate("g => { window.__d.graph = g; window.__bump('canvas'); }", done)
    p.wait_for_selector(".fn")
    p.wait_for_timeout(600)
    out = ev(
        p,
        "() => { const v = document.querySelector('#view').getBoundingClientRect(); return [...document.querySelectorAll('.fn')].filter(f => { const r = f.getBoundingClientRect(); return r.right > v.right || r.left < v.left || r.bottom > v.bottom || r.top < v.top; }).length; }",
    )
    ok("AI 第一次画完，全图都看得见", out == 0, str(out))
    return b, e + e2


GROUPS = {
    f.__name__: f
    for f in (
        edit,
        code,
        views,
        review,
        merge,
        compose,
        commit,
        size,
        side,
        tabs,
        motion,
        agent,
        cover,
        rich,
        uat,
        needs,
        segment,
        files,
        hunt,
        write,
        prefs,
        term,
        chat,
        trust,
        talk,
        plug,
        english,
        first,
    )
}
if len(sys.argv) != 2:
    want = sys.argv[1:] or list(GROUPS)
    bad = 0

    def one(g):
        q = subprocess.run([sys.executable, __file__, g], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=170)
        return g, q.returncode, q.stdout.decode("utf-8", "replace").rstrip()

    # 几个核就同时跑几组：开太多浏览器，慢机器上页面会迟迟打不开
    with ThreadPoolExecutor(min(9, max(2, os.cpu_count() or 2))) as pool:
        for batch in ([g for g in want if g != "motion"], [g for g in want if g == "motion"]):  # 量动画要等别的跑完，机器忙的时候量不准
            for g, code, out in pool.map(one, batch):
                print(g + "\n" + out, flush=True)
                bad |= code
    sys.exit(bad)
with sync_playwright() as pw:
    b, e = GROUPS[sys.argv[1]](pw)
    ok("页面没有报错", not e, str(e[:3]))
    b.close()
sys.exit(bool(BAD))
