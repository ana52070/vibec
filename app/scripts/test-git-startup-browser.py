"""在同一个临时副本上检查 master、无 HEAD、非仓库的启动请求和错误条。"""
from pathlib import Path
import json
import shutil
import subprocess
import tempfile
import sys
from playwright.sync_api import sync_playwright, expect

WORK = Path(__file__).resolve().parents[2]
ROOT = Path(sys.argv[1]) if len(sys.argv) > 1 else Path((WORK / ".git-preview-root").read_text(encoding="utf-8-sig").strip())
assert ROOT.resolve().parent == Path(tempfile.gettempdir()).resolve()
assert ROOT.name.startswith("vibec-git-preview-")
backup = ROOT.with_name(ROOT.name + "-git-backup")
assert not backup.exists()
def git(*args): return subprocess.check_output(["git", "-C", str(ROOT), *args], encoding="utf-8").strip()

results = []
with sync_playwright() as p:
    browser = p.chromium.launch(channel="chrome", headless=True)
    page = browser.new_page(viewport={"width": 1600, "height": 1000})
    errors, requests, failures = [], [], []
    page.on("pageerror", lambda e: errors.append(str(e)))
    page.on("request", lambda req: requests.append(req.url) if "/__vibec/git-" in req.url else None)
    page.on("response", lambda res: failures.append([res.url, res.status]) if "/__vibec/" in res.url and res.status >= 400 else None)
    def check(label, repo):
        requests.clear(); failures.clear()
        page.goto("http://localhost:1443")
        page.get_by_title("未提交的改动", exact=True).click()
        if repo:
            expect(page.get_by_placeholder("提交说明（Ctrl+Enter 提交）")).to_be_visible()
            expect(page.locator(".gc-group").first).to_be_visible()
        else:
            expect(page.get_by_text("这个工程还不是 git 仓库。", exact=True)).to_be_visible()
        page.get_by_title("提交", exact=True).click()
        if repo: expect(page.locator(".gc-note")).to_contain_text("本分支全部改动不可用" if label == "master" else "首次提交后可按提交审阅")
        page.wait_for_load_state("networkidle")
        assert not page.locator(".error").count(), page.locator(".error").all_text_contents()
        assert not any("target=branch" in u for u in requests), requests
        if not repo: assert not any("git-changes" in u for u in requests), requests
        assert not failures, failures
        results.append({"场景": label, "请求数": len(requests), "红条": 0})
    try:
        git("checkout", "master")
        check("master", True)
        (ROOT / ".git").rename(backup)
        git("init", "-b", "master")
        check("无 HEAD", True)
        empty_git = ROOT / ".git"
        assert empty_git.resolve().is_relative_to(ROOT.resolve())
        shutil.rmtree(empty_git)
        check("非 git 仓库", False)
        assert not errors, errors
        print(json.dumps(results, ensure_ascii=False))
    finally:
        browser.close()
        if backup.exists():
            if (ROOT / ".git").exists(): shutil.rmtree(ROOT / ".git")
            backup.rename(ROOT / ".git")
