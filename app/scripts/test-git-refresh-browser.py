"""延迟旧分析响应，验证提交后重新分析且旧响应不会覆盖函数审阅；不写仓库。"""
import json
from playwright.sync_api import sync_playwright, expect

with sync_playwright() as p:
    browser = p.chromium.launch(channel="chrome", headless=True)
    page = browser.new_page(viewport={"width": 1600, "height": 1000})
    state = {"committed": False, "before": 0, "after": 0, "pending": []}
    errors = []
    page.on("pageerror", lambda e: errors.append(str(e)))

    def handle(route):
        url = route.request.url
        if "git-info" in url:
            obj = {"isRepo": True, "branch": "master", "base": None,
                   "dirty": 0 if state["committed"] else 1, "commits": [],
                   "branches": ["master"], "authors": [], "ahead": 0}
        elif "git-status" in url:
            obj = {"staged": [] if state["committed"] else [
                {"path": "src/test.cpp", "status": "M", "originalPath": None}], "unstaged": []}
        elif "git-changes" in url:
            if not state["committed"]:
                state["before"] += 1
                state["pending"].append(route)
                return
            state["after"] += 1
            obj = {"target": "worktree", "label": "未提交的改动", "files": [], "functions": []}
        elif "git-commit" in url:
            state["committed"] = True
            obj = "123456789abcdef"
        else:
            return route.continue_()
        route.fulfill(status=200, content_type="application/json", body=json.dumps(obj))

    page.route("**/__vibec/git-*", handle)
    try:
        page.goto("http://localhost:1443")
        page.get_by_title("未提交的改动", exact=True).click()
        message = page.get_by_placeholder("提交说明（Ctrl+Enter 提交）")
        expect(message).to_be_enabled()
        message.fill("验证提交后强制刷新")
        message.press("Control+Enter")
        expect(message).to_have_value("")
        expect(message).to_be_enabled()
        # 旧版本会在已有分析在途时丢弃 force=true，此处 after 为 0。
        print(json.dumps({"提交前分析请求": state["before"], "提交后分析请求": state["after"]}, ensure_ascii=False))
        old = {"target": "worktree", "label": "未提交的改动", "files": ["src/test.cpp"], "functions": [
            {"id": "src/test.cpp#old", "file": "src/test.cpp", "qual": "stale_before_commit",
             "name": "stale_before_commit", "kind": "modified", "line": 1, "oldLine": 1,
             "old": "x", "new": "y", "hash": "oldhash", "ranges": []}]}
        for route in state["pending"]:
            route.fulfill(status=200, content_type="application/json", body=json.dumps(old))
        page.get_by_text("按函数审阅", exact=True).click()
        expect(page.locator(".gc-review")).not_to_contain_text("stale_before_commit")
        assert state["after"] >= 1, "提交成功后没有重新读取 worktree 改动"
        assert not errors, errors
        print("提交刷新与旧响应隔离：通过")
    finally:
        browser.close()
