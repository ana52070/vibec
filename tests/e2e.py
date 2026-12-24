"""真客户端走一遍完整流程：开真的 exe 和真的 Git 仓库，脚本扮演 AI，只用提示词里给的命令。
先 npx tauri build --debug --no-bundle，再 python tests/e2e.py target/debug/vibec.exe。全程在系统临时目录里，不碰别的项目。"""

import json, os, re, shutil, subprocess, sys, tempfile, time
from pathlib import Path
from playwright.sync_api import sync_playwright
from client import attach

EXE = Path(sys.argv[1]).resolve()
SHOTS = Path(__file__).parent / "shots"
BAD = []
os.environ["VIBEC_LANG"] = "zh"
T0 = time.time()


def ok(n, c, x=""):
    print(("  通过  " if c else "  失败  ") + n + (f"  {x}" if not c else ""), flush=True)
    c or BAD.append(n)


tmp = Path(tempfile.mkdtemp(prefix="vibec_e2e_"))
repo = tmp / "演示 工程"
(repo / "src").mkdir(parents=True)


def git(*a, cwd=repo):
    return subprocess.run(
        ["git", "-c", "core.quotepath=false", "-C", str(cwd), *a], capture_output=True, text=True, encoding="utf-8", check=True
    ).stdout.strip()


def vbc(*a, cwd=repo, good=True):
    r = subprocess.run([VBC, *map(str, a)], capture_output=True, cwd=cwd)
    t = (r.stdout + r.stderr).decode("utf-8")
    assert (r.returncode == 0) == good, f"vbc {a}\n{t}"
    return t


CPP = """#include <queue>
#include <mutex>
#include <thread>

std::queue<int> tasks;
std::mutex lock_;

void push(int v) {
    std::lock_guard<std::mutex> g(lock_);
    tasks.push(v);
}

void worker() {
    while (true) {
        int v = 0;
        {
            std::lock_guard<std::mutex> g(lock_);
            if (tasks.empty()) continue;
            v = tasks.front();
            tasks.pop();
        }
        (void)v;
    }
}

int helper(int a) { return a + 1; }

int main() {
    std::thread t(worker);
    push(helper(1));
    t.join();
}
"""


def canvas(push_steps, extra=()):
    return {
        "project": "演示",
        "root": "main",
        "functions": [
            {
                "id": "main",
                "title": "main()",
                "file": "src/main.cpp",
                "sig": "int main(",
                "thread": "主线程",
                "steps": [
                    {"id": "m1", "t": "启动后台线程", "m": "std::thread t(worker)", "call": "worker", "rel": "开线程"},
                    {"id": "m2", "t": "放一个任务", "m": "push(", "call": "push"},
                ],
            },
            {"id": "push", "title": "push()", "file": "src/main.cpp", "sig": "void push(int v)", "steps": push_steps},
            {
                "id": "worker",
                "title": "worker()",
                "file": "src/main.cpp",
                "sig": "void worker()",
                "thread": "后台线程",
                "steps": [
                    {
                        "id": "w1",
                        "kind": "loop",
                        "t": "一直循环",
                        "m": "while (true)",
                        "body": [
                            {"id": "w2", "kind": "guard", "t": "有任务？", "no": "否：再等", "m": "if (tasks.empty())"},
                            {"id": "w3", "t": "取出最早的一个", "m": "tasks.front()", "shared": "tasks"},
                            *extra,
                        ],
                    }
                ],
            },
        ],
    }


P2 = {"id": "p2", "t": "放进队列", "c": "tasks.push(v)", "m": "tasks.push(v);", "shared": "tasks"}


def put(root, cpp, cv):
    (root / "src/main.cpp").write_text(cpp, encoding="utf-8", newline="\n")
    (root / ".vibec").mkdir(exist_ok=True)
    (root / ".vibec/canvas.json").write_text(json.dumps(cv, ensure_ascii=False, indent=1), encoding="utf-8")


def desc(title, step, **k):
    p = tmp / "说明.json"
    p.write_text(
        json.dumps(
            {
                "title": title,
                "by": k.pop("by", "claude code"),
                "what": "改了 **"
                + title
                + '**\n\n<div style="display:grid;grid-template-columns:1fr 1fr"><div>改前</div><div>改后 std::queue<int></div></div>',
                "why": "要的",
                "how": "加锁",
                "impact": "没有",
                "verify": "只核对了画布，没编译",
                "asks": [{"ask": "清空旧的", "say": "加在锁里", "step": step}],
                "notes": [],
                "uat": [{"do": "连放两个任务", "see": "只剩**后一个**", "fail": "两个都在"}],
                **k,
            },
            ensure_ascii=False,
        ),
        encoding="utf-8",
    )
    return p


(repo / "src/main.cpp").write_text(CPP, encoding="utf-8", newline="\n")
(repo / "说明.txt").write_text("用户自己没提交的东西\n", encoding="utf-8")
subprocess.run(["git", "init", "-q", "-b", "main", str(repo)], check=True)
git("add", "src")
git("commit", "-q", "-m", "开始")
port = 9333
app = subprocess.Popen(
    [str(EXE)],
    env={
        **os.environ,
        "VIBEC_DEBUG_PORT": str(port),
        "VIBEC_DATA_DIR": str(tmp / "data"),
        "WEBVIEW2_USER_DATA_FOLDER": str(tmp / "webview"),
    },
)
try:
    with sync_playwright() as pw:
        p = attach(pw, port)
        p.set_default_timeout(8000)
        errs = []
        p.on("pageerror", lambda e: errs.append(str(e)))
        p.on("console", lambda m: m.type == "error" and errs.append(m.text))
        HOOK = "window.__real = navigator.clipboard; Object.defineProperty(navigator, 'clipboard', {value: {writeText: async t => { window.__clip = t }}, configurable: true})"
        p.add_init_script(HOOK)
        p.wait_for_selector("body.ready")
        p.evaluate(
            "localStorage.setItem('vibec:prefs', JSON.stringify({lang: 'zh'})); localStorage.setItem('vibec:plugins:off', JSON.stringify(['terminal']))"
        )
        # 这里查的是复制提示词这条路：把本机装着的 Agent 都停用（只写进临时数据目录），哪台电脑上跑都一样
        p.evaluate(
            "async () => { const go = window.__TAURI_INTERNALS__.invoke; for (const a of await go('acp_agents', {refresh: false})) if (a.installed) await go('acp_enable', {id: a.id, on: false}) }"
        )
        p.reload()
        p.wait_for_selector("body.ready")
        ok("真客户端能打开", "打开一个项目" in p.inner_text("#page"))
        p.screenshot(path=str(SHOTS / "real-welcome.png"))
        p.evaluate("r => localStorage.setItem('vibec:recent', JSON.stringify([{root: r, name: '演示 工程'}]))", str(repo))
        p.reload()
        p.wait_for_selector("body.ready")
        p.wait_for_selector("text=还没有画布")

        def until(js):
            for _ in range(80):
                if p.evaluate("() => " + js):
                    return
                p.wait_for_timeout(100)
            raise SystemExit("等不到：" + js)

        clip = lambda: p.evaluate("() => window.__clip")
        title = lambda: p.inner_text("#bar .what")
        shot = lambda n: p.screenshot(path=str(SHOTS / f"real-{n}.png"))
        p.click("text=复制提示词，让 AI 画")
        until("window.__clip")
        t = clip()
        VBC = re.search(r'"([^"]+vbc\.exe)"', t)[1]
        ok("提示词里的命令行真的存在", Path(VBC).exists() and str(repo).replace("\\", "/") in t, t)
        g = vbc("guide")
        ok("规矩能打印，尺度填的是真数字", "怎么拆小 PR" in g and "超过 8 步" in g and "{{" not in g)
        (repo / ".vibec").mkdir()
        bad = canvas([{**P2, "m": "没有这句"}])
        (repo / ".vibec/canvas.json").write_text(json.dumps(bad, ensure_ascii=False), encoding="utf-8")
        ok("画错了 check 会拦", "没有这句" in vbc("check", good=False))
        put(repo, CPP, canvas([P2]))
        vbc("check")
        p.wait_for_selector('.fn[data-fn="push"]')
        until("document.querySelectorAll('.step.lost').length === 0")
        ok("AI 画完自动出现", p.locator(".fn").count() == 3)
        p.wait_for_timeout(300)
        shot("canvas")

        p.dblclick('.fn[data-fn="push"] .step[data-step="p2"]')
        p.keyboard.press("Escape")
        p.click('#view .dock button:has-text("下面加一步")')
        p.keyboard.type("只留最新的一个")
        p.keyboard.press("Enter")
        p.click('#bar button:has-text("变成需求")')
        p.fill(".form textarea", "积压的旧任务没有用。只要最新的")
        p.click("text=提交画布")
        p.wait_for_selector("text=提交画布", state="detached")
        ok(
            "只提交了画布，没带上我的文件",
            "说明.txt" in git("status", "--porcelain")
            and "canvas.json" in git("show", "--name-only", "--format=", "HEAD")
            and "说明.txt" not in git("show", "--name-only", "--format=", "HEAD"),
        )
        before = (git("status", "--porcelain"), git("rev-parse", "HEAD"), (repo / "src/main.cpp").read_bytes())
        p.click("text=建需求，复制提示词")
        p.wait_for_selector("text=需求建好了")
        t = clip()
        ok("需求提示词写清了要改哪", "只留最新的一个" in t and "src/main.cpp:" in t and " start 1" in t, t)
        shot("issue")

        ok("AI 能看到需求", "只留最新的一个" in vbc("issue", 1))
        p.wait_for_selector('#side .t.temp:has-text("积压的旧任务没有用")')
        ok("没起名开不了工", "vbc name 1" in vbc("start", 1, "先清空旧任务", good=False))
        vbc("name", 1, "队列只留最新任务")
        p.wait_for_selector('#side .item:has-text("队列只留最新任务")')
        ok("AI 起的名字自动换上", p.locator("#side .t.temp").count() == 0)
        ok("不说做什么开不了工", "打算做什么" in vbc("start", 1, good=False))
        vbc("start", 1, "先清空旧任务")
        p.wait_for_selector('#side .chain .item:has-text("先清空旧任务")', state="attached")
        ok("在做的 PR 就有名字", True)
        wt = repo / ".vibec/work/1"
        ok("AI 有自己的工作目录", (wt / "src/main.cpp").exists())
        c1 = CPP.replace("    tasks.push(v);", "    while (!tasks.empty()) tasks.pop();\n    tasks.push(v);")
        s1 = {"id": "p1", "t": "先清空旧任务", "c": "tasks.pop()", "m": "tasks.pop();", "shared": "tasks"}
        put(wt, c1.replace("a + 1", "a + 2"), canvas([s1, P2]))
        git("commit", "-qam", "清空旧任务", cwd=wt)
        ok("不报自己是谁交不了", "写你所在的工具" in vbc("submit", 1, 1, desc("放入前先清空旧任务", "p1", by=""), good=False))
        ok(
            "批注对不上改动交不了",
            "return a + 9"
            in vbc(
                "submit",
                1,
                1,
                desc("放入前先清空旧任务", "p1", outside=[{"file": "src/main.cpp", "m": "return a + 9", "say": "x"}]),
                good=False,
            ),
        )
        vbc(
            "submit",
            1,
            1,
            desc("放入前先清空旧任务", "p1", outside=[{"file": "src/main.cpp", "m": "return a + 2", "say": "顺手把 **helper** 多加了一"}]),
        )
        vbc("start", 1, "跳过坏数据")
        c2 = c1.replace("a + 1", "a + 2").replace("(void)v;", "if (v < 0) continue;")
        put(wt, c2, canvas([s1, P2], [{"id": "w4", "t": "坏数据直接跳过", "m": "if (v < 0)"}]))
        git("commit", "-qam", "跳过坏数据", cwd=wt)
        ok("不写怎么实测交不了", "no_uat" in vbc("submit", 1, 2, desc("坏数据直接跳过", "w4", uat=[]), good=False))
        vbc("submit", 1, 2, desc("坏数据直接跳过", "w4"))
        go = lambda t: (p.click(f'#side .item:has-text("{t}")'), p.wait_for_selector(".verdict"))
        tab = lambda t: (p.click(f'.tabs button:has-text("{t}")'), p.wait_for_timeout(500))
        p.wait_for_selector("#side .node.review >> nth=1")
        ok("两个 PR 自动出现", p.locator("#side .node.review").count() == 2)
        go("放入前先清空旧任务")
        p.wait_for_selector(".verdict ul")
        ok(
            "偷改的 helper 被单独列出来",
            "画布外改了 1 个文件" in p.inner_text(".verdict") and "清空旧任务" in p.inner_text(".commits"),
            p.inner_text("#page"),
        )
        shot("pr")
        rich = p.evaluate(
            "(() => { const s = document.querySelector('.desc .rich').shadowRoot; return [!!s.querySelector('strong'), getComputedStyle(s.querySelector('[style*=grid]')).display, s.textContent] })()"
        )
        ok("说明里的 Markdown 和 HTML 真的渲染", rich[0] and rich[1] == "grid" and "std::queue<int>" in rich[2], str(rich))
        ok("PR 里先看到怎么实测", p.locator(".uplan>li").count() == 1)
        tab("画布改动")
        p.wait_for_selector("#panel .src .plus")
        ok("看到新加的那一步和对应代码", p.locator("#view .step.k-new").count() == 1 and "tasks.pop()" in p.inner_text("#panel .src"))
        shot("pr-fn")
        p.keyboard.press("Enter")
        p.wait_for_selector("#cover .plus")
        ok("画布外的改动能看到差异", "a + 2" in p.inner_text("#cover") and "main.cpp" in p.inner_text("#panel"))
        ok(
            "AI 的批注贴在那一段",
            "多加了一" in p.locator("#cover .hsay .rich").evaluate("e => e.shadowRoot.textContent")
            and p.locator("#cover .hk").count() == 1,
        )
        ok("影响小图是真查的", "helper" in p.inner_text(".imp .it") and "main()" in p.inner_text(".imp .ius"), p.inner_text("#cover")[:300])
        shot("pr-out")
        p.keyboard.press("Escape")
        p.wait_for_timeout(300)
        p.click('#view [title="看全图"]')
        p.wait_for_timeout(500)
        p.click('#view .step[data-step="w3"]')
        p.wait_for_timeout(500)
        ok(
            "没改过的步骤也能看源码",
            "tasks.front()" in p.inner_text("#panel .src .on") and p.locator("#cover").count() == 0,
            p.inner_text("#panel")[:300],
        )
        shot("pr-same")
        p.click('.modes [title="左右对照"]')
        p.wait_for_timeout(300)
        ok(
            "改之前的图是真的",
            p.locator('#view2 .step[data-step="p2"]').count() == 1 and p.locator('#view2 .step[data-step="p1"]').count() == 0,
        )
        p.click('.modes [title="我画的 / AI 做的"]')
        p.wait_for_timeout(300)
        ok("我画的图存在后台", p.locator("#view2 .step.added").count() == 1 and (repo / ".vibec/issues/1.drawing").exists())
        shot("mine")
        p.click('.modes [title="叠在一起"]')
        p.wait_for_timeout(300)
        p.fill(".talk textarea", "helper 不该动，改回去")
        p.keyboard.press("Control+Enter")
        p.wait_for_timeout(400)
        tab("对话")
        p.click('.verdict button:has-text("打回 1 条意见")')
        p.wait_for_selector("text=已打回")
        t = clip()
        ok("打回提示词带上意见", "helper 不该动" in t and "fix 1 1" in t, t)
        vbc("fix", 1, 1)
        put(wt, c1, canvas([s1, P2]))
        git("commit", "-qam", "改回 helper", cwd=wt)
        out = vbc("submit", 1, 1, desc("放入前先清空旧任务", "p1", replies={"c1": "改回去了"}, by="codex"))
        state = json.loads((repo / ".vibec/issues/1.json").read_text(encoding="utf-8"))
        ok("后一个 PR 自动接上", state["prs"][1]["status"] == "review" and state["prs"][1]["base"] == state["prs"][0]["head"], out)
        ok("全程没碰我的工作区", before == (git("status", "--porcelain"), git("rev-parse", "HEAD"), (repo / "src/main.cpp").read_bytes()))
        p.wait_for_selector("text=改回去了")
        p.wait_for_selector(".verdict ul")
        ok(
            "两轮各是谁写的都认得出",
            "Claude Code交上来" in p.inner_text("#page").replace("\n", "").replace(" ", "").replace("ClaudeCode", "Claude Code")
            and "Codex 改完" in p.inner_text("#page")
            and "Codex" in p.inner_text(".meta .who")
            and p.locator("#page .face.bot img").count() == 2,
            p.inner_text("#page")[:400],
        )
        ok(
            "看到 AI 的回应，画布外干净了",
            "没有改动" in p.inner_text(".verdict") and "第 2 轮" in p.inner_text("#page"),
            p.inner_text(".verdict"),
        )
        shot("talk")
        tab("画布改动")
        ok("没变的那步不用重看", "都看过了" in p.inner_text("#view .dock"))
        p.click('.dock button:has-text("去合入")')
        p.click('.verdict button.good:has-text("合入")')
        p.click("text=看下一个 PR")
        until("document.querySelector('#bar .what').innerText.includes('PR 2')")
        ok("合入后到 PR 2", True)
        p.wait_for_selector(".verdict ul")
        ok("PR 2 记着被自动接上", "重新接到了它后面" in p.inner_text("#page"))
        p.click('#seg button:has-text("Git")')
        p.wait_for_selector(".gtree .ref.pr.review")
        ok("树上有枝有叶", p.locator(".lanes rect").count() == 2 and p.locator(".ref.need").count() == 1, p.inner_text(".gtree"))
        shot("tree")
        p.click(".gtree .ref.pr.review")
        p.wait_for_selector(".verdict ul")
        p.click('.verdict button:has-text("合入") >> nth=-1')
        p.click("text=去验收")
        p.wait_for_selector(".ustep")
        ok("两个 PR 的步骤汇成一张验收单", p.locator(".ustep").count() == 2 and p.locator('button:has-text("合进 main")').count() == 0)
        p.click(".judge .ok >> nth=0")
        p.click(".judge .bad >> nth=1")
        p.keyboard.type("还剩两个")
        PIC = (Path(__file__).parent.parent / "src-tauri/icons/32x32.png").read_bytes()
        p.evaluate(
            """b => { const t = document.querySelectorAll('.ustep textarea')[1], c = new DataTransfer(); c.items.add(new File([new Uint8Array(b)], 'a.png', {type: 'image/png'})); t.dispatchEvent(new ClipboardEvent('paste', {clipboardData: c, bubbles: true, cancelable: true})); }""",
            list(PIC),
        )
        p.wait_for_selector(".upic img")
        until("document.querySelector('.upic img').naturalWidth === 32")
        saved = repo / ".vibec/issues/1.uat/1.png"
        ok("截图真的存进项目，也显示得出来", saved.read_bytes() == PIC)
        shot("ready")
        ok("两步的标准都看得到", p.locator(".ustep .trio .rich").count() == 4)
        p.click('.ubar button:has-text("没过")')
        p.wait_for_selector("text=验收没过")
        until("window.__clip.includes('还剩两个')")
        t = clip()
        ok("没过的提示词带上现象和照片路径", "1.uat/1.png" in t and "连放两个任务" in t and " start 1" in t, t)
        shot("uat-fail")
        ok("AI 能看到哪步没过", "还剩两个" in vbc("issue", 1))
        vbc("start", 1, "修验收")
        put(
            wt,
            c1.replace("(void)v;", "if (v < 0) continue;").replace("a + 1; }", "a + 1; }  // 修"),
            canvas([s1, P2], [{"id": "w4", "t": "坏数据直接跳过", "m": "if (v < 0)"}]),
        )
        git("commit", "-qam", "修验收", cwd=wt)
        vbc("submit", 1, 3, desc("修好验收没过的那步", "w4", uat=[], no_uat="重测原来的步骤就行"))
        p.wait_for_selector('#side .item:has-text("修好验收没过")')
        go("修好验收没过")
        p.wait_for_selector(".verdict ul")
        p.click('.verdict button:has-text("合入") >> nth=-1')
        p.click("text=去验收")
        p.wait_for_selector("text=验收作废了")
        ok("修好合入后，上次验收作废", p.locator('button:has-text("合进 main")').count() == 0)
        p.click("text=开始重测")
        p.wait_for_selector(".judge .ok")
        p.click(".judge .ok >> nth=0")
        p.click(".judge .ok >> nth=1")
        p.click('.ubar button:has-text("验收通过")')
        p.wait_for_selector('button.good:has-text("合进 main")')
        shot("uat-pass")
        p.click('button:has-text("合进 main")')
        p.wait_for_selector("text=已合进 main")
        src = (repo / "src/main.cpp").read_text(encoding="utf-8")
        ok("main 上是审过的代码", src == c1.replace("(void)v;", "if (v < 0) continue;").replace("a + 1; }", "a + 1; }  // 修"))
        ok("我没提交的文件还在", (repo / "说明.txt").exists())
        log = git("log", "--format=%B")
        ok("说明写进了 Git 历史", "Vibec: 需求 #1 / PR 1" in log and "Vibec: 需求 #1 / PR 2" in log and "验收：通过（2 步）" in log)
        p.click('#side .item:has-text("整棵树")')
        p.wait_for_selector(".gtree")
        p.wait_for_timeout(400)
        ok(
            "合完的树收回主干",
            p.locator(".gtree .row .ref.now").inner_text().strip() == "main" and p.locator(".lanes .hollow").count() >= 2,
        )
        shot("tree-done")
        p.click(".gtree .row:has(.ref.now)")
        p.wait_for_selector("#panel .fl")
        p.wait_for_timeout(300)
        shot("commit")
        ok("提交详情列出文件", "main.cpp" in p.inner_text("#panel"), p.inner_text("#panel"))
        p.click("#panel .fl >> nth=0")
        p.wait_for_selector("#panel .src")
        p.click('#seg button:has-text("画布")')
        p.click('#side .item:has-text("现在的代码")')
        p.wait_for_selector('.step[data-step="w4"]')
        ok("画布换成合入后的代码", p.locator('.step[data-step="p1"]').count() == 1)
        p.click('.step[data-step="p1"]')
        p.wait_for_selector(".cm-here")
        p.click(".cm-here")
        p.keyboard.press("End")
        p.keyboard.type(" // 中文注释")
        p.keyboard.press("Control+s")
        p.wait_for_timeout(600)
        ok("编辑器真的存盘", "tasks.pop(); // 中文注释" in (repo / "src/main.cpp").read_text(encoding="utf-8"))
        shot("edit")
        p.click('#seg button:has-text("Git")')
        p.click("#lead")
        p.wait_for_selector('.pick:has-text("说明.txt")')
        p.locator('.pick:has-text("说明.txt") input').uncheck()
        p.fill(".commit input", "加注释")
        p.click("text=提交 1 个文件")
        p.wait_for_selector("text=已提交 1 个文件")
        ok("在客户端里提交", git("log", "-1", "--format=%s") == "加注释" and "说明.txt" in git("status", "--porcelain"))
        W = lambda t=400: p.wait_for_timeout(t)
        page = lambda t: (p.click(f'.setnav button:has-text("{t}")'), W())
        row = lambda t: p.locator(f'.tree [data-path="{t}"]')
        pick = lambda t, m: (row(t).click(button="right"), p.click(f'#menu button:has(b:text-is("{m}"))'), W())
        p.keyboard.press("Control+,")
        p.wait_for_selector(".setnav")
        page("画布与审查")
        p.locator('.setrow:has(b:text-is("一个 PR 最多动几步")) [aria-label*="多一点"]').click()
        W()
        ok("改了尺度，AI 读到的规矩跟着变", "超过 9 步" in vbc("guide"))
        shot("settings")
        page("关于")
        ok(
            "版本号对",
            json.loads((Path(__file__).parent.parent / "package.json").read_text(encoding="utf-8"))["version"] in p.inner_text(".aboutme"),
            p.inner_text(".aboutme"),
        )
        p.keyboard.press("Escape")
        W()
        w0 = p.evaluate("innerWidth")
        p.keyboard.press("Control+=")
        W(600)
        ok("放大真的生效", p.evaluate("innerWidth") < w0)
        p.keyboard.press("Control+-")
        W(600)
        ok("还能缩回来", p.evaluate("innerWidth") == w0)
        ok("读得到剪贴板，右键粘贴才管用", p.evaluate("window.__real.readText().then(() => 'ok', e => e.name)") == "ok")
        p.click('#seg button:has-text("文件")')
        p.wait_for_selector(".tree")
        W()
        row("src/main.cpp").count() or row("src").click()
        W()
        NEW = f"自检{os.getpid()}.md"
        pick("src", "新建文件")
        p.keyboard.type("草稿.md")
        p.keyboard.press("Enter")
        W(800)
        ok("新建文件真的在硬盘上", (repo / "src/草稿.md").exists())
        p.click(".cm-content")
        p.keyboard.type("第一行")
        p.keyboard.press("Control+s")
        W(600)
        pick("src/草稿.md", "重命名")
        p.keyboard.type(NEW[:-3])
        p.keyboard.press("Enter")
        W(800)
        ok(
            "改名真的生效，内容还在",
            not (repo / "src/草稿.md").exists() and (repo / "src" / NEW).read_text(encoding="utf-8").strip() == "第一行",
        )
        pick("src/" + NEW, "删除")
        p.click('dialog button:has-text("删除")')
        W(1200)
        ps = lambda c: subprocess.run(
            [
                "powershell",
                "-NoProfile",
                "-Command",
                "[Console]::OutputEncoding=[Text.Encoding]::UTF8; (New-Object -ComObject Shell.Application).Namespace(10).Items() | ? { [IO.Path]::GetFileNameWithoutExtension($_.Name) -eq '"
                + NEW[:-3]
                + "' } | % { "
                + c
                + " }",
            ],
            capture_output=True,
            text=True,
            encoding="utf-8",
        ).stdout.strip()
        found = ps("$_.Path")
        ok("删掉的进了回收站", not (repo / "src" / NEW).exists() and len(found.splitlines()) == 1, found)
        len(found.splitlines()) == 1 and "$RECYCLE.BIN" in found.upper() and Path(found).unlink()  # 只清掉自己刚丢进去的那一个
        p.keyboard.press("Control+Shift+F")
        W()
        p.keyboard.type("helper")
        p.wait_for_selector(".fhit")
        W()
        ok("全局搜索真的搜得到", p.locator(".fhit").count() == 2, p.inner_text(".fout"))
        p.keyboard.press("Control+t")
        p.keyboard.type("worker")
        W(600)
        ok("项目里的函数列得出", "worker" in p.inner_text(".hits button.on"))
        shot("find")
        p.keyboard.press("Escape")
        p.keyboard.press("Control+p")
        p.keyboard.type("main.cpp")
        W(300)
        p.keyboard.press("Enter")
        p.wait_for_selector(".cm-content")
        W(600)
        p.click(".cm-line >> nth=0")
        p.keyboard.press("End")
        p.keyboard.type(" // 改")
        W(600)
        ok("改过的行跟上次提交比得出", p.locator(".cm-diffs .g-chg").count() == 1)
        shot("editor")
        [p.keyboard.press("Control+z") for _ in range(6)]
        ok("页面没有报错", not errs, str(errs[:3]))
finally:
    app.terminate()
    app.wait(10)
    time.sleep(1)
    shutil.rmtree(tmp, ignore_errors=True)
print(f"用时 {time.time() - T0:.0f} 秒", "，全部通过" if not BAD else f"，失败 {len(BAD)} 项")
sys.exit(bool(BAD))
