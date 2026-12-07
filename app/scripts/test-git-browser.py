"""1443 端口的 Git 面板验收；只允许在沙盒临时副本中写入与提交。"""
from pathlib import Path
import json
import subprocess
import tempfile
import shutil
import sys
from playwright.sync_api import sync_playwright, expect

WORK = Path(__file__).resolve().parents[2]
ROOT = Path(sys.argv[1]) if len(sys.argv) > 1 else Path((WORK / ".git-preview-root").read_text(encoding="utf-8-sig").strip())
assert ROOT.resolve().parent == Path(tempfile.gettempdir()).resolve()
assert ROOT.name.startswith("vibec-git-preview-")
OUT = WORK / "design/v2/git-evidence"
OUT.mkdir(parents=True, exist_ok=True)
def git(*args):
    return subprocess.check_output(["git", "-C", str(ROOT), *args], encoding="utf-8").strip()
git("config", "user.name", "浏览器验收")
git("config", "user.email", "preview@example.com")
with (ROOT / ".git/info/exclude").open("a", encoding="utf-8", newline="\n") as f:
    f.write("\n.vibec/\n")
folder = ROOT / "src/git验收"
assert folder.resolve().is_relative_to(ROOT.resolve())
if folder.exists(): shutil.rmtree(folder)
git("add", "-A", "--", "src")
git("commit", "--allow-empty", "-m", "临时副本验收基线")
folder.mkdir(exist_ok=True)
for name in ["修改.cpp", "删除.cpp", "原名.cpp"]:
    (folder / name).write_text("int gc_test() { return 1; }\n", encoding="utf-8", newline="\n")
git("add", "-A", "--", "src/git验收")
git("commit", "-m", "准备面板验收文件")
(folder / "修改.cpp").write_text("int gc_test() { return 2; }\n", encoding="utf-8", newline="\n")
(folder / "删除.cpp").unlink()
git("mv", "src/git验收/原名.cpp", "src/git验收/新名.cpp")
(folder / "未跟踪.cpp").write_text("int gc_new() { return 3; }\n", encoding="utf-8", newline="\n")

with sync_playwright() as p:
    browser = p.chromium.launch(channel="chrome", headless=True)
    page = browser.new_page(viewport={"width": 1600, "height": 1000})
    errors = []
    page.on("pageerror", lambda e: errors.append(str(e)))
    page.goto("http://localhost:1443")
    page.get_by_title("未提交的改动", exact=True).click()
    message = page.get_by_placeholder("提交说明（Ctrl+Enter 提交）")
    expect(message).to_be_visible()
    staged = page.get_by_role("region", name="暂存的更改", exact=True)
    changes = page.get_by_role("region", name="更改", exact=True)
    expect(staged).to_contain_text("新名.cpp")
    expect(changes).to_contain_text("未跟踪.cpp")
    changes.get_by_title("src/git验收/修改.cpp", exact=True).click()
    expect(page.locator('.et-file-surface:visible .cm-content')).to_contain_text("return 2")
    changes.locator(".gc-file").filter(has_text="修改.cpp").hover()
    changes.get_by_title("暂存 src/git验收/修改.cpp", exact=True).click()
    expect(staged).to_contain_text("修改.cpp")
    page.get_by_title("全部取消暂存", exact=True).click()
    expect(staged).to_contain_text("暂存的更改 (0)")
    page.get_by_title("全部暂存", exact=True).click()
    expect(changes).to_contain_text("更改 (0)")
    page.get_by_text("按函数查看", exact=True).click()
    expect(page.locator('.gc-review .gp-f').first).to_be_visible()
    expect(page.locator('.gc-review input[type="checkbox"]')).to_have_count(0)
    page.locator('.gc-review .gp-f').first.click()
    expect(page.locator('.diff')).to_be_visible()
    page.get_by_text("按函数查看", exact=True).click()
    page.screenshot(path=str(OUT / "staged.png"))
    message.fill("浏览器多行中文提交\n\n保留第二段说明")
    message.press("Control+Enter")
    expect(message).to_have_value("")
    expect(page.locator(".flash")).to_contain_text("已提交 ")
    assert git("log", "-1", "--format=%B") == "浏览器多行中文提交\n\n保留第二段说明"
    expect(staged).to_contain_text("暂存的更改 (0)")
    expect(changes).to_contain_text("更改 (0)")
    submit = page.locator(".gc-compose").get_by_role("button", name="提交", exact=True)
    expect(submit).to_be_disabled()
    # 没有暂存内容时必须先显示应用内确认；取消不产生提交。
    (folder / "确认.cpp").write_text("int gc_confirm() { return 4; }\n", encoding="utf-8", newline="\n")
    page.get_by_title("刷新", exact=True).click()
    expect(changes).to_contain_text("确认.cpp")
    before = git("rev-parse", "HEAD")
    message.fill("确认后提交")
    submit.click()
    dialog = page.get_by_role("alertdialog", name="暂存全部改动并提交？")
    expect(dialog).to_be_visible()
    page.screenshot(path=str(OUT / "confirm.png"))
    dialog.get_by_role("button", name="取消", exact=True).click()
    assert git("rev-parse", "HEAD") == before
    submit.click()
    dialog.get_by_role("button", name="暂存并提交", exact=True).click()
    expect(message).to_have_value("")
    assert git("rev-parse", "HEAD") != before
    # 提交失败保留输入，并展示可操作的中文身份提示。
    (folder / "身份.cpp").write_text("int gc_identity() { return 5; }\n", encoding="utf-8", newline="\n")
    page.get_by_title("刷新", exact=True).click()
    expect(changes).to_contain_text("身份.cpp")
    page.get_by_title("全部暂存", exact=True).click()
    expect(staged).to_contain_text("身份.cpp")
    git("config", "user.name", "")
    git("config", "user.email", "")
    message.fill("身份缺失测试")
    submit.click()
    expect(page.locator(".gc-error")).to_contain_text("请先配置 git 用户名和邮箱")
    expect(message).to_have_value("身份缺失测试")
    git("config", "user.name", "浏览器验收")
    git("config", "user.email", "preview@example.com")
    expect(message).to_be_enabled()
    message.press("Control+Enter")
    expect(message).to_have_value("")
    assert not page.locator(".error").count()
    assert not errors, errors
    print(json.dumps({"结果": "通过", "浏览器错误": errors, "提交": git("rev-parse", "HEAD")}, ensure_ascii=False))
    browser.close()
