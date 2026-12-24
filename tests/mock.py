"""前端检查：真实画布数据 + 假后台，在 Edge 里跑。先 npm run dev。"""

import json, os, sys, re
from pathlib import Path
from playwright.sync_api import sync_playwright

HERE = Path(__file__).parent
ROOT = HERE.parent
DATA = json.loads((HERE / "data" / "greenhouse.json").read_text(encoding="utf-8"))  # 由 data/make.py 生成
g, r = DATA["before"], DATA["review"]
rv = r["review"]
rv.update(
    base="b" * 40,
    head="h" * 40,
    new_fns=[],
    gone_fns=[],
    quiet=[],
    problems=[],
    size={"steps": 1, "fns": 1, "files": 1, "add": 2, "cut": 0},
)
rv["outside"] = [{"file": "src/common/logger.cpp", "line": 40, "add": 3, "cut": 1}]
rv["files"] = [["src/control/climate.cpp", 1, 0], ["src/common/logger.cpp", 3, 1]]
extra = next(f for f in r["functions"] if f["id"] == "controlOnce")
extra["diff"] = [[" ", extra["line"] + i, t] for i, t in enumerate(extra["code"])]
extra["diff"][6][0] = "+"
rv["fns"].append("controlOnce")
rv["quiet"] = ["controlOnce"]
# 改之前的图：多一步后来删掉的、一步改过字、两步换过顺序
before = json.loads(json.dumps({k: v for k, v in r.items() if k != "review"}))
new_id = next(iter(rv["steps"]))


def lists(l):
    yield l
    for s in l:
        for k in ("body", "yes", "no"):
            if isinstance(s.get(k), list):
                yield from lists(s[k])


for f in before["functions"]:
    f.pop("diff", None)
    for l in lists(f["steps"]):
        l[:] = [s for s in l if s["id"] != new_id]
FN = next(f for f in r["functions"] if any(s["id"] == new_id for l in lists(f["steps"]) for s in l))
old_fn = next(f for f in before["functions"] if f["id"] == FN["id"])
old_fn["steps"].append({"id": "gone1", "t": "打印一行调试日志", "c": "LOG_DEBUG", "line": FN["line"] + 2})
main = next(f for f in before["functions"] if f["id"] == before["root"])
CHG = main["steps"][0]["id"]
main["steps"][0]["t"] = "读配置文件（旧写法）"
main["steps"][1], main["steps"][2] = main["steps"][2], main["steps"][1]
rv["before"] = before
rv["steps"][CHG] = "chg"
rv["gone"] = ["打印一行调试日志"]
now = __import__("time").time() * 1000
H = 3600e3
desc = {
    "title": "入队前先清空旧任务",
    "what": "enqueuePhoto() 放入新照片前，先丢掉队列里还没算的旧照片。",
    "why": "叶片健康度只关心现在。检测比来帧慢时，旧任务会越积越多，算出来的都是过去的样子。",
    "how": "拿着同一把锁，把队列和一个空队列交换，再放入新的一份。正在算的那一份不受影响。",
    "impact": "排队时会跳过中间几帧，更新次数变少，但每次都是最新的。",
    "verify": "10 毫秒来一帧、每帧算 50 毫秒，共 60 帧：改前积压 47 份，改后 0 份。没有接硬件。",
    "asks": [{"ask": "先清空旧任务，只留最新的", "say": "加在锁里面、放入新照片之前", "step": next(iter(rv["steps"]))}],
    "notes": ["默认配置里照片分析没开，现在看不出区别。"],
}
pr = lambda n, s, t, **k: {
    "n": n,
    "branch": f"vibec/issue-3-pr-{n}",
    "base": "b" * 40,
    "head": "h" * 40,
    "status": s,
    "round": 1,
    "desc": {**desc, "title": t},
    "size": rv["size"],
    "seen": [],
    "comments": [],
    "submitted": now - 2 * H,
    "merged_at": now - 20 * H if s == "merged" else 0,
    "events": [{"kind": "start", "at": now - 3 * H - n, "round": 1, "head": "", "text": ""}]
    + (
        []
        if s == "doing"
        else [{"kind": "submit", "at": now - 2 * H, "round": 1, "head": "h" * 40, "text": "", "by": k.pop("by", "Claude Code")}]
    )
    + ([{"kind": "merge", "at": now - 20 * H, "round": 1, "head": "h" * 40, "text": ""}] if s == "merged" else []),
    **k,
}
issues = [
    {
        "id": 3,
        "title": "叶片分析只看最新的照片",
        "body": "屏幕上的叶片健康度跟不上变化。\n\n我在画布上画了想要的逻辑：\n1. 在 enqueuePhoto() 里新增一步「先清空旧任务，只留最新的」",
        "created": now - 30 * H,
        "closed_at": 0,
        "done_at": 0,
        "status": "open",
        "target": "main",
        "start": "b",
        "prs": [pr(1, "merged", "把队列操作收进一个函数", by="Codex"), pr(2, "review", "入队前先清空旧任务"), pr(3, "doing", "")],
    },
    {
        "id": 2,
        "title": "温度偶尔跳变",
        "body": "x",
        "created": now - 30 * H,
        "closed_at": 0,
        "done_at": 0,
        "status": "open",
        "target": "main",
        "start": "b",
        "prs": [],
    },
    {
        "id": 1,
        "title": "日志里加上帧号",
        "body": "x",
        "created": now - 90 * H,
        "closed_at": 0,
        "done_at": now - 50 * H,
        "status": "done",
        "target": "main",
        "start": "b",
        "prs": [pr(1, "merged", "日志里加上帧号", by="Google Antigravity")],
    },
]
# Git 树：主干、一个做完的需求、一个正在做的需求、一条普通分支
hx = lambda n: f"{n:x}".rjust(3, "0") * 13 + "0"


def node(n, parents, title, ago, *refs, author="我"):
    return {
        "hash": hx(n),
        "short": hx(n)[:7],
        "parents": [hx(x) for x in parents],
        "title": title,
        "author": author,
        "at": now - ago * H,
        "refs": [{"name": a, "kind": k, "current": a == "main"} for a, k in refs],
    }


nodes = [
    node(1, [2], "入队前先清空旧任务", 2, ("vibec/issue-3-pr-2", "branch"), ("vibec/issue-3-pr-3", "branch"), author="AI"),
    node(2, [4], "队列交换放进同一把锁", 2.5, author="AI"),
    node(3, [5], "main：调高日志级别", 3, ("main", "branch"), ("origin/main", "remote")),
    node(4, [6, 7], "把队列操作收进一个函数", 20, ("vibec/issue-3", "branch"), author="AI"),
    node(7, [6], "把队列操作收进一个函数", 21, ("vibec/issue-3-pr-1", "branch"), author="AI"),
    node(8, [9], "试一下新的滤波参数", 26, ("try-filter", "branch")),
    node(5, [6], "配置里补上探头型号", 28),
    node(6, [9, 10], "合入需求 #1：日志里加上帧号", 50, ("vibec/issue-1", "branch"), ("v1.2", "tag")),
    node(10, [11], "日志里加上帧号", 52, ("vibec/issue-1-pr-1", "branch"), author="AI"),
    node(11, [12], "日志格式统一", 53, author="AI"),
    node(9, [12], "修掉退出时偶尔卡住", 60),
] + [node(k, [k + 1] if k < 30 else [], f"较早的提交 {k}", 60 + k * 9) for k in range(12, 31)]
for i in issues:
    for p in i["prs"]:
        p["branch"] = f"vibec/issue-{i['id']}-pr-{p['n']}"
        p["head"] = (
            next((n["hash"] for n in nodes if any(x["name"] == p["branch"] for x in n["refs"])), "") if p["status"] != "doing" else ""
        )
for (i, n), b in {(3, 1): 6, (3, 2): 4, (1, 1): 12}.items():
    next(p for x in issues if x["id"] == i for p in x["prs"] if p["n"] == n)["base"] = hx(b)
rv["head"] = nodes[0]["hash"]
detail = lambda n: {
    **n,
    "body": "10 毫秒来一帧，每帧要算 50 毫秒。\n旧任务丢掉，只留最新的。",
    "files": [
        {"path": "src/control/climate.cpp", "kind": "mod", "add": 12, "cut": 3},
        {"path": "src/common/logger.cpp", "kind": "mod", "add": 3, "cut": 1},
    ],
}
mine = json.loads(json.dumps(before))
drawing = None
files = sorted(
    {f["file"] for f in g["functions"]}
    | {
        "CMakeLists.txt",
        "config/greenhouse.yaml",
        "src/common/logger.cpp",
        "src/gui/main_window.cpp",
        ".vibec/canvas.json",
        "README.md",
        "docs/安装说明.md",
        "docs/布局.png",
        "config/relay.json",
        "include/common/logger.h",
        "scripts/build.sh",
        "scripts/replay.py",
        "tests/test_queue.py",
        "3rdparty/json/include/nlohmann/json.hpp",
        "data/points.bin",
        ".gitignore",
    }
)
changed = [
    {"path": "src/control/climate.cpp", "kind": "mod", "add": 12, "cut": 3, "vibec": False},
    {"path": ".vibec/canvas.json", "kind": "new", "add": 90, "cut": 0, "vibec": True},
    {"path": "config/greenhouse.yaml", "kind": "mod", "add": 1, "cut": 1, "vibec": False},
]
MOCK = """(d) => { if (window !== top) return; const LS = localStorage; const I = d.issues, log = window.__log = []; const pr = a => I.find(i => i.id === a.id).prs.find(p => p.n === a.n), one = a => structuredClone(I.find(i => i.id === a.id)); let tick = 1; window.__d = d; window.__bump = k => { d.stamp[k] = String(++tick); };
 const f = {vbc: () => 'C:/Vibec/vbc.exe', open: a => ({...d.project, root: a.path}), stamp: () => ({...d.stamp}), canvas: () => ({graph: structuredClone(d.graph), problems: d.problems}), review: () => structuredClone(d.review), issues: () => structuredClone(I), list: () => d.files, status: () => d.changed,
  read: a => { const fs = d.graph.functions.filter(f => f.file === a.path), lines = []; fs.forEach(f => f.code.forEach((t, i) => lines[f.line - 1 + i] = t)); return {text: /\\.(png|bin)$/.test(a.path) ? '' : window.__disk?.[a.path] ?? Array.from(lines, x => x ?? '').join('\\n'), hash: window.__hash || 'x', encoding: 'utf-8', eol: '\\n', bom: false, readonly: /\\.(png|bin)$/.test(a.path) ? '这不是文本文件' : null}; }, image: a => Uint8Array.from(atob('iVBORw0KGgoAAAANSUhEUgAAAKAAAABkCAIAAACO1KzYAACBCElEQVR4nAzRA6LcjAKA0bewv/atbdtuM7EmdiaZ5Na2bbdfbW/m9Wzh/O8/gSECQwWGCQwXGCEwUmCUwGiBMQJjBcYJjBeYIDAgMFFgksBkgSkCUwWmCUwXmCEwU2CWwGyBOQJzBeYJzBdYILBQYJHAYoElAksFlgksF1ghsFJglcBqgTUCawXWCawX2CCwUWCTwGaBLQJbBbYJbBfYIbBTYJfAboE9AnsFBIGOgCggCcgCioAqoAnoAoaAKWAJ2AJdAUfAFfAEfIFAIBSIBGKBRCAVyARygUKgFOgJVAK1QF+gEWgFBgX2CewXOCBwUOCQwGGBIwJHBY4JHBc4IXBS4JTAaYEzAmcFzgmcF7ggcFHgksBlgSsCVwWuCVwXuCFwU+CWwG2BOwJ3Be4J3Bd4IPBQ4JHAY4EnAk8Fngk8F3gh8FLglQACrwXeCLwVeCfwXuCDwEeBTwKfBb4IfBX4JvBd4IfAT4FfAr8F/gj8Ffjffx2GdBjaYViH4R1GdBjZYVSH0R3GdBjbYVyH8R0mdBjoMLHDpA6TO0zpMLXDtA7TO8zoMLPDrA6zO8zpMLfDvA7zOyzosLDDog6LOyzpsLTDsg7LO6zosLLDqg6rO6zpsLbDug7rO2zosLHDpg6bO2zpsLXDtg7bO+zosLPDrg67O+zpsLeD0KHTQewgdZA7KB3UDloHvYPRwexgdbA7dDs4HdwOXge/Q9Ah7BB1iDskHdIOWYe8Q9Gh7NDrUHWoO/Q7NB3aDoMd9nXY3+FAh4MdDnU43OFIh6MdjnU43uFEh5MdTnU43eFMh7MdznU43+FCh4sdLnW43OFKh6sdrnW43uFGh5sdbnW43eFOh7sd7nW43+FBh4cdHnV43OFJh6cdnnV43uFFh5cdXnWgw+sObzq87fCuw/sOHzp87PCpw+cOXzp87fCtw/cOPzr87PCrw+8Ofzr87fwLFhkiMlRkmMhwkREiI0VGiYwWGSMyVmScyHiRCSIDIhNFJolMFpkiMlVkmsh0kRkiM0VmicwWmSMyV2SeyHyRBSILRRaJLBZZIrJUZJnIcpEVIitFVomsFlkjslZknch6kQ0iG0U2iWwW2SKyVWSbyHaRHSI7RXaJ7BbZI7JXRBDpiIgikogsooioIpqILmKImCKWiC3SFXFEXBFPxBcJREKRSCQWSURSkUwkFylESpGeSCVSi/RFGpFWZFBkn8h+kQMiB0UOiRwWOSJyVOSYyHGREyInRU6JnBY5I3JW5JzIeZELIhdFLolcFrkiclXkmsh1kRsiN0VuidwWuSNyV+SeyH2RByIPRR6JPBZ5IvJU5JnIc5EXIi9FXokg8lrkjchbkXci70U+iHwU+STyWeSLyFeRbyLfRX6I/BT5JfJb5I/IX/FfsMQQiaESwySGS4yQGCkxSmK0xBiJsRLjJMZLTJAYkJgoMUlissQUiakS0ySmS8yQmCkxS2K2xByJuRLzJOZLLJBYKLFIYrHEEomlEssklkuskFgpsUpitcQaibUS6yTWS2yQ2CixSWKzxBaJrRLbJLZL7JDYKbFLYrfEHom9EoJER0KUkCRkCUVCldAkdAlDwpSwJGyJroQj4Up4Er5EIBFKRBKxRCKRSmQSuUQhUUr0JCqJWqIv0Ui0EoMS+yT2SxyQOChxSOKwxBGJoxLHJI5LnJA4KXFK4rTEGYmzEuckzktckLgocUnissQViasS1ySuS9yQuClxS+K2xB2JuxL3JO5LPJB4KPFI4rHEE4mnEs8knku8kHgp8UoCidcSbyTeSryTeC/xQeKjxCeJzxJfJL5KfJP4LvFD4qfEL4nfEn8k/kr/gmWGyAyVGSYzXGaEzEiZUTKjZcbIjJUZJzNeZoLMgMxEmUkyk2WmyEyVmSYzXWaGzEyZWTKzZebIzJWZJzNfZoHMQplFMotllsgslVkms1xmhcxKmVUyq2XWyKyVWSezXmaDzEaZTTKbZbbIbJXZJrNdZofMTpldMrtl9sjslRFkOjKijCQjyygyqowmo8sYMqaMJWPLdGUcGVfGk/FlAplQJpKJZRKZVCaTyWUKmVKmJ1PJ1DJ9mUamlRmU2SezX+aAzEGZQzKHZY7IHJU5JnNc5oTMSZlTMqdlzsiclTknc17mgsxFmUsyl2WuyFyVuSZzXeaGzE2ZWzK3Ze7I3JW5J3Nf5oHMQ5lHMo9lnsg8lXkm81zmhcxLmVcyyLyWeSPzVuadzHuZDzIfZT7JfJb5IvNV5pvMd5kfMj9lfsn8lvkj81f+F6wwRGGowjCF4QojFEYqjFIYrTBGYazCOIXxChMUBhQmKkxSmKwwRWGqwjSF6QozFGYqzFKYrTBHYa7CPIX5CgsUFiosUlissERhqcIyheUKKxRWKqxSWK2wRmGtwjqF9QobFDYqbFLYrLBFYavCNoXtCjsUdirsUtitsEdhr4Kg0FEQFSQFWUFRUBU0BV3BUDAVLAVboavgKLgKnoKvECiECpFCrJAopAqZQq5QKJQKPYVKoVboKzQKrcKgwj6F/QoHFA4qHFI4rHBE4ajCMYXjCicUTiqcUjitcEbhrMI5hfMKFxQuKlxSuKxwReGqwjWF6wo3FG4q3FK4rXBH4a7CPYX7Cg8UHio8Unis8EThqcIzhecKLxReKrxSQOG1whuFtwrvFN4rfFD4qPBJ4bPCF4WvCt8Uviv8UPip8Evht8Ifhb/Kv2CVISpDVYapDFcZoTJSZZTKaJUxKmNVxqmMV5mgMqAyUWWSymSVKSpTVaapTFeZoTJTZZbKbJU5KnNV5qnMV1mgslBlkcpilSUqS1WWqSxXWaGyUmWVymqVNSprVdaprFfZoLJRZZPKZpUtKltVtqlsV9mhslNll8pulT0qe1UElY6KqCKpyCqKiqqiqegqhoqpYqnYKl0VR8VV8VR8lUAlVIlUYpVEJVXJVHKVQqVU6alUKrVKX6VRaVUGVfap7Fc5oHJQ5ZDKYZUjKkdVjqkcVzmhclLllMpplTMqZ1XOqZxXuaByUeWSymWVKypXVa6pXFe5oXJT5ZbKbZU7KndV7qncV3mg8lDlkcpjlScqT1WeqTxXeaHyUuWVCiqvVd6ovFV5p/Je5YPKR5VPKp9Vvqh8Vfmm8l3lh8pPlV8qv1X+qPxV/wVrDNEYqjFMY7jGCI2RGqM0RmuM0RirMU5jvMYEjQGNiRqTNCZrTNGYqjFNY7rGDI2ZGrM0ZmvM0ZirMU9jvsYCjYUaizQWayzRWKqxTGO5xgqNlRqrNFZrrNFYq7FOY73GBo2NGps0Nmts0diqsU1ju8YOjZ0auzR2a+zR2KshaHQ0RA1JQ9ZQNFQNTUPXMDRMDUvD1uhqOBquhqfhawQaoUakEWskGqlGppFrFBqlRk+j0qg1+hqNRqsxqLFPY7/GAY2DGoc0Dmsc0TiqcUzjuMYJjZMapzROa5zROKtxTuO8xgWNixqXNC5rXNG4qnFN47rGDY2bGrc0bmvc0bircU/jvsYDjYcajzQeazzReKrxTOO5xguNlxqvNNB4rfFG463GO433Gh80Pmp80vis8UXjq8Y3je8aPzR+avzS+K3xR+Ov9i9YZ4jOUJ1hOsN1RuiM1BmlM1pnjM5YnXE643Um6AzoTNSZpDNZZ4rOVJ1pOtN1ZujM1JmlM1tnjs5cnXk683UW6CzUWaSzWGeJzlKdZTrLdVborNRZpbNaZ43OWp11Out1Nuhs1Nmks1lni85WnW0623V26OzU2aWzW2ePzl4dQaejI+pIOrKOoqPqaDq6jqFj6lg6tk5Xx9FxdTwdXyfQCXUinVgn0Ul1Mp1cp9ApdXo6lU6t09dpdFqdQZ19Ovt1Dugc1Dmkc1jniM5RnWM6x3VO6JzUOaVzWueMzlmdczrndS7oXNS5pHNZ54rOVZ1rOtd1bujc1Lmlc1vnjs5dnXs693Ue6DzUeaTzWOeJzlOdZzrPdV7ovNR5pYPOa503Om913um81/mg81Hnk85nnS86X3W+6XzX+aHzU+eXzm+dPzp/9X/BBkMMhhoMMxhuMMJgpMEog9EGYwzGGowzGG8wwWDAYKLBJIPJBlMMphpMM5huMMNgpsEsg9kGcwzmGswzmG+wwGChwSKDxQZLDJYaLDNYbrDCYKXBKoPVBmsM1hqsM1hvsMFgo8Emg80GWwy2Gmwz2G6ww2CnwS6D3QZ7DPYaCAYdA9FAMpANFAPVQDPQDQwD08AysA26Bo6Ba+AZ+AaBQWgQGcQGiUFqkBnkBoVBadAzqAxqg75BY9AaDBrsM9hvcMDgoMEhg8MGRwyOGhwzOG5wwuCkwSmD0wZnDM4anDM4b3DB4KLBJYPLBlcMrhpcM7hucMPgpsEtg9sGdwzuGtwzuG/wwOChwSODxwZPDJ4aPDN4bvDC4KXBKwMMXhu8MXhr8M7gvcEHg48Gnww+G3wx+GrwzeC7wQ+Dnwa/DH4b/DH4a/wLNhliMtRkmMlwkxEmI01GmYw2GWMy1mScyXiTCSYDJhNNJplMNpliMtVkmsl0kxkmM01mmcw2mWMy12SeyXyTBSYLTRaZLDZZYrLUZJnJcpMVJitNVpmsNlljstZkncl6kw0mG002mWw22WKy1WSbyXaTHSY7TXaZ7DbZY7LXRDDpmIgmkolsopioJpqJbmKYmCaWiW3SNXFMXBPPxDcJTEKTyCQ2SUxSk8wkNylMSpOeSWVSm/RNGpPWZNBkn8l+kwMmB00OmRw2OWJy1OSYyXGTEyYnTU6ZnDY5Y3LW5JzJeZMLJhdNLplcNrlictXkmsl1kxsmN01umdw2uWNy1+SeyX2TByYPTR6ZPDZ5YvLU5JnJc5MXJi9NXplg8trkjclbk3cm700+mHw0+WTy2eSLyVeTbybfTX6Y/DT5ZfLb5I/JX/NfsMUQi6EWwyyGW4ywGGkxymK0xRiLsRbjLMZbTLAYsJhoMclissUUi6kW0yymW8ywmGkxy2K2xRyLuRbzLOZbLLBYaLHIYrHFEoulFsssllussFhpscpitcUai7UW6yzWW2yw2GixyWKzxRaLrRbbLLZb7LDYabHLYrfFHou9FoJFx0K0kCxkC8VCtdAsdAvDwrSwLGyLroVj4Vp4Fr5FYBFaRBaxRWKRWmQWuUVhUVr0LCqL2qJv0Vi0FoMW+yz2WxywOGhxyOKwxRGLoxbHLI5bnLA4aXHK4rTFGYuzFucszltcsLhoccnissUVi6sW1yyuW9ywuGlxy+K2xR2Luxb3LO5bPLB4aPHI4rHFE4unFs8snlu8sHhp8coCi9cWbyzeWryzeG/xweKjxSeLzxZfLL5afLP4bvHD4qfFL4vfFn8s/lr/gm2G2Ay1GWYz3GaEzUibUTajbcbYjLUZZzPeZoLNgM1Em0k2k22m2Ey1mWYz3WaGzUybWTazbebYzLWZZzPfZoHNQptFNottltgstVlms9xmhc1Km1U2q23W2Ky1WWez3maDzUabTTabbbbYbLXZZrPdZofNTptdNrtt9tjstRFsOjaijWQj2yg2qo1mo9sYNqaNZWPbdG0cG9fGs/FtApvQJrKJbRKb1CazyW0Km9KmZ1PZ1DZ9m8amtRm02Wez3+aAzUGbQzaHbY7YHLU5ZnPc5oTNSZtTNqdtztictTlnc97mgs1Fm0s2l22u2Fy1uWZz3eaGzU2bWza3be7Y3LW5Z3Pf5oHNQ5tHNo9tntg8tXlm89zmhc1Lm1c22Ly2eWPz1uadzXubDzYfbT7ZfLb5YvPV5pvNd5sfNj9tftn8tvlj89f+F9xlSJehXYZ1Gd5lRJeRXUZ1Gd1lTJexXcZ1Gd9lQpeBLhO7TOoyucuULlO7TOsyvcuMLjO7zOoyu8ucLnO7zOsyv8uCLgu7LOqyuMuSLku7LOuyvMuKLiu7rOqyusuaLmu7rOuyvsuGLhu7bOqyucuWLlu7bOuyvcuOLju77Oqyu8ueLnu7CF06XcQuUhe5i9JF7aJ10bsYXcwuVhe7S7eL08Xt4nXxuwRdwi5Rl7hL0iXtknXJuxRdyi69LlWXuku/S9Ol7TLYZV+X/V0OdDnY5VCXw12OdDna5ViX411OdDnZ5VSX013OdDnb5VyX810udLnY5VKXy12udLna5VqX611udLnZ5VaX213udLnb5V6X+10edHnY5VGXx12edHna5VmX511edHnZ5VUXurzu8qbL2y7vurzv8qHLxy6funzu8qXL1y7funzv8qPLzy6/uvzu8qfL3+6/YIchDkMdhjkMdxjhMNJhlMNohzEOYx3GOYx3mOAw4DDRYZLDZIcpDlMdpjlMd5jhMNNhlsNshzkOcx3mOcx3WOCw0GGRw2KHJQ5LHZY5LHdY4bDSYZXDaoc1Dmsd1jmsd9jgsNFhk8Nmhy0OWx22OWx32OGw02GXw26HPQ57HQSHjoPoIDnIDoqD6qA56A6Gg+lgOdgOXQfHwXXwHHyHwCF0iBxih8QhdcgccofCoXToOVQOtUPfoXFoHQYd9jnsdzjgcNDhkMNhhyMORx2OORx3OOFw0uGUw2mHMw5nHc45nHe44HDR4ZLDZYcrDlcdrjlcd7jhcNPhlsNthzsOdx3uOdx3eODw0OGRw2OHJw5PHZ45PHd44fDS4ZUDDq8d3ji8dXjn8N7hg8NHh08Onx2+OHx1+Obw3eGHw0+HXw6/Hf44/HX+BbsMcRnqMsxluMsIl5Euo1xGu4xxGesyzmW8ywSXAZeJLpNcJrtMcZnqMs1lussMl5kus1xmu8xxmesyz2W+ywKXhS6LXBa7LHFZ6rLMZbnLCpeVLqtcVruscVnrss5lvcsGl40um1w2u2xx2eqyzWW7yw6XnS67XHa77HHZ6yK4dFxEF8lFdlFcVBfNRXcxXEwXy8V26bo4Lq6L5+K7BC6hS+QSuyQuqUvmkrsULqVLz6VyqV36Lo1L6zLoss9lv8sBl4Muh1wOuxxxOepyzOW4ywmXky6nXE67nHE563LO5bzLBZeLLpdcLrtccbnqcs3lussNl5sut1xuu9xxuetyz+W+ywOXhy6PXB67PHF56vLM5bnLC5eXLq9ccHnt8sblrcs7l/cuH1w+unxy+ezyxeWryzeX7y4/XH66/HL57fLH5a/7L9hjiMdQj2Eewz1GeIz0GOUx2mOMx1iPcR7jPSZ4DHhM9JjkMdljisdUj2ke0z1meMz0mOUx22OOx1yPeR7zPRZ4LPRY5LHYY4nHUo9lHss9Vnis9Fjlsdpjjcdaj3Ue6z02eGz02OSx2WOLx1aPbR7bPXZ47PTY5bHbY4/HXg/Bo+MhekgesofioXpoHrqH4WF6WB62R9fD8XA9PA/fI/AIPSKP2CPxSD0yj9yj8Cg9eh6VR+3R92g8Wo9Bj30e+z0OeBz0OORx2OOIx1GPYx7HPU54nPQ45XHa44zHWY9zHuc9Lnhc9LjkcdnjisdVj2se1z1ueNz0uOVx2+OOx12Pex73PR54PPR45PHY44nHU49nHs89Xni89Hjlgcdrjzcebz3eebz3+ODx0eOTx2ePLx5fPb55fPf44fHT45fHb48/Hn+9f8E+Q3yG+gzzGe4zwmekzyif0T5jfMb6jPMZ7zPBZ8Bnos8kn8k+U3ym+kzzme4zw2emzyyf2T5zfOb6zPOZ77PAZ6HPIp/FPkt8lvos81nus8Jnpc8qn9U+a3zW+qzzWe+zwWejzyafzT5bfLb6bPPZ7rPDZ6fPLp/dPnt89voIPh0f0UfykX0UH9VH89F9DB/Tx/Kxfbo+jo/r4/n4PoFP6BP5xD6JT+qT+eQ+hU/p0/OpfGqfvk/j0/oM+uzz2e9zwOegzyGfwz5HfI76HPM57nPC56TPKZ/TPmd8zvqc8znvc8Hnos8ln8s+V3yu+lzzue5zw+emzy2f2z53fO763PO57/PA56HPI5/HPk98nvo883nu88Lnpc8rH3xe+7zxeevzzue9zwefjz6ffD77fPH56vPN57vPD5+fPr98fvv88fnr/wsOGBIwNGBYwPCAEQEjA0YFjA4YEzA2YFzA+IAJAQMBEwMmBUwOmBIwNWBawPSAGQEzA2YFzA6YEzA3YF7A/IAFAQsDFgUsDlgSsDRgWcDygBUBKwNWBawOWBOwNmBdwPqADQEbAzYFbA7YErA1YFvA9oAdATsDdgXsDtgTsDdACOgEiAFSgBygBKgBWoAeYASYAVaAHdANcALcAC/ADwgCwoAoIA5IAtKALCAPKALKgF5AFVAH9AOagDZgMGBfwP6AAwEHAw4FHA44EnA04FjA8YATAScDTgWcDjgTcDbgXMD5gAsBFwMuBVwOuBJwNeBawPWAGwE3A24F3A64E3A34F7A/YAHAQ8DHgU8DngS8DTgWcDzgBcBLwNeBRDwOuBNwNuAdwHvAz4EfAz4FPA54EvA14BvAd8DfgT8DPgV8DvgT8Df4F9wyJCQoSHDQoaHjAgZGTIqZHTImJCxIeNCxodMCBkImRgyKWRyyJSQqSHTQqaHzAiZGTIrZHbInJC5IfNC5ocsCFkYsihkcciSkKUhy0KWh6wIWRmyKmR1yJqQtSHrQtaHbAjZGLIpZHPIlpCtIdtCtofsCNkZsitkd8iekL0hQkgnRAyRQuQQJUQN0UL0ECPEDLFC7JBuiBPihnghfkgQEoZEIXFIEpKGZCF5SBFShvRCqpA6pB/ShLQhgyH7QvaHHAg5GHIo5HDIkZCjIcdCjoecCDkZcirkdMiZkLMh50LOh1wIuRhyKeRyyJWQqyHXQq6H3Ai5GXIr5HbInZC7IfdC7oc8CHkY8ijkcciTkKchz0Keh7wIeRnyKoSQ1yFvQt6GvAt5H/Ih5GPIp5DPIV9CvoZ8C/ke8iPkZ8ivkN8hf0L+hv+CI4ZEDI0YFjE8YkTEyIhREaMjxkSMjRgXMT5iQsRAxMSISRGTI6ZETI2YFjE9YkbEzIhZEbMj5kTMjZgXMT9iQcTCiEURiyOWRCyNWBaxPGJFxMqIVRGrI9ZErI1YF7E+YkPExohNEZsjtkRsjdgWsT1iR8TOiF0RuyP2ROyNECI6EWKEFCFHKBFqhBahRxgRZoQVYUd0I5wIN8KL8COCiDAiiogjkog0IovII4qIMqIXUUXUEf2IJqKNGIzYF7E/4kDEwYhDEYcjjkQcjTgWcTziRMTJiFMRpyPORJyNOBdxPuJCxMWISxGXI65EXI24FnE94kbEzYhbEbcj7kTcjbgXcT/iQcTDiEcRjyOeRDyNeBbxPOJFxMuIVxFEvI54E/E24l3E+4gPER8jPkV8jvgS8TXiW8T3iB8RPyN+RfyO+BPxN/oXHDMkZmjMsJjhMSNiRsaMihkdMyZmbMy4mPExE2IGYibGTIqZHDMlZmrMtJjpMTNiZsbMipkdMydmbsy8mPkxC2IWxiyKWRyzJGZpzLKY5TErYlbGrIpZHbMmZm3Mupj1MRtiNsZsitkcsyVma8y2mO0xO2J2xuyK2R2zJ2ZvjBDTiRFjpBg5RolRY7QYPcaIMWOsGDumG+PEuDFejB8TxIQxUUwck8SkMVlMHlPElDG9mCqmjunHNDFtzGDMvpj9MQdiDsYcijkccyTmaMyxmOMxJ2JOxpyKOR1zJuZszLmY8zEXYi7GXIq5HHMl5mrMtZjrMTdibsbcirkdcyfmbsy9mPsxD2IexjyKeRzzJOZpzLOY5zEvYl7GvIoh5nXMm5i3Me9i3sd8iPkY8ynmc8yXmK8x32K+x/yI+RnzK+Z3zJ+Yv/G/4IQhCUMThiUMTxiRMDJhVMLohDEJYxPGJYxPmJAwkDAxYVLC5IQpCVMTpiVMT5iRMDNhVsLshDkJcxPmJcxPWJCwMGFRwuKEJQlLE5YlLE9YkbAyYVXC6oQ1CWsT1iWsT9iQsDFhU8LmhC0JWxO2JWxP2JGwM2FXwu6EPQl7E4SEToKYICXICUqCmqAl6AlGgplgJdgJ3QQnwU3wEvyEICFMiBLihCQhTcgS8oQioUzoJVQJdUI/oUloEwYT9iXsTziQcDDhUMLhhCMJRxOOJRxPOJFwMuFUwumEMwlnE84lnE+4kHAx4VLC5YQrCVcTriVcT7iRcDPhVsLthDsJdxPuJdxPeJDwMOFRwuOEJwlPE54lPE94kfAy4VUCCa8T3iS8TXiX8D7hQ8LHhE8JnxO+JHxN+JbwPeFHws+EXwm/E/4k/E3+BacMSRmaMixleMqIlJEpo1JGp4xJGZsyLmV8yoSUgZSJKZNSJqdMSZmaMi1lesqMlJkps1Jmp8xJmZsyL2V+yoKUhSmLUhanLElZmrIsZXnKipSVKatSVqesSVmbsi5lfcqGlI0pm1I2p2xJ2ZqyLWV7yo6UnSm7Unan7EnZmyKkdFLEFClFTlFS1BQtRU8xUswUK8VO6aY4KW6Kl+KnBClhSpQSpyQpaUqWkqcUKWVKL6VKqVP6KU1KmzKYsi9lf8qBlIMph1IOpxxJOZpyLOV4yomUkymnUk6nnEk5m3Iu5XzKhZSLKZdSLqdcSbmaci3lesqNlJspt1Jup9xJuZtyL+V+yoOUhymPUh6nPEl5mvIs5XnKi5SXKa9SSHmd8iblbcq7lPcpH1I+pnxK+ZzyJeVryreU7yk/Un6m/Er5nfIn5W/6LzhjSMbQjGEZwzNGZIzMGJUxOmNMxtiMcRnjMyZkDGRMzJiUMTljSsbUjGkZ0zNmZMzMmJUxO2NOxtyMeRnzMxZkLMxYlLE4Y0nG0oxlGcszVmSszFiVsTpjTcbajHUZ6zM2ZGzM2JSxOWNLxtaMbRnbM3Zk7MzYlbE7Y0/G3gwho5MhZkgZcoaSoWZoGXqGkWFmWBl2RjfDyXAzvAw/I8gIM6KMOCPJSDOyjDyjyCgzehlVRp3Rz2gy2ozBjH0Z+zMOZBzMOJRxOONIxtGMYxnHM05knMw4lXE640zG2YxzGeczLmRczLiUcTnjSsbVjGsZ1zNuZNzMuJVxO+NOxt2Mexn3Mx5kPMx4lPE440nG04xnGc8zXmS8zHiVQcbrjDcZbzPeZbzP+JDxMeNTxueMLxlfM75lfM/4kfEz41fG74w/GX+zf8E5Q3KG5gzLGZ4zImdkzqic0TljcsbmjMsZnzMhZyBnYs6knMk5U3Km5kzLmZ4zI2dmzqyc2TlzcubmzMuZn7MgZ2HOopzFOUtyluYsy1mesyJnZc6qnNU5a3LW5qzLWZ+zIWdjzqaczTlbcrbmbMvZnrMjZ2fOrpzdOXty9uYIOZ0cMUfKkXOUHDVHy9FzjBwzx8qxc7o5To6b4+X4OUFOmBPlxDlJTpqT5eQ5RU6Z08upcuqcfk6T0+YM5uzL2Z9zIOdgzqGcwzlHco7mHMs5nnMi52TOqZzTOWdyzuacyzmfcyHnYs6lnMs5V3Ku5lzLuZ5zI+dmzq2c2zl3cu7m3Mu5n/Mg52HOo5zHOU9ynuY8y3me8yLnZc6rHHJe57zJeZvzLud9zoecjzmfcj7nfMn5mvMt53vOj5yfOb9yfuf8yfmb/wsuGFIwtGBYwfCCEQUjC0YVjC4YUzC2YFzB+IIJBQMFEwsmFUwumFIwtWBawfSCGQUzC2YVzC6YUzC3YF7B/IIFBQsLFhUsLlhSsLRgWcHyghUFKwtWFawuWFOwtmBdwfqCDQUbCzYVbC7YUrC1YFvB9oIdBTsLdhXsLthTsLdAKOgUiAVSgVygFKgFWoFeYBSYBVaBXdAtcArcAq/ALwgKwoKoIC5ICtKCrCAvKArKgl5BVVAX9AuagrZgsGBfwf6CAwUHCw4VHC44UnC04FjB8YITBScLThWcLjhTcLbgXMH5ggsFFwsuFVwuuFJwteBawfWCGwU3C24V3C64U3C34F7B/YIHBQ8LHhU8LnhS8LTgWcHzghcFLwteFVDwuuBNwduCdwXvCz4UfCz4VPC54EvB14JvBd8LfhT8LPhV8LvgT8Hf4l9wyZCSoSXDSoaXjCgZWTKqZHTJmJKxJeNKxpdMKBkomVgyqWRyyZSSqSXTSqaXzCiZWTKrZHbJnJK5JfNK5pcsKFlYsqhkccmSkqUly0qWl6woWVmyqmR1yZqStSXrStaXbCjZWLKpZHPJlpKtJdtKtpfsKNlZsqtkd8mekr0lQkmnRCyRSuQSpUQt0Ur0EqPELLFK7JJuiVPilnglfklQEpZEJXFJUpKWZCV5SVFSlvRKqpK6pF/SlLQlgyX7SvaXHCg5WHKo5HDJkZKjJcdKjpecKDlZcqrkdMmZkrMl50rOl1wouVhyqeRyyZWSqyXXSq6X3Ci5WXKr5HbJnZK7JfdK7pc8KHlY8qjkccmTkqclz0qel7woeVnyqoSS1yVvSt6WvCt5X/Kh5GPJp5LPJV9KvpZ8K/le8qPkZ8mvkt8lf0r+lv+CewzpMbTHsB7De4zoMbLHqB6je4zpMbbHuB7je0zoMdBjYo9JPSb3mNJjao9pPab3mNFjZo9ZPWb3mNNjbo95Peb3WNBjYY9FPRb3WNJjaY9lPZb3WNFjZY9VPVb3WNNjbY91Pdb32NBjY49NPTb32NJja49tPbb32NFjZ49dPXb32NNjbw+hR6eH2EPqIfdQeqg9tB56D6OH2cPqYffo9nB6uD28Hn6PoEfYI+oR90h6pD2yHnmPokfZo9ej6lH36PdoerQ9Bnvs67G/x4EeB3sc6nG4x5EeR3sc63G8x4keJ3uc6nG6x5keZ3uc63G+x4UeF3tc6nG5x5UeV3tc63G9x40eN3vc6nG7x50ed3vc63G/x4MeD3s86vG4x5MeT3s86/G8x4seL3u86kGP1z3e9Hjb412P9z0+9PjY41OPzz2+9Pja41uP7z1+9PjZ41eP3z3+9Pjb+xdcMaRiaMWwiuEVIypGVoyqGF0xpmJsxbiK8RUTKgYqJlZMqphcMaViasW0iukVMypmVsyqmF0xp2JuxbyK+RULKhZWLKpYXLGkYmnFsorlFSsqVlasqlhdsaZibcW6ivUVGyo2Vmyq2FyxpWJrxbaK7RU7KnZW7KrYXbGnYm+FUNGpECukCrlCqVArtAq9wqgwK6wKu6Jb4VS4FV6FXxFUhBVRRVyRVKQVWUVeUVSUFb2KqqKu6Fc0FW3FYMW+iv0VByoOVhyqOFxxpOJoxbGK4xUnKk5WnKo4XXGm4mzFuYrzFRcqLlZcqrhccaXiasW1iusVNypuVtyquF1xp+Juxb2K+xUPKh5WPKp4XPGk4mnFs4rnFS8qXla8qqDidcWbircV7yreV3yo+FjxqeJzxZeKrxXfKr5X/Kj4WfGr4nfFn4q/1b/gmiE1Q2uG1QyvGVEzsmZUzeiaMTVja8bVjK+ZUDNQM7FmUs3kmik1U2um1UyvmVEzs2ZWzeyaOTVza+bVzK9ZULOwZlHN4polNUtrltUsr1lRs7JmVc3qmjU1a2vW1ayv2VCzsWZTzeaaLTVba7bVbK/ZUbOzZlfN7po9NXtrhJpOjVgj1cg1So1ao9XoNUaNWWPV2DXdGqfGrfFq/JqgJqyJauKapCatyWrymqKmrOnVVDV1Tb+mqWlrBmv21eyvOVBzsOZQzeGaIzVHa47VHK85UXOy5lTN6ZozNWdrztWcr7lQc7HmUs3lmis1V2uu1VyvuVFzs+ZWze2aOzV3a+7V3K95UPOw5lHN45onNU9rntU8r3lR87LmVQ01r2ve1LyteVfzvuZDzceaTzWfa77UfK35VvO95kfNz5pfNb9r/tT8rf8F9xnSZ2ifYX2G9xnRZ2SfUX1G9xnTZ2yfcX3G95nQZ6DPxD6T+kzuM6XP1D7T+kzvM6PPzD6z+szuM6fP3D7z+szvs6DPwj6L+izus6TP0j7L+izvs6LPyj6r+qzus6bP2j7r+qzvs6HPxj6b+mzus6XP1j7b+mzvs6PPzj67+uzus6fP3j5Cn04fsY/UR+6j9FH7aH30PkYfs4/Vx+7T7eP0cft4ffw+QZ+wT9Qn7pP0SftkffI+RZ+yT69P1afu0+/T9Gn7DPbZ12d/nwN9DvY51OdwnyN9jvY51ud4nxN9TvY51ed0nzN9zvY51+d8nwt9Lva51Odynyt9rva51ud6nxt9bva51ed2nzt97va51+d+nwd9HvZ51Odxnyd9nvZ51ud5nxd9XvZ51Yc+r/u86fO2z7s+7/t86POxz6c+n/t86fO1z7c+3/v86POzz68+v/v86fO3/y+4YUjD0IZhDcMbRjSMbBjVMLphTMPYhnEN4xsmNAw0TGyY1DC5YUrD1IZpDdMbZjTMbJjVMLthTsPchnkN8xsWNCxsWNSwuGFJw9KGZQ3LG1Y0rGxY1bC6YU3D2oZ1DesbNjRsbNjUsLlhS8PWhm0N2xt2NOxs2NWwu2FPw94GoaHTIDZIDXKD0qA2aA16g9FgNlgNdkO3wWlwG7wGvyFoCBuihrghaUgbsoa8oWgoG3oNVUPd0G9oGtqGwYZ9DfsbDjQcbDjUcLjhSMPRhmMNxxtONJxsONVwuuFMw9mGcw3nGy40XGy41HC54UrD1YZrDdcbbjTcbLjVcLvhTsPdhnsN9xseNDxseNTwuOFJw9OGZw3PG140vGx41UDD64Y3DW8b3jW8b/jQ8LHhU8Pnhi8NXxu+NXxv+NHws+FXw++GPw1/m3/BLUNahrYMaxneMqJlZMuoltEtY1rGtoxrGd8yoWWgZWLLpJbJLVNaprZMa5neMqNlZsusltktc1rmtsxrmd+yoGVhy6KWxS1LWpa2LGtZ3rKiZWXLqpbVLWta1rasa1nfsqFlY8umls0tW1q2tmxr2d6yo2Vny66W3S17Wva2CC2dFrFFapFblBa1RWvRW4wWs8VqsVu6LU6L2+K1+C1BS9gStcQtSUvakrXkLUVL2dJrqVrqln5L09K2DLbsa9nfcqDlYMuhlsMtR1qOthxrOd5youVky6mW0y1nWs62nGs533Kh5WLLpZbLLVdarrZca7necqPlZsutltstd1ruttxrud/yoOVhy6OWxy1PWp62PGt53vKi5WXLqxZaXre8aXnb8q7lfcuHlo8tn1o+t3xp+dryreV7y4+Wny2/Wn63/Gn52/4LHmTIIEMHGTbI8EFGDDJykFGDjB5kzCBjBxk3yPhBJgwyMMjEQSYNMnmQKYNMHWTaINMHmTHIzEFmDTJ7kDmDzB1k3iDzB1kwyML/M0QPCGwsAAAFT9b+2rZt27bNrJ01slmm1qvty/zOFabDog6LOyzpsLTDsg7LO6zosLLDqg6rO6zpsLbDug7rO2zosLHDpg6bO2zpsLXDtg7bO+zosLPDrg67O+zpsLfDvg77OxzocLDDoQ6HOxzpcLTDsQ7HO5zocLLDqQ6nO5zpcLbDuQ7nO1zocLHDpQ6XO1zpcLXDtQ7XO9zocLPDrQ63O9zpcLfDvQ73O3Q6CB3EDlIHuYPSQe2gddA7GB3MDlYHu4PTodvB7eB18DsEHcIOUYe4Q9Ih7ZB16HXIO/Q7FB3KDlWHukPToe0w6PCgw8MOjzo87vCkw9MOzzo87/Ciw8sOrzrQ4XWHNx3ednjX4X2HDx0+dvjU4XOHLx2+dvjW4XuHHx1+dvjV4XeHPx3+dv4FCwwRGCrwn8AwgeECIwRGCowSGC0wRmCswDiB8QITBCYKTBKYLDBFYKrANIHpAjMEZgrMEpgtMEdgrsA8gfkCCwQWCiwSWCywRGCpwDKB5QIrBFYKrBJYLbBGYK3AOoH1AhsENgpsEtgssEVgq8A2ge0COwR2CuwS2C2wR2CvwD6B/QIHBA4KHBI4LHBE4KjAMYHjAicETgqcEjgtcEbgrMA5gfMCFwQuClwSuCxwReCqwDWB6wI3BG4K3BK4LXBH4K7APYH7Ah0BQUAUkARkAUVAFdAEdAFDwBSwBGwBR6Ar4Ap4Ar5AIBAKRAKxQCKQCmQCPYFcoC9QCJQClUAt0Ai0AgOBBwIPBR4JPBZ4IvBU4JnAc4EXAi8FXgkg8FrgjcBbgXcC7wU+CHwU+CTwWeCLwFeBbwLfBX4I/BT4JfBb4I/AX+FfsMgQkaEi/4kMExkuMkJkpMgokdEiY0TGiowTGS8yQWSiyCSRySJTRKaKTBOZLjJDZKbILJHZInNE5orME5kvskBkocgikcUiS0SWiiwTWS6yQmSlyCqR1SJrRNaKrBNZL7JBZKPIJpHNIltEtopsE9kuskNkp8gukd0ie0T2iuwT2S9yQOSgyCGRwyJHRI6KHBM5LnJC5KTIKZHTImdEzoqcEzkvckHkosglkcsiV0SuilwTuS5yQ+SmyC2R2yJ3RO6K3BO5L9IREUREEUlEFlFEVBFNRBcxREwRS8QWcUS6Iq6IJ+KLBCKhSCQSiyQiqUgm0hPJRfoihUgpUonUIo1IKzIQeSDyUOSRyGORJyJPRZ6JPBd5IfJS5JUIIq9F3oi8FXkn8l7kg8hHkU8in0W+iHwV+SbyXeSHyE+RXyK/Rf6I/BX/BUsMkRgq8Z/EMInhEiMkRkqMkhgtMUZirMQ4ifESEyQmSkySmCwxRWKqxDSJ6RIzJGZKzJKYLTFHYq7EPIn5EgskFkosklgssURiqcQyieUSKyRWSqySWC2xRmKtxDqJ9RIbJDZKbJLYLLFFYqvENontEjskdkrsktgtsUdir8Q+if0SByQOShySOCxxROKoxDGJ4xInJE5KnJI4LXFG4qzEOYnzEhckLkpckrgscUXiqsQ1iesSNyRuStySuC1xR+KuxD2J+xIdCUFClJAkZAlFQpXQJHQJQ8KUsCRsCUeiK+FKeBK+RCARSkQSsUQikUpkEj2JXKIvUUiUEpVELdFItBIDiQcSDyUeSTyWeCLxVOKZxHOJFxIvJV5JIPFa4o3EW4l3Eu8lPkh8lPgk8Vnii8RXiW8S3yV+SPyU+CXxW+KPxF/pX7DMEJmhMv/JDJMZLjNCZqTMKJnRMmNkxsqMkxkvM0FmoswkmckyU2SmykyTmS4zQ2amzCyZ2TJzZObKzJOZL7NAZqHMIpnFMktklsosk1kus0JmpcwqmdUya2TWyqyTWS+zQWajzCaZzTJbZLbKbJPZLrNDZqfMLpndMntk9srsk9kvc0DmoMwhmcMyR2SOyhyTOS5zQuakzCmZ0zJnZM7KnJM5L3NB5qLMJZnLMldkrspck7kuc0Pmpswtmdsyd2TuytyTuS/TkRFkRBlJRpZRZFQZTUaXMWRMGUvGlnFkujKujCfjywQyoUwkE8skMqlMJtOTyWX6MoVMKVPJ1DKNTCszkHkg81DmkcxjmScyT2WeyTyXeSHzUuaVDDKvZd7IvJV5J/Ne5oPMR5lPMp9lvsh8lfkm813mh8xPmV8yv2X+yPyV/wUrDFEYqvCfwjCF4QojFEYqjFIYrTBGYazCOIXxChMUJipMUpisMEVhqsI0hekKMxRmKsxSmK0wR2GuwjyF+QoLFBYqLFJYrLBEYanCMoXlCisUViqsUlitsEZhrcI6hfUKGxQ2KmxS2KywRWGrwjaF7Qo7FHYq7FLYrbBHYa/CPoX9CgcUDiocUjiscEThqMIxheMKJxROKpxSOK1wRuGswjmF8woXFC4qXFK4rHBF4arCNYXrCjcUbircUritcEfhrsI9hfsKHQVBQVSQFGQFRUFV0BR0BUPBVLAUbAVHoavgKngKvkKgECpECrFCopAqZAo9hVyhr1AolAqVQq3QKLQKA4UHCg8VHik8Vnii8FThmcJzhRcKLxVeKaDwWuGNwluFdwrvFT4ofFT4pPBZ4YvCV4VvCt8Vfij8VPil8Fvhj8Jf5V+wyhCVoSr/qQxTGa4yQmWkyiiV0SpjVMaqjFMZrzJBZaLKJJXJKlNUpqpMU5muMkNlpsosldkqc1TmqsxTma+yQGWhyiKVxSpLVJaqLFNZrrJCZaXKKpXVKmtU1qqsU1mvskFlo8omlc0qW1S2qmxT2a6yQ2Wnyi6V3Sp7VPaq7FPZr3JA5aDKIZXDKkdUjqocUzmuckLlpMopldMqZ1TOqpxTOa9yQeWiyiWVyypXVK6qXFO5rnJD5abKLZXbKndU7qrcU7mv0lERVEQVSUVWUVRUFU1FVzFUTBVLxVZxVLoqroqn4qsEKqFKpBKrJCqpSqbSU8lV+iqFSqlSqdQqjUqrMlB5oPJQ5ZHKY5UnKk9Vnqk8V3mh8lLllQoqr1XeqLxVeafyXuWDykeVTyqfVb6ofFX5pvJd5YfKT5VfKr9V/qj8Vf8FawzRGKrxn8YwjeEaIzRGaozSGK0xRmOsxjiN8RoTNCZqTNKYrDFFY6rGNI3pGjM0ZmrM0pitMUdjrsY8jfkaCzQWaizSWKyxRGOpxjKN5RorNFZqrNJYrbFGY63GOo31Ghs0Nmps0tissUVjq8Y2je0aOzR2auzS2K2xR2Ovxj6N/RoHNA5qHNI4rHFE46jGMY3jGic0Tmqc0jitcUbjrMY5jfMaFzQualzSuKxxReOqxjWN6xo3NG5q3NK4rXFH467GPY37Gh0NQUPUkDRkDUVD1dA0dA1Dw9SwNGwNR6Or4Wp4Gr5GoBFqRBqxRqKRamQaPY1co69RaJQalUat0Wi0GgONBxoPNR5pPNZ4ovFU45nGc40XGi81Xmmg8VrjjcZbjXca7zU+aHzU+KTxWeOLxleNbxrfNX5o/NT4pfFb44/GX+1fsM4QnaE6/+kM0xmuM0JnpM4ondE6Y3TG6ozTGa8zQWeiziSdyTpTdKbqTNOZrjNDZ6bOLJ3ZOnN05urM05mvs0Bnoc4incU6S3SW6izTWa6zQmelziqd1TprdNbqrNNZr7NBZ6POJp3NOlt0tups09mus0Nnp84und06e3T26uzT2a9zQOegziGdwzpHdI7qHNM5rnNC56TOKZ3TOmd0zuqc0zmvc0Hnos4lncs6V3Su6lzTua5zQ+emzi2d2zp3dO7q3NO5r9PREXREHUlH1lF0VB1NR9cxdEwdS8fWcXS6Oq6Op+PrBDqhTqQT6yQ6qU6m09PJdfo6hU6pU+nUOo1OqzPQeaDzUOeRzmOdJzpPdZ7pPNd5ofNS55UOOq913ui81Xmn817ng85HnU86n3W+6HzV+abzXeeHzk+dXzq/df7o/NX/BRsMMRhq8J/BMIPhBiMMRhqMMhhtMMZgrME4g/EGEwwmGkwymGwwxWCqwTSD6QYzDGYazDKYbTDHYK7BPIP5BgsMFhosMlhssMRgqcEyg+UGKwxWGqwyWG2wxmCtwTqD9QYbDDYabDLYbLDFYKvBNoPtBjsMdhrsMthtsMdgr8E+g/0GBwwOGhwyOGxwxOCowTGD4wYnDE4anDI4bXDG4KzBOYPzBhcMLhpcMrhscMXgqsE1g+sGNwxuGtwyuG1wx+CuwT2D+wYdA8FANJAMZAPFQDXQDHQDw8A0sAxsA8ega+AaeAa+QWAQGkQGsUFikBpkBj2D3KBvUBiUBpVBbdAYtAYDgwcGDw0eGTw2eGLw1OCZwXODFwYvDV4ZYPDa4I3BW4N3Bu8NPhh8NPhk8Nngi8FXg28G3w1+GPw0+GXw2+CPwV/jX7DJEJOhJv+ZDDMZbjLCZKTJKJPRJmNMxpqMMxlvMsFkoskkk8kmU0ymmkwzmW4yw2SmySyT2SZzTOaazDOZb7LAZKHJIpPFJktMlposM1lussJkpckqk9Uma0zWmqwzWW+ywWSjySaTzSZbTLaabDPZbrLDZKfJLpPdJntM9prsM9lvcsDkoMkhk8MmR0yOmhwzOW5ywuSkySmT0yZnTM6anDM5b3LB5KLJJZPLJldMrppcM7lucsPkpsktk9smd0zumtwzuW/SMRFMRBPJRDZRTFQTzUQ3MUxME8vENnFMuiauiWfimwQmoUlkEpskJqlJZtIzyU36JoVJaVKZ1CaNSWsyMHlg8tDkkcljkycmT02emTw3eWHy0uSVCSavTd6YvDV5Z/Le5IPJR5NPJp9Nvph8Nflm8t3kh8lPk18mv03+mPw1/wVbDLEYavGfxTCL4RYjLEZajLIYbTHGYqzFOIvxFhMsJlpMsphsMcViqsU0i+kWMyxmWsyymG0xx2KuxTyL+RYLLBZaLLJYbLHEYqnFMovlFissVlqsslhtscZircU6i/UWGyw2Wmyy2GyxxWKrxTaL7RY7LHZa7LLYbbHHYq/FPov9FgcsDlocsjhsccTiqMUxi+MWJyxOWpyyOG1xxuKsxTmL8xYXLC5aXLK4bHHF4qrFNYvrFjcsblrcsrhtccfirsU9i/sWHQvBQrSQLGQLxUK10Cx0C8PCtLAsbAvHomvhWngWvkVgEVpEFrFFYpFaZBY9i9yib1FYlBaVRW3RWLQWA4sHFg8tHlk8tnhi8dTimcVzixcWLy1eWWDx2uKNxVuLdxbvLT5YfLT4ZPHZ4ovFV4tvFt8tflj8tPhl8dvij8Vf61+wzRCboTb/2QyzGW4zwmakzSib0TZjbMbajLMZbzPBZqLNJJvJNlNsptpMs5luM8Nmps0sm9k2c2zm2syzmW+zwGahzSKbxTZLbJbaLLNZbrPCZqXNKpvVNmts1tqss1lvs8Fmo80mm802W2y22myz2W6zw2anzS6b3TZ7bPba7LPZb3PA5qDNIZvDNkdsjtocszluc8LmpM0pm9M2Z2zO2pyzOW9zweaizSWbyzZXbK7aXLO5bnPD5qbNLZvbNnds7trcs7lv07ERbEQbyUa2UWxUG81GtzFsTBvLxrZxbLo2ro1n49sENqFNZBPbJDapTWbTs8lt+jaFTWlT2dQ2jU1rM7B5YPPQ5pHNY5snNk9tntk8t3lh89LmlQ02r23e2Ly1eWfz3uaDzUebTzafbb7YfLX5ZvPd5ofNT5tfNr9t/tj8tf8FOwxxGOrwn8Mwh+EOIxxGOoxyGO0wxmGswziH8Q4THCY6THKY7DDFYarDNIfpDjMcZjrMcpjtMMdhrsM8h/kOCxwWOixyWOywxGGpwzKH5Q4rHFY6rHJY7bDGYa3DOof1DhscNjpsctjssMVhq8M2h+0OOxx2Ouxy2O2wx2Gvwz6H/Q4HHA46HHI47HDE4ajDMYfjDiccTjqccjjtcMbhrMM5h/MOFxwuOlxyuOxwxeGqwzWH6w43HG463HK47XDH4a7DPYf7Dh0HwUF0kBxkB8VBddAcdAfDwXSwHGwHx6Hr4Dp4Dr5D4BA6RA6xQ+KQOmQOPYfcoe9QOJQOlUPt0Di0DgOHBw4PHR45PHZ44vDU4ZnDc4cXDi8dXjng8NrhjcNbh3cO7x0+OHx0+OTw2eGLw1eHbw7fHX44/HT45fDb4Y/DX+dfcJchXYZ2+a/LsC7Du4zoMrLLqC6ju4zpMrbLuC7ju0zoMrHLpC6Tu0zpMrXLtC7Tu8zoMrPLrC6zu8zpMrfLvC7zuyzosrDLoi6LuyzpsrTLsi7Lu6zosrLLqi6ru6zpsrbLui7ru2zosrHLpi6bu2zpsrXLti7bu+zosrPLri67u+zpsrfLvi77uxzocrDLoS6HuxzpcrTLsS7Hu5zocrLLqS6nu5zpcrbLuS7nu1zocrHLpS6Xu1zpcrXLtS7Xu9zocrPLrS63u9zpcrfLvS73u3S6CF3ELlIXuYvSRe2iddG7GF3MLlYXu4vTpdvF7eJ18bsEXcIuUZe4S9Il7ZJ16XXJu/S7FF3KLlWXukvTpe0y6PKgy8Muj7o87vKky9Muz7o87/Kiy8sur7rQ5XWXN13ednnX5X2XD10+dvnU5XOXL12+dvnW5XuXH11+dvnV5XeXP13+dv8FuwxxGeryn8swl+EuI1xGuoxyGe0yxmWsyziX8S4TXCa6THKZ7DLFZarLNJfpLjNcZrrMcpntMsdlrss8l/kuC1wWuixyWeyyxGWpyzKX5S4rXFa6rHJZ7bLGZa3LOpf1LhtcNrpsctnsssVlq8s2l+0uO1x2uuxy2e2yx2Wvyz6X/S4HXA66HHI57HLE5ajLMZfjLidcTrqccjntcsblrMs5l/MuF1wuulxyuexyxeWqyzWX6y43XG663HK57XLH5a7LPZf7Lh0XwUV0kVxkF8VFddFcdBfDxXSxXGwXx6Xr4rp4Lr5L4BK6RC6xS+KSumQuPZfcpe9SuJQulUvt0ri0LgOXBy4PXR65PHZ54vLU5ZnLc5cXLi9dXrng8trljctbl3cu710+uHx0+eTy2eWLy1eXby7fXX64/HT55fLb5Y/LX/dfsMcQj6Ee/3kM8xjuMcJjpMcoj9EeYzzGeozzGO8xwWOixySPyR5TPKZ6TPOY7jHDY6bHLI/ZHnM85nrM85jvscBjoccij8UeSzyWeizzWO6xwmOlxyqP1R5rPNZ6rPNY77HBY6PHJo/NHls8tnps89juscNjp8cuj90eezz2euzz2O9xwOOgxyGPwx5HPI56HPM47nHC46THKY/THmc8znqc8zjvccHjosclj8seVzyuelzzuO5xw+Omxy2P2x53PO563PO479HxEDxED8lD9lA8VA/NQ/cwPEwPy8P2cDy6Hq6H5+F7BB6hR+QReyQeqUfm0fPIPfoehUfpUXnUHo1H6zHweODx0OORx2OPJx5PPZ55PPd44fHS45UHHq893ni89Xjn8d7jg8dHj08enz2+eHz1+Obx3eOHx0+PXx6/Pf54/PX+BfsM8Rnq85/PMJ/hPiN8RvqM8hntM8ZnrM84n/E+E3wm+kzymewzxWeqzzSf6T4zfGb6zPKZ7TPHZ67PPJ/5Pgt8Fvos8lnss8Rnqc8yn+U+K3xW+qzyWe2zxmetzzqf9T4bfDb6bPLZ7LPFZ6vPNp/tPjt8dvrs8tnts8dnr88+n/0+B3wO+hzyOexzxOeozzGf4z4nfE76nPI57XPG56zPOZ/zPhd8Lvpc8rnsc8Xnqs81n+s+N3xu+tzyue1zx+euzz2f+z4dH8FH9JF8ZB/FR/XRfHQfw8f0sXxsH8en6+P6eD6+T+AT+kQ+sU/ik/pkPj2f3KfvU/iUPpVP7dP4tD4Dnwc+D30e+Tz2eeLz1OeZz3OfFz4vfV754PPa543PW593Pu99Pvh89Pnk89nni89Xn28+331++Pz0+eXz2+ePz1//X3DAkIChAf8FDAsYHjAiYGTAqIDRAWMCxgaMCxgfMCFgYsCkgMkBUwKmBkwLmB4wI2BmwKyA2QFzAuYGzAuYH7AgYGHAooDFAUsClgYsC1gesCJgZcCqgNUBawLWBqwLWB+wIWBjwKaAzQFbArYGbAvYHrAjYGfAroDdAXsC9gbsC9gfcCDgYMChgMMBRwKOBhwLOB5wIuBkwKmA0wFnAs4GnAs4H3Ah4GLApYDLAVcCrgZcC7gecCPgZsCtgNsBdwLuBtwLuB/QCRACxAApQA5QAtQALUAPMALMACvADnACugFugBfgBwQBYUAUEAckAWlAFtALyAP6AUVAGVAF1AFNQBswCHgQ8DDgUcDjgCcBTwOeBTwPeBHwMuBVAAGvA94EvA14F/A+4EPAx4BPAZ8DvgR8DfgW8D3gR8DPgF8BvwP+BPwN/gWHDAkZGvJfyLCQ4SEjQkaGjAoZHTImZGzIuJDxIRNCJoZMCpkcMiVkasi0kOkhM0JmhswKmR0yJ2RuyLyQ+SELQhaGLApZHLIkZGnIspDlIStCVoasClkdsiZkbci6kPUhG0I2hmwK2RyyJWRryLaQ7SE7QnaG7ArZHbInZG/IvpD9IQdCDoYcCjkcciTkaMixkOMhJ0JOhpwKOR1yJuRsyLmQ8yEXQi6GXAq5HHIl5GrItZDrITdCbobcCrkdcifkbsi9kPshnRAhRAyRQuQQJUQN0UL0ECPEDLFC7BAnpBvihnghfkgQEoZEIXFIEpKGZCG9kDykH1KElCFVSB3ShLQhg5AHIQ9DHoU8DnkS8jTkWcjzkBchL0NehRDyOuRNyNuQdyHvQz6EfAz5FPI55EvI15BvId9DfoT8DPkV8jvkT8jf8F9wxJCIoRH/RQyLGB4xImJkxKiI0RFjIsZGjIsYHzEhYmLEpIjJEVMipkZMi5geMSNiZsSsiNkRcyLmRsyLmB+xIGJhxKKIxRFLIpZGLItYHrEiYmXEqojVEWsi1kasi1gfsSFiY8SmiM0RWyK2RmyL2B6xI2JnxK6I3RF7IvZG7IvYH3Eg4mDEoYjDEUcijkYcizgecSLiZMSpiNMRZyLORpyLOB9xIeJixKWIyxFXIq5GXIu4HnEj4mbErYjbEXci7kbci7gf0YkQIsQIKUKOUCLUCC1CjzAizAgrwo5wIroRboQX4UcEEWFEFBFHJBFpRBbRi8gj+hFFRBlRRdQRTUQbMYh4EPEw4lHE44gnEU8jnkU8j3gR8TLiVQQRryPeRLyNeBfxPuJDxMeITxGfI75EfI34FvE94kfEz4hfEb8j/kT8jf4FxwyJGRrzX8ywmOExI2JGxoyKGR0zJmZszLiY8TETYibGTIqZHDMlZmrMtJjpMTNiZsbMipkdMydmbsy8mPkxC2IWxiyKWRyzJGZpzLKY5TErYlbGrIpZHbMmZm3Mupj1MRtiNsZsitkcsyVma8y2mO0xO2J2xuyK2R2zJ2ZvzL6Y/TEHYg7GHIo5HHMk5mjMsZjjMSdiTsacijkdcybmbMy5mPMxF2IuxlyKuRxzJeZqzLWY6zE3Ym7G3Iq5HXMn5m7MvZj7MZ0YIUaMkWLkGCVGjdFi9BgjxoyxYuwYJ6Yb48Z4MX5MEBPGRDFxTBKTxmQxvZg8ph9TxJQxVUwd08S0MYOYBzEPYx7FPI55EvM05lnM85gXMS9jXsUQ8zrmTczbmHcx72M+xHyM+RTzOeZLzNeYbzHfY37E/Iz5FfM75k/M3/hfcMKQhKEJ/yUMSxieMCJhZMKohNEJYxLGJoxLGJ8wIWFiwqSEyQlTEqYmTEuYnjAjYWbCrITZCXMS5ibMS5ifsCBhYcKihMUJSxKWJixLWJ6wImFlwqqE1QlrEtYmrEtYn7AhYWPCpoTNCVsStiZsS9iesCNhZ8KuhN0JexL2JuxL2J9wIOFgwqGEwwlHEo4mHEs4nnAi4WTCqYTTCWcSziacSzifcCHhYsKlhMsJVxKuJlxLuJ5wI+Fmwq2E2wl3Eu4m3Eu4n9BJEBLEBClBTlAS1AQtQU8wEswEK8FOcBK6CW6Cl+AnBAlhQpQQJyQJaUKW0EvIE/oJRUKZUCXUCU1CmzBIeJDwMOFRwuOEJwlPE54lPE94kfAy4VUCCa8T3iS8TXiX8D7hQ8LHhE8JnxO+JHxN+JbwPeFHws+EXwm/E/4k/E3+BacMSRma8l/KsJThKSNSRqaMShmdMiZlbMq4lPEpE1ImpkxKmZwyJWVqyrSU6SkzUmamzEqZnTInZW7KvJT5KQtSFqYsSlmcsiRlacqylOUpK1JWpqxKWZ2yJmVtyrqU9SkbUjambErZnLIlZWvKtpTtKTtSdqbsStmdsidlb8q+lP0pB1IOphxKOZxyJOVoyrGU4yknUk6mnEo5nXIm5WzKuZTzKRdSLqZcSrmcciXlasq1lOspN1JuptxKuZ1yJ+Vuyr2U+ymdFCFFTJFS5BQlRU3RUvQUI8VMsVLsFCelm+KmeCl+SpASpkQpcUqSkqZkKb2UPKWfUqSUKVVKndKktCmDlAcpD1MepTxOeZLyNOVZyvOUFykvU16lkPI65U3K25R3Ke9TPqR8TPmU8jnlS8rXlG8p31N+pPxM+ZXyO+VPyt/0X3DGkIyhGf9lDMsYnjEiY2TGqIzRGWMyxmaMyxifMSFjYsakjMkZUzKmZkzLmJ4xI2NmxqyM2RlzMuZmzMuYn7EgY2HGoozFGUsylmYsy1iesSJjZcaqjNUZazLWZqzLWJ+xIWNjxqaMzRlbMrZmbMvYnrEjY2fGrozdGXsy9mbsy9ifcSDjYMahjMMZRzKOZhzLOJ5xIuNkxqmM0xlnMs5mnMs4n3Eh42LGpYzLGVcyrmZcy7iecSPjZsatjNsZdzLuZtzLuJ/RyRAyxAwpQ85QMtQMLUPPMDLMDCvDznAyuhluhpfhZwQZYUaUEWckGWlGltHLyDP6GUVGmVFl1BlNRpsxyHiQ8TDjUcbjjCcZTzOeZTzPeJHxMuNVBhmvM95kvM14l/E+40PGx4xPGZ8zvmR8zfiW8T3jR8bPjF8ZvzP+ZPzN/gX3GNJjaI//egzrMbzHiB4je4zqMbrHmB5je4zrMb7HhB4Te0zqMbnHlB5Te0zrMb3HjB4ze8zqMbvHnB5ze8zrMb/Hgh4LeyzqsbjHkh5LeyzrsbzHih4re6zqsbrHmh5re6zrsb7Hhh4be2zqsbnHlh5be2zrsb3Hjh47e+zqsbvHnh57e+zrsb/HgR4HexzqcbjHkR5HexzrcbzHiR4ne5zqcbrHmR5ne5zrcb7HhR4Xe1zqcbnHlR5Xe1zrcb3HjR43e9zqcbvHnR53e9zrcb9Hp4fQQ+wh9ZB7KD3UHloPvYfRw+xh9bB7OD26PdweXg+/R9Aj7BH1iHskPdIeWY9ej7xHv0fRo+xR9ah7ND3aHoMeD3o87PGox+MeT3o87fGsx/MeL3q87PGqBz1e93jT422Pdz3e9/jQ42OPTz0+9/jS42uPbz2+9/jR42ePXz1+9/jT42/vX3DOkJyhOf/lDMsZnjMiZ2TOqJzROWNyxuaMyxmfMyFnYs6knMk5U3Km5kzLmZ4zI2dmzqyc2TlzcubmzMuZn7MgZ2HOopzFOUtyluYsy1mesyJnZc6qnNU5a3LW5qzLWZ+zIWdjzqaczTlbcrbmbMvZnrMjZ2fOrpzdOXty9ubsy9mfcyDnYM6hnMM5R3KO5hzLOZ5zIudkzqmc0zlncs7mnMs5n3Mh52LOpZzLOVdyruZcy7mecyPnZs6tnNs5d3Lu5tzLuZ/TyRFyxBwpR85RctQcLUfPMXLMHCvHznFyujlujpfj5wQ5YU6UE+ckOWlOltPLyXP6OUVOmVPl1DlNTpszyHmQ8zDnUc7jnCc5T3Oe5TzPeZHzMudVDjmvc97kvM15l/M+50POx5xPOZ9zvuR8zfmW8z3nR87PnF85v3P+5PzN/wX3GdJnaJ//+gzrM7zPiD4j+4zqM7rPmD5j+4zrM77PhD4T+0zqM7nPlD5T+0zrM73PjD4z+8zqM7vPnD5z+8zrM7/Pgj4L+yzqs7jPkj5L+yzrs7zPij4r+6zqs7rPmj5r+6zrs77Phj4b+2zqs7nPlj5b+2zrs73Pjj47++zqs7vPnj57++zrs7/PgT4H+xzqc7jPkT5H+xzrc7zPiT4n+5zqc7rPmT5n+5zrc77PhT4X+1zqc7nPlT5X+1zrc73PjT43+9zqc7vPnT53+9zrc79Pp4/QR+wj9ZH7KH3UPlofvY/Rx+xj9bH7OH26fdw+Xh+/T9An7BP1ifskfdI+WZ9en7xPv0/Rp+xT9an7NH3aPoM+D/o87POoz+M+T/o87fOsz/M+L/q87POqD31e93nT522fd33e9/nQ52OfT30+9/nS52ufb32+9/nR52efX31+9/nT52//X3DBkIKhBf8VDCsYXjCiYGTBqILRBWMKxhaMKxhfMKFgYsGkgskFUwqmFkwrmF4wo2BmwayC2QVzCuYWzCuYX7CgYGHBooLFBUsKlhYsK1hesKJgZcGqgtUFawrWFqwrWF+woWBjwaaCzQVbCrYWbCvYXrCjYGfBroLdBXsK9hbsK9hfcKDgYMGhgsMFRwqOFhwrOF5wouBkwamC0wVnCs4WnCs4X3Ch4GLBpYLLBVcKrhZcK7hecKPgZsGtgtsFdwruFtwruF/QKRAKxAKpQC5QCtQCrUAvMArMAqvALnAKugVugVfgFwQFYUFUEBckBWlBVtAryAv6BUVBWVAV1AVNQVswKHhQ8LDgUcHjgicFTwueFTwveFHwsuBVAQWvC94UvC14V/C+4EPBx4JPBZ8LvhR8LfhW8L3gR8HPgl8Fvwv+FPwt/gWXDCkZWvJfybCS4SUjSkaWjCoZXTKmZGzJuJLxJRNKJpZMKplcMqVkasm0kuklM0pmlswqmV0yp2RuybyS+SULShaWLCpZXLKkZGnJspLlJStKVpasKlldsqZkbcm6kvUlG0o2lmwq2VyypWRrybaS7SU7SnaW7CrZXbKnZG/JvpL9JQdKDpYcKjlccqTkaMmxkuMlJ0pOlpwqOV1ypuRsybmS8yUXSi6WXCq5XHKl5GrJtZLrJTdKbpbcKrldcqfkbsm9kvslnRKhRCyRSuQSpUQt0Ur0EqPELLFK7BKnpFvilnglfklQEpZEJXFJUpKWZCW9krykX1KUlCVVSV3SlLQlg5IHJQ9LHpU8LnlS8rTkWcnzkhclL0telVDyuuRNyduSdyXvSz6UfCz5VPK55EvJ15JvJd9LfpT8LPlV8rvkT8nf8l9wxZCKoRX/VQyrGF4xomJkxaiK0RVjKsZWjKsYXzGhYmLFpIrJFVMqplZMq5heMaNiZsWsitkVcyrmVsyrmF+xoGJhxaKKxRVLKpZWLKtYXrGiYmXFqorVFWsq1lasq1hfsaFiY8Wmis0VWyq2Vmyr2F6xo2Jnxa6K3RV7KvZW7KvYX3Gg4mDFoYrDFUcqjlYcqzhecaLiZMWpitMVZyrOVpyrOF9xoeJixaWKyxVXKq5WXKu4XnGj4mbFrYrbFXcq7lbcq7hf0akQKsQKqUKuUCrUCq1CrzAqzAqrwq5wKroVboVX4VcEFWFFVBFXJBVpRVbRq8gr+hVFRVlRVdQVTUVbMah4UPGw4lHF44onFU8rnlU8r3hR8bLiVQUVryveVLyteFfxvuJDxceKTxWfK75UfK34VvG94kfFz4pfFb8r/lT8rf4F1wypGVrzX82wmuE1I2pG1oyqGV0zpmZszbia8TUTaibWTKqZXDOlZmrNtJrpNTNqZtbMqpldM6dmbs28mvk1C2oW1iyqWVyzpGZpzbKa5TUralbWrKpZXbOmZm3Nupr1NRtqNtZsqtlcs6Vma822mu01O2p21uyq2V2zp2Zvzb6a/TUHag7WHKo5XHOk5mjNsZrjNSdqTtacqjldc6bmbM25mvM1F2ou1lyquVxzpeZqzbWa6zU3am7W3Kq5XXOn5m7NvZr7NZ0aoUaskWrkGqVGrdFq9Bqjxqyxauwap6Zb49Z4NX5NUBPWRDVxTVKT1mQ1vZq8pl9T1JQ1VU1d09S0NYOaBzUPax7VPK55UvO05lnN85oXNS9rXtVQ87rmTc3bmnc172s+1Hys+VTzueZLzdeabzXfa37U/Kz5VfO75k/N3/pfcMOQhqEN/zUMaxjeMKJhZMOohtENYxrGNoxrGN8woWFiw6SGyQ1TGqY2TGuY3jCjYWbDrIbZDXMa5jbMa5jfsKBhYcOihsUNSxqWNixrWN6womFlw6qG1Q1rGtY2rGtY37ChYWPDpobNDVsatjZsa9jesKNhZ8Ouht0Nexr2Nuxr2N9woOFgw6GGww1HGo42HGs43nCi4WTDqYbTDWcazjacazjfcKHhYsOlhssNVxquNlxruN5wo+Fmw62G2w13Gu423Gu439BpEBrEBqlBblAa1AatQW8wGswGq8FucBq6DW6D1+A3BA1hQ9QQNyQNaUPW0GvIG/oNRUPZUDXUDU1D2zBoeNDwsOFRw+OGJw1PG541PG940fCy4VUDDa8b3jS8bXjX8L7hQ8PHhk8Nnxu+NHxt+NbwveFHw8+GXw2/G/40/G3+BbcMaRna8l/LsJbhLSNaRraMahndMqZlbMu4lvEtE1omtkxqmdwypWVqy7SW6S0zWma2zGqZ3TKnZW7LvJb5LQtaFrYsalncsqRlacuyluUtK1pWtqxqWd2ypmVty7qW9S0bWja2bGrZ3LKlZWvLtpbtLTtadrbsatndsqdlb8u+lv0tB1oOthxqOdxypOVoy7GW4y0nWk62nGo53XKm5WzLuZbzLRdaLrZcarnccqXlasu1lustN1puttxqud1yp+Vuy72W+y2dFqFFbJFa5BalRW3RWvQWo8VssVrsFqel2+K2eC1+S9AStkQtcUvSkrZkLb2WvKXfUrSULVVL3dK0tC2DlgctD1setTxuedLytOVZy/OWFy0vW1610PK65U3L25Z3Le9bPrR8bPnU8rnlS8vXlm8t31t+tPxs+dXyu+VPy9/2X/CAIQOGDvhvwLABwweMGDBywKgBoweMGTB2wLgB4wdMGDBxwKQBkwdMGTB1wLQB0wfMGDBzwKwBswfMGTB3wLwB8wcsGLBwwKIBiwcsGbB0wLIBywesGLBywKoBqwesGbB2wLoB6wdsGLBxwKYBmwdsGbB1wLYB2wfsGLBzwK4BuwfsGbB3wL4B+wccGHBw8H9F94CeRxQFYHhltW3bts00TVNbaao0td1/rG9sb6bJbOF9ZubeQ453ONHhZIdTHU53ONPhbIdzHc536OpwoUN3h4sdejpc6tDb4XKHKx2udrjW4XqHGx1udrjV4XaHOx3udrjX4X6HBx0ednjU4XGHvg5POvR3eNrhWYfnHV50eNlhoMOrDoMdXnd40+Fth3cd3nf40OFjh08dPnf40uFrh28dvnf40eFnh18dfnf40+Fvh38dOh2EDmIHqYPcQemgdtA66B2MDmYHqwMd7A5OB7eD18HvEHQIO0Qd4g5Jh7RD1iHvUHQoO1Qd6g5Nh7YzBCwwQmCkwCiB0QJjBMYKjBMYLzBBYKLAJIHJAlMEpgpME5guMENgpsAsgdkCcwTmCswTmC+wQGChwCKBxQJLBJYKLBNYLrBCYKXAKoHVAmsE1gqsE1gvsEFgo8Amgc0CWwS2CmwT2C6wQ2CnwC6B3QJ7BPYK7BPYL3BA4KDAIYHDAkcEjgocEzgucELgpMApgdMCZwTOCpwTOC/QJXBBoFvgokCPwCWBXoHLAlcErgpcE7gucEPgpsAtgdsCdwTuCtwTuC/wQOChwCOBxwJ9Ak8E+gWeCjwTeC7wQuClwIDAK4FBgdcCbwTeCrwTeC/wQeCjwCeBzwJfBL4KfBP4LvBD4KfAL4HfAn8E/gr8E+gICAKigCQgCygCqoAmoAsYAqaAJYCALeAIuAKegC8QCIQCkUAskAikAplALlAIlAKVQC3QCLTCELDICJGRIqNERouMERkrMk5kvMgEkYkik0Qmi0wRmSoyTWS6yAyRmSKzRGaLzBGZKzJPZL7IApGFIotEFossEVkqskxkucgKkZUiq0RWi6wRWSuyTmS9yAaRjSKbRDaLbBHZKrJNZLvIDpGdIrtEdovsEdkrsk9kv8gBkYMih0QOixwROSpyTOS4yAmRkyKnRE6LnBE5K3JO5LxIl8gFkW6RiyI9IpdEekUui1wRuSpyTeS6yA2RmyK3RG6L3BG5K3JP5L7IA5GHIo9EHov0iTwR6Rd5KvJM5LnIC5GXIgMir0QGRV6LvBF5K/JO5L3IB5GPIp9EPot8Efkq8k3ku8gPkZ8iv0R+i/wR+SvyT6QjIoiIIpKILKKIqCKaiC5iiJgilggitogj4op4Ir5IIBKKRCKxSCKSimQiuUghUopUIrVII9KKQ8ASIyRGSoySGC0xRmKsxDiJ8RITJCZKTJKYLDFFYqrENInpEjMkZkrMkpgtMUdirsQ8ifkSCyQWSiySWCyxRGKpxDKJ5RIrJFZKrJJYLbFGYq3EOon1EhskNkpsktgssUViq8Q2ie0SOyR2SuyS2C2xR2KvxD6J/RIHJA5KHJI4LHFE4qjEMYnjEickTkqckjgtcUbirMQ5ifMSXRIXJLolLkr0SFyS6JW4LHFF4qrENYnrEjckbkrckrgtcUfirsQ9ifsSDyQeSjySeCzRJ/FEol/iqcQziecSLyReSgxIvJIYlHgt8UbircQ7ifcSHyQ+SnyS+CzxReKrxDeJ7xI/JH5K/JL4LfFH4q/EP4mOhCAhSkgSsoQioUpoErqEIWFKWBJI2BKOhCvhSfgSgUQoEUnEEolEKpFJ5BKFRClRSdQSjUQrDQHLjJAZKTNKZrTMGJmxMuNkxstMkJkoM0lmsswUmaky02Smy8yQmSkzS2a2zByZuTLzZObLLJBZKLNIZrHMEpmlMstklsuskFkps0pmtcwambUy62TWy2yQ2SizSWazzBaZrTLbZLbL7JDZKbNLZrfMHpm9Mvtk9ssckDkoc0jmsMwRmaMyx2SOy5yQOSlzSua0zBmZszLnZM7LdMlckOmWuSjTI3NJplfmsswVmasy12Suy9yQuSlzS+a2zB2ZuzL3ZO7LPJB5KPNI5rFMn8wTmX6ZpzLPZJ7LvJB5KTMg80pmUOa1zBuZtzLvZN7LfJD5KPNJ5rPMF5mvMt9kvsv8kPkp80vmt8wfmb8y/2Q6MoKMKCPJyDKKjCqjyegyhowpY8kgY8s4Mq6MJ+PLBDKhTCQTyyQyqUwmk8sUMqVMJVPLNDKtPASsMEJhpMIohdEKYxTGKoxTGK8wQWGiwiSFyQpTFKYqTFOYrjBDYabCLIXZCnMU5irMU5ivsEBhocIihcUKSxSWKixTWK6wQmGlwiqF1QprFNYqrFNYr7BBYaPCJoXNClsUtipsU9iusENhp8Iuhd0KexT2KuxT2K9wQOGgwiGFwwpHFI4qHFM4rnBC4aTCKYXTCmcUziqcUziv0KVwQaFb4aJCj8IlhV6FywpXFK4qXFO4rnBD4abCLYXbCncU7ircU7iv8EDhocIjhccKfQpPFPoVnio8U3iu8ELhpcKAwiuFQYXXCm8U3iq8U3iv8EHho8Inhc8KXxS+KnxT+K7wQ+Gnwi+F3wp/FP4q/FPoKAgKooKkICsoCqqCpqArGAqmgqWAgq3gKLgKnoKvECiECpFCrJAopAqZQq5QKJQKlUKt0Ci0yhCwygiVkSqjVEarjFEZqzJOZbzKBJWJKpNUJqtMUZmqMk1lusoMlZkqs1Rmq8xRmasyT2W+ygKVhSqLVBarLFFZqrJMZbnKCpWVKqtUVqusUVmrsk5lvcoGlY0qm1Q2q2xR2aqyTWW7yg6VnSq7VHar7FHZq7JPZb/KAZWDKodUDqscUTmqckzluMoJlZMqp1ROq5xROatyTuW8SpfKBZVulYsqPSqXVHpVLqtcUbmqck3lusoNlZsqt1Ruq9xRuatyT+W+ygOVhyqPVB6r9Kk8UelXearyTOW5yguVlyoDKq9UBlVeq7xReavyTuW9ygeVjyqfVD6rfFH5qvJN5bvKD5WfKr9Ufqv8Ufmr8k+loyKoiCqSiqyiqKgqmoquYqiYKpYKKraKo+KqeCq+SqASqkQqsUqikqpkKrlKoVKqVCq1SqPSqkPAGiM0RmqM0hitMUZjrMY4jfEaEzQmakzSmKwxRWOqxjSN6RozNGZqzNKYrTFHY67GPI35Ggs0Fmos0lissURjqcYyjeUaKzRWaqzSWK2xRmOtxjqN9RobNDZqbNLYrLFFY6vGNo3tGjs0dmrs0titsUdjr8Y+jf0aBzQOahzSOKxxROOoxjGN4xonNE5qnNI4rXFG46zGOY3zGl0aFzS6NS5q9Ghc0ujVuKxxReOqxjWN6xo3NG5q3NK4rXFH467GPY37Gg80Hmo80nis0afxRKNf46nGM43nGi80XmoMaLzSGNR4rfFG463GO433Gh80Pmp80vis8UXjq8Y3je8aPzR+avzS+K3xR+Ovxj+NjoagIWpIGrKGoqFqaBq6hqFhalgaaNgajoar4Wn4GoFGqBFpxBqJRqqRaeQahUapUWnUGo1Gqw0B64zQGakzSme0zhidsTrjdMbrTNCZqDNJZ7LOFJ2pOtN0puvM0JmpM0tnts4cnbk683Tm6yzQWaizSGexzhKdpTrLdJbrrNBZqbNKZ7XOGp21Out01uts0Nmos0lns84Wna0623S26+zQ2amzS2e3zh6dvTr7dPbrHNA5qHNI57DOEZ2jOsd0juuc0Dmpc0rntM4ZnbM653TO63TpXNDp1rmo06NzSadX57LOFZ2rOtd0ruvc0Lmpc0vnts4dnbs693Tu6zzQeajzSOexTp/OE51+nac6z3Se67zQeakzoPNKZ1Dntc4bnbc673Te63zQ+ajzSeezzhedrzrfdL7r/ND5qfNL57fOH52/Ov90OjqCjqgj6cg6io6qo+noOoaOqWPpoGPrODqujqfj6wQ6oU6kE+skOqlOppPrFDqlTqVT6zQ6rT4EbDDCYKTBKIPRBmMMxhqMMxhvMMFgosEkg8kGUwymGkwzmG4ww2CmwSyD2QZzDOYazDOYb7DAYKHBIoPFBksMlhosM1husMJgpcEqg9UGawzWGqwzWG+wwWCjwSaDzQZbDLYabDPYbrDDYKfBLoPdBnsM9hrsM9hvcMDgoMEhg8MGRwyOGhwzOG5wwuCkwSmD0wZnDM4anDM4b9BlcMGg2+CiQY/BJYNeg8sGVwyuGlwzuG5ww+CmwS2D2wZ3DO4a3DO4b/DA4KHBI4PHBn0GTwz6DZ4aPDN4bvDC4KXBgMErg0GD1wZvDN4avDN4b/DB4KPBJ4PPBl8Mvhp8M/hu8MPgp8Evg98Gfwz+Gvwz6BgIBqKBZCAbKAaqgWagGxgGpoFlgIFt4Bi4Bp6BbxAYhAaRQWyQGKQGmUFuUBiUBpVBbdAYtMYQsMkIk5Emo0xGm4wxGWsyzmS8yQSTiSaTTCabTDGZajLNZLrJDJOZJrNMZpvMMZlrMs9kvskCk4Umi0wWmywxWWqyzGS5yQqTlSarTFabrDFZa7LOZL3JBpONJptMNptsMdlqss1ku8kOk50mu0x2m+wx2Wuyz2S/yQGTgyaHTA6bHDE5anLM5LjJCZOTJqdMTpucMTlrcs7kvEmXyQWTbpOLJj0ml0x6TS6bXDG5anLN5LrJDZObJrdMbpvcMblrcs/kvskDk4cmj0wem/SZPDHpN3lq8szkuckLk5cmAyavTAZNXpu8MXlr8s7kvckHk48mn0w+m3wx+WryzeS7yQ+Tnya/TH6b/DH5a/LPpGMimIgmkolsopioJpqJbmKYmCaWCSa2iWPimngmvklgEppEJrFJYpKaZCa5SWFSmlQmtUlj0ppDwBYjLEZajLIYbTHGYqzFOIvxFhMsJlpMsphsMcViqsU0i+kWMyxmWsyymG0xx2KuxTyL+RYLLBZaLLJYbLHEYqnFMovlFissVlqsslhtscZircU6i/UWGyw2Wmyy2GyxxWKrxTaL7RY7LHZa7LLYbbHHYq/FPov9FgcsDlocsjhsccTiqMUxi+MWJyxOWpyyOG1xxuKsxTmL8xZdFhcsui0uWvRYXLLotbhsccXiqsU1i+sWNyxuWtyyuG1xx+KuxT2L+xYPLB5aPLJ4bNFn8cSi3+KpxTOL5xYvLF5aDFi8shi0eG3xxuKtxTuL9xYfLD5afLL4bPHF4qvFN4vvFj8sflr8svht8cfir8U/i46FYCFaSBayhWKhWmgWuoVhYVpYFljYFo6Fa+FZ+BaBRWgRWcQWiUVqkVnkFoVFaVFZ1BaNRWsNAcMIGAmjYDSMgbEwDsbDBJgIk2AyTIGpMA2mwwyYCbNgNsyBuTAP5sMCWAiLYDEsgaWwDJbDClgJq2A1rIG1sA7WwwbYCJtgM2yBrbANtsMO2Am7YDfsgb2wD/bDATgIh+AwHIGjcAyOwwk4CafgNJyBs3BueO09XcOrs+keXr9Lz/AKT3qH1wByZXiVGNeG1xFxY3ilCbeG1yJwZ3i0OveGxzPzYHjEK4+Gx0TSNzxqjv7hcVU8Gx55w4vhsRkMDLfeMzjcvsub4RZA3g23EfFhuBWBT8PlzHwZLonk23BZFT+GSzP4NZze5c9wioh/w2FmhOFQFdLwdXfoQjR0ZB46VA39doc+zEOv7hDu8GODAy544EMAIUQQQwIpZJBDASVUUEMDLUPANiNsRtqMshltM8ZmrM04m/E2E2wm2kyymWwzxWaqzTSb6TYzbGbazLKZbTPHZq7NPJv5NgtsFtossllss8Rmqc0ym+U2K2xW2qyyWW2zxmatzTqb9TYbbDbabLLZbLPFZqvNNpvtNjtsdtrsstlts8dmr80+m/02B2wO2hyyOWxzxOaozTGb4zYnbE7anLI5bXPG5qzNOZvzNl02F2y6bS7a9Nhcsum1uWxzxeaqzTWb6zY3bG7a3LK5bXPH5q7NPZv7Ng9sHto8snls02fzxKbf5qnNM5vnNi9sXtoM2LyyGbR5bfPG5q3NO5v3Nh9sPtp8svls88Xmq803m+82P2x+2vyy+W3zx+avzT+bjo1gI9pINrKNYqPaaDa6jWFj2lj2MK9t49i4Np6NbxPYhDaRTWyT2KQ2mU1uU9iUNpVNbdPYtPYQsMMIh5EOoxxGO4xxGOswzmG8wwSHiQ6THCY7THGY6jDNYbrDDIeZDrMcZjvMcZjrMM9hvsMCh4UOixwWOyxxWOqwzGG5wwqHlQ6rHFY7rHFY67DOYb3DBoeNDpscNjtscdjqsM1hu8MOh50Ouxx2O+xx2Ouwz2G/wwGHgw6HHA47HHE46nDM4bjDCYeTDqccTjuccTjrcM7hvEOXwwWHboeLDj0Olxx6HS47XHG46nDN4brDDYebDrccbjvccbjrcM/hvsMDh4cOjxweO/Q5PHHod3jq8MzhucMLh5cOAw6vHAYdXju8cXjr8M7hvcMHh48Onxw+O3xx+OrwzeG7ww+Hnw6/HH47/HH46/DPoeMgOIgOkoPsoDioDpqD7mA4mA6WM/zy2g6Og+vgOfgOgUPoEDnEDolD6pA55A6FQ+lQOdQOjUPrDAG7jHAZ6TLKZbTLGJexLuNcxrtMcJnoMsllsssUl6ku01ymu8xwmekyy2W2yxyXuS7zXOa7LHBZ6LLIZbHLEpelLstclruscFnpsspltcsal7Uu61zWu2xw2eiyyWWzyxaXrS7bXLa77HDZ6bLLZbfLHpe9Lvtc9rsccDnocsjlsMsRl6Mux1yOu5xwOelyyuW0yxmXsy7nXM67dLlccOl2uejS43LJpdflsssVl6su11yuu9xwuelyy+W2yx2Xuy73XO67PHB56PLI5bFLn8sTl36Xpy7PXJ67vHB56TLg8spl0OW1yxuXty7vXN67fHD56PLJ5bPLF5evLt9cvrv8cPnp8svlt8sfl78u/1w6LoKL6CK5yC6Ki+qiueguhovpYrnDn2bbxXFxXTwX3yVwCV0il9glcUldMpfcpXApXSqX2qVxad0hYI8RHiM9RnmM9hjjMdZjnMd4jwkeEz0meUz2mOIx1WOax3SPGR4zPWZ5zPaY4zHXY57HfI8FHgs9Fnks9ljisdRjmcdyjxUeKz1Weaz2WOOx1mOdx3qPDR4bPTZ5bPbY4rHVY5vHdo8dHjs9dnns9tjjsddjn8d+jwMeBz0OeRz2OOJx1OOYx3GPEx4nPU55nPY443HW45zHeY8ujwse3R4XPXo8Lnn0elz2uOJx1eOax3WPGx43PW553Pa443HX457HfY8HHg89Hnk89ujzeOLR7/HU45nHc48XHi89BjxeeQx6vPZ44/HW453He48PHh89Pnl89vji8dXjm8d3jx8ePz1+efz2+OPx1+OfR8dD8BA9JA/ZQ/FQPTQP3cPwMD0sb/jHa3s4Hq6H5+F7BB6hR+QReyQeqUfmkXsUHqVH5VF7NB6tNwTsM8JnpM8on9E+Y3zG+ozzGe8zwWeizySfyT5TfKb6TPOZ7jPDZ6bPLJ/ZPnN85vrM85nvs8Bnoc8in8U+S3yW+izzWe6zwmelzyqf1T5rfNb6rPNZ77PBZ6PPJp/NPlt8tvps89nus8Nnp88un90+e3z2+uzz2e9zwOegzyGfwz5HfI76HPM57nPC56TPKZ/TPmd8zvqc8znv0+Vzwafb56JPj88ln16fyz5XfK76XPO57nPD56bPLZ/bPnd87vrc87nv88Dnoc8jn8c+fT5PfPp9nvo883nu88Lnpc+AzyufQZ/XPm983vq883nv88Hno88nn88+X3y++nzz+e7zw+enzy+f3z5/fP76/PPp+Ag+oo/kI/soPqqP5qP7GD6mj+UPH6tsH8fH9fF8fJ/AJ/SJfGKfxCf1yXxyn8Kn9Kl8ap/Gp/WHgANGBIwMGBUwOmBMwNiAcQHjAyYETAyYFDA5YErA1IBpAdMDZgTMDJgVMDtgTsDcgHkB8wMWBCwMWBSwOGBJwNKAZQHLA1YErAxYFbA6YE3A2oB1AesDNgRsDNgUsDlgS8DWgG0B2wN2BOwM2BWwO2BPwN6AfQH7Aw4EHAw4FHA44EjA0YBjAccDTgScDDgVcDrgTMDZgHMB5wO6Ai4EdAdcDOgJuBTQG3A54ErA1YBrAdcDbgTcDLgVcDvgTsDdgHsB9wMeBDwMeBTwOKAv4ElAf8DTgGcBzwNeBLwMGAh4FTAY8DrgTcDbgHcB7wM+BHwM+BTwOeBLwNeAbwHfA34E/Az4FfA74E/A34B/AZ0AIUAMkALkACVADdAC9AAjwAywguFDsx3gBLgBXoAfEASEAVFAHJAEpAFZQB5QBJQBVUAd0AS0wRBwyIiQkSGjQkaHjAkZGzIuZHzIhJCJIZNCJodMCZkaMi1kesiMkJkhs0Jmh8wJmRsyL2R+yIKQhSGLQhaHLAlZGrIsZHnIipCVIatCVoesCVkbsi5kfciGkI0hm0I2h2wJ2RqyLWR7yI6QnSG7QnaH7AnZG7IvZH/IgZCDIYdCDoccCTkacizkeMiJkJMhp0JOh5wJORtyLuR8SFfIhZDukIshPSGXQnpDLodcCbkaci3kesiNkJsht0Juh9wJuRtyL+R+yIOQhyGPQh6H9IU8CekPeRryLOR5yIuQlyEDIa9CBkNeh7wJeRvyLuR9yIeQjyGfQj6HfAn5GvIt5HvIj5CfIb9Cfof8Cfkb8i+kEyKEiCFSiByihKghWogeYoSYIVY4fCWyQ5wQN8QL8UOCkDAkColDkpA0JAvJQ4qQMqQKqUOakDYcAo4YETEyYlTE6IgxEWMjxkWMj5gQMTFiUsTkiCkRUyOmRUyPmBExM2JWxOyIORFzI+ZFzI9YELEwYlHE4oglEUsjlkUsj1gRsTJiVcTqiDURayPWRayP2BCxMWJTxOaILRFbI7ZFbI/YEbEzYlfE7og9EXsj9kXsjzgQcTDiUMThiCMRRyOORRyPOBFxMuJUxOmIMxFnI85FnI/oirgQ0R1xMaIn4lJEb8TliCsRVyOuRVyPuBFxM+JWxO2IOxF3I+5F3I94EPEw4lHE44i+iCcR/RFPI55FPI94EfEyYiDiVcRgxOuINxFvI95FvI/4EPEx4lPE54gvEV8jvkV8j/gR8TPiV8TviD8RfyP+RXQihAgxQoqQI5QINUKL0COMCDPCioYvvHaEE+FGeBF+RBARRkQRcUQSkUZkEXlEEVFGVBF1RBPRRkPAMSNiRsaMihkdMyZmbMy4mPExE2ImxkyKmRwzJWZqzLSY6TEzYmbGzIqZHTMnZm7MvJj5MQtiFsYsilkcsyRmacyymOUxK2JWxqyKWR2zJmZtzLqY9TEbYjbGbIrZHLMlZmvMtpjtMTtidsbsitkdsydmb8y+mP0xB2IOxhyKORxzJOZozLGY4zEnYk7GnIo5HXMm5mzMuZjzMV0xF2K6Yy7G9MRciumNuRxzJeZqzLWY6zE3Ym7G3Iq5HXMn5m7MvZj7MQ9iHsY8inkc0xfzJKY/5mnMs5jnMS9iXsYMxLyKGYx5HfMm5m3Mu5j3MR9iPsZ8ivkc8yXma8y3mO8xP2J+xvyK+R3zJ+ZvzL+YTowQI8ZIMXKMEqPGaDF6jBFjxljxcDjDjnFi3Bgvxo8JYsKYKCaOSWLSmCwmjyliypgqpo5pYtp4CDhhRMLIhFEJoxPGJIxNGJcwPmFCwsSESQmTE6YkTE2YljA9YUbCzIRZCbMT5iTMTZiXMD9hQcLChEUJixOWJCxNWJawPGFFwsqEVQmrE9YkrE1Yl7A+YUPCxoRNCZsTtiRsTdiWsD1hR8LOhF0JuxP2JOxN2JewP+FAwsGEQwmHE44kHE04lnA84UTCyYRTCacTziScTTiXcD6hK+FCQnfCxYSehEsJvQmXE64kXE24lnA94UbCzYRbCbcT7iTcTbiXcD/hQcLDhEcJjxP6Ep4k9Cc8TXiW8DzhRcLLhIGEVwmDCa8T3iS8TXiX8D7hQ8LHhE8JnxO+JHxN+JbwPeFHws+EXwm/E/4k/E34l9BJEBLEBClBTlAS1AQtQU8wEswEKxkOVtkJToKb4CX4CUFCmBAlxAlJQpqQJeQJRUKZUCXUCU1CmwwBp4xIGZkyKmV0ypiUsSnjUsanTEiZmDIpZXLKlJSpKdNSpqfMSJmZMitldsqclLkp81LmpyxIWZiyKGVxypKUpSnLUpanrEhZmbIqZXXKmpS1KetS1qdsSNmYsillc8qWlK0p21K2p+xI2ZmyK2V3yp6UvSn7UvanHEg5mHIo5XDKkZSjKcdSjqecSDmZcirldMqZlLMp51LOp3SlXEjpTrmY0pNyKaU35XLKlZSrKddSrqfcSLmZcivldsqdlLsp91LupzxIeZjyKOVxSl/Kk5T+lKcpz1Kep7xIeZkykPIqZTDldcqblLcp71Lep3xI+ZjyKeVzypeUrynfUr6n/Ej5mfIr5XfKn5S/Kf9SOilCipgipcgpSoqaoqXoKUaKmWKlw6FIO8VJcVO8FD8lSAlTopQ4JUlJU7KUPKVIKVOqlDqlSWnTIeCMERkjM0ZljM4YkzE2Y1zG+IwJGRMzJmVMzpiSMTVjWsb0jBkZMzNmZczOmJMxN2NexvyMBRkLMxZlLM5YkrE0Y1nG8owVGSszVmWszliTsTZjXcb6jA0ZGzM2ZWzO2JKxNWNbxvaMHRk7M3Zl7M7Yk7E3Y1/G/owDGQczDmUczjiScTTjWMbxjBMZJzNOZZzOOJNxNuNcxvmMrowLGd0ZFzN6Mi5l9GZczriScTXjWsb1jBsZNzNuZdzOuJNxN+Nexv2MBxkPMx5lPM7oy3iS0Z/xNONZxvOMFxkvMwYyXmUMZrzOeJPxNuNdxvuMDxkfMz5lfM74kvE141vG94wfGT8zfmX8zviT8TfjX0YnQ8gQM6QMOUPJUDO0DD3DyDAzrGw40GxnOBluhpfhZwQZYUaUEWckGWlGlpFnFBllRpVRZzQZbTYEnDMiZ2TOqJzROWNyxuaMyxmfMyFnYs6knMk5U3Km5kzLmZ4zI2dmzqyc2TlzcubmzMuZn7MgZ2HOopzFOUtyluYsy1mesyJnZc6qnNU5a3LW5qzLWZ+zIWdjzqaczTlbcrbmbMvZnrMjZ2fOrpzdOXty9ubsy9mfcyDnYM6hnMM5R3KO5hzLOZ5zIudkzqmc0zlncs7mnMs5n9OVcyGnO+diTk/OpZzenMs5V3Ku5lzLuZ5zI+dmzq2c2zl3cu7m3Mu5n/Mg52HOo5zHOX05T3L6c57mPMt5nvMi52XOQM6rnMGc1zlvct7mvMt5n/Mh52POp5zPOV9yvuZ8y/me8yPnZ86vnN85f3L+5vzL6eQIOWKOlCPnKDlqjpaj5xg5Zo6VD6cR7Bwnx83xcvycICfMiXLinCQnzcly8pwip8ypcuqcJqfNh4ALRhSMLBhVMLpgTMHYgnEF4wsmFEwsmFQwuWBKwdSCaQXTC2YUzCyYVTC7YE7B3IJ5BfMLFhQsLFhUsLhgScHSgmUFywtWFKwsWFWwumBNwdqCdQXrCzYUbCzYVLC5YEvB1oJtBdsLdhTsLNhVsLtgT8Hegn0F+wsOFBwsOFRwuOBIwdGCYwXHC04UnCw4VXC64EzB2YJzBecLugouFHQXXCzoKbhU0FtwueBKwdWCawXXC24U3Cy4VXC74E7B3YJ7BfcLHhQ8LHhU8Ligr+BJQX/B04JnBc8LXhS8LBgoeFUwWPC64E3B24J3Be8LPhR8LPhU8LngS8HXgm8F3wt+FPws+FXwu+BPwd+CfwWdAqFALJAK5AKlQC3QCvQCo8AssIrhJJFd4BS4BV6BXxAUhAVRQVyQFKQFWUFeUBSUBVVBXdAUtMUQcMmIkpElo0pGl4wpGVsyrmR8yYSSiSWTSiaXTCmZWjKtZHrJjJKZJbNKZpfMKZlbMq9kfsmCkoUli0oWlywpWVqyrGR5yYqSlSWrSlaXrClZW7KuZH3JhpKNJZtKNpdsKdlasq1ke8mOkp0lu0p2l+wp2Vuyr2R/yYGSgyWHSg6XHCk5WnKs5HjJiZKTJadKTpecKTlbcq7kfElXyYWS7pKLJT0ll0p6Sy6XXCm5WnKt5HrJjZKbJbdKbpfcKblbcq/kfsmDkoclj0oel/SVPCnpL3la8qzkecmLkpclAyWvSgZLXpe8KXlb8q7kfcmHko8ln0o+l3wp+VryreR7yY+SnyW/Sn6X/Cn5W/KvpFMilIglUolcopSoJVqJXmKUmCVWOZwCtEucErfEK/FLgpKwJCqJS5KStCQryUuKkrKkKqlLmpK2HAKuGFExsmJUxeiKMRVjK8ZVjK+YUDGxYlLF5IopFVMrplVMr5hRMbNiVsXsijkVcyvmVcyvWFCxsGJRxeKKJRVLK5ZVLK9YUbGyYlXF6oo1FWsr1lWsr9hQsbFiU8Xmii0VWyu2VWyv2FGxs2JXxe6KPRV7K/ZV7K84UHGw4lDF4YojFUcrjlUcrzhRcbLiVMXpijMVZyvOVZyv6Kq4UNFdcbGip+JSRW/F5YorFVcrrlVcr7hRcbPiVsXtijsVdyvuVdyveFDxsOJRxeOKvoonFf0VTyueVTyveFHxsmKg4lXFYMXrijcVbyveVbyv+FDxseJTxeeKLxVfK75VfK/4UfGz4lfF74o/FX8r/lV0KoQKsUKqkCuUCrVCq9ArjAqzwqqGE7x2hVPhVngVfkVQEVZEFXFFUpFWZBV5RVFRVlQVdUVT0VZDwDUjakbWjKoZXTOmZmzNuJrxNRNqJtZMqplcM6Vmas20muk1M2pm1syqmV0zp2Zuzbya+TULahbWLKpZXLOkZmnNsprlNStqVtasqllds6Zmbc26mvU1G2o21myq2VyzpWZrzbaa7TU7anbW7KrZXbOnZm/Nvpr9NQdqDtYcqjlcc6TmaM2xmuM1J2pO1pyqOV1zpuZszbma8zVdNRdqumsu1vTUXKrprblcc6Xmas21mus1N2pu1tyquV1zp+Zuzb2a+zUPah7WPKp5XNNX86Smv+ZpzbOa5zUval7WDNS8qhmseV3zpuZtzbua9zUfaj7WfKr5XPOl5mvNt5rvNT9qftb8qvld86fmb82/mk6NUCPWSDVyjVKj1mg1eo1RY9ZY9XD63q5xatwar8avCWrCmqgmrklq0pqsJq8pasqaqqauaWraegi4YUTDyIZRDaMbxjSMbRjXML5hQsPEhkkNkxumNExtmNYwvWFGw8yGWQ2zG+Y0zG2Y1zC/YUHDwoZFDYsbljQsbVjWsLxhRcPKhlUNqxvWNKxtWNewvmFDw8aGTQ2bG7Y0bG3Y1rC9YUfDzoZdDbsb9jTsbdjXsL/hQMPBhkMNhxuONBxtONZwvOFEw8mGUw2nG840nG0413C+oavhQkN3w8WGnoZLDb0NlxuuNFxtuNZwveFGw82GWw23G+403G2413C/4UHDw4ZHDY8b+hqeNPQ3PG141vC84UXDy4aBhlcNgw2vG940vG141/C+4UPDx4ZPDZ8bvjR8bfjW8L3hR8PPhl8Nvxv+NPxt+NfQaRAaxAapQW5QGtQGrUFvMBrMBqsZLs6wG5wGt8Fr8BuChrAhaogbkoa0IWvIG4qGsqFqqBuahrYZAm4Z0TKyZVTL6JYxLWNbxrWMb5nQMrFlUsvkliktU1umtUxvmdEys2VWy+yWOS1zW+a1zG9Z0LKwZVHL4pYlLUtblrUsb1nRsrJlVcvqljUta1vWtaxv2dCysWVTy+aWLS1bW7a1bG/Z0bKzZVfL7pY9LXtb9rXsbznQcrDlUMvhliMtR1uOtRxvOdFysuVUy+mWMy1nW861nG/parnQ0t1ysaWn5VJLb8vllistV1uutVxvudFys+VWy+2WOy13W+613G950PKw5VHL45a+lict/S1PW561PG950fKyZaDlVctgy+uWNy1vW961vG/50PKx5VPL55YvLV9bvrV8b/nR8rPlV8vvlj8tf1v+tXRahBaxRWqRW5QWtUVr0VuMFrPFaodLb+wWp8Vt8Vr8lqAlbIla4pakJW3JWvKWoqVsqVrqlqalbfkPTXZLxVm9xnYAAAAASUVORK5CYII='), c => c.charCodeAt(0)).buffer,
  save: a => { if (window.__conflict) throw '这个文件在外面被改过'; (window.__disk ??= {})[a.path] = a.text; return {text: a.text, hash: 'y'}; }, diff: a => a.base && window.__rows !== 1 && d.byfile[a.path] || d.rows, commit: () => 'abc1234',
  graph: a => structuredClone(d.nodes.slice(0, a.n)), show: a => structuredClone(d.details[a.hash]), commits: () => structuredClone(d.nodes.slice(0, 2).reverse()), drawing: a => structuredClone(d.drawings[a.id] ?? null), close: a => { const i = I.find(i => i.id === a.id); i.status = 'closed'; i.closed_at = Date.now(); return one(a); }, reopen: a => { I.find(i => i.id === a.id).status = 'open'; return one(a); },
  create: a => { const i = {id: 4, title: a.title, unnamed: a.unnamed, body: a.body, created: Date.now(), closed_at: 0, done_at: 0, status: 'open', target: 'main', prs: []}; d.drawings[4] = a.drawing; I.unshift(i); return structuredClone(i); }, prompt: a => 'PROMPT ' + a.kind + ' ' + a.id,
  uat_head: () => 'u'.repeat(40), uat_save: a => { const i = I.find(i => i.id === a.id); i.uat = {...i.uat, steps: structuredClone(a.steps), say: a.say, status: ''}; return one(a); }, uat_submit: a => { const i = I.find(i => i.id === a.id); i.uat = {steps: structuredClone(a.steps), say: a.say, status: a.status, head: a.head, at: Date.now()}; return one(a); }, uat_pic: () => '.vibec/issues/3.uat/' + (++window.__pics || (window.__pics = 1)) + '.png',
  comment: a => { pr(a).comments.push({id: 'c' + (pr(a).comments.length + 1), fn: a.func, step: a.step, label: a.label, text: a.text, round: pr(a).round, reply: ''}); return one(a); }, uncomment: a => { const p = pr(a); p.comments = p.comments.filter(c => c.id !== a.commentId); return one(a); },
  seen: a => { const p = pr(a); p.seen = p.seen.filter(x => x !== a.func); if (a.on) p.seen.push(a.func); return one(a); }, reject: a => { const p = pr(a); p.status = 'changes'; p.events.push({kind: 'reject', at: Date.now(), round: p.round}); return one(a); }, merge: a => { const p = pr(a); p.status = 'merged'; p.events.push({kind: 'merge', at: Date.now(), round: p.round}); const i = I.find(i => i.id === a.id); for (const s of p.desc.uat || []) i.uat.steps.push({id: 'u' + (i.uat.steps.length + 1), pr: p.n, mine: false, result: '', note: '', pics: [], ...s}); if (i.uat.status) i.uat.status = 'stale'; return one(a); }, finish: a => { I.find(i => i.id === a.id).status = 'done'; return one(a); } };
 const redo = () => { d.files = [...d.files].sort(); window.__bump('git'); }, under = (p, x) => p === x || p.startsWith(x + '/'), disk = window.__disk ??= {};
 Object.assign(f, {outside: () => structuredClone(d.outside), symbols: () => structuredClone(d.symbols), head_text: a => d.heads?.[a.path] ?? f.read(a).text, empty_dirs: () => window.__empty ??= [], reveal: () => null, terminal: () => null,
  rules: () => ({...d.rules}), set_rules: a => ({...(d.rules = a.rules)}), git_user: () => ({...d.user}), set_git_user: a => ({...(d.user = {name: a.name, email: a.email, local: true})}),
  find: a => { const q = a.q, edge = q.word ? '\\\\b' : '', re = new RegExp(edge + (q.regex ? q.text : q.text.replace(/\\W/g, c => '\\\\' + c)) + edge, q.case ? 'g' : 'gi'), out = []; for (const p of d.files) { if (p.startsWith('.vibec/') || q.include && !p.startsWith(q.include)) continue; const hits = f.read({path: p}).text.split('\\n').flatMap((t, i) => { const at = [...t.matchAll(re)].map(m => [m.index, m.index + m[0].length]); return at.length ? [{line: i + 1, text: t, at}] : []; }); if (hits.length) out.push({path: p, hits}); } return {files: out, total: out.reduce((n, x) => n + x.hits.length, 0), cut: false}; },
  make: a => { if (d.files.includes(a.path)) throw '已经有这个名字了'; if (a.dir) (window.__empty ??= []).push(a.path); else { d.files.push(a.path); disk[a.path] = ''; } redo(); }, copy: a => { const n = a.from.split('/').pop(), t = (a.toDir ? a.toDir + '/' : '') + n.replace(/(\\.[^.]*)?$/, ' - 副本$1'); d.files.push(t); disk[t] = f.read({path: a.from}).text; redo(); return t; },
  rename: a => { if (d.files.includes(a.to)) throw '已经有这个名字了'; const was = Object.fromEntries(d.files.filter(p => under(p, a.from)).map(p => [p, f.read({path: p}).text])); d.files = d.files.map(p => { if (!under(p, a.from)) return p; const t = a.to + p.slice(a.from.length); disk[t] = was[p]; return t; }); redo(); }, trash: a => { d.files = d.files.filter(p => !under(p, a.path)); redo(); }});
 // 终端、SSH、插件、更新：都是假的，但消息走的是真的通道
 const cbs = {}; let cbn = 0; const seq = {}, send = (ch, message) => { const k = ch.id; seq[k] ??= 0; cbs[k]?.({message, index: seq[k]++}); }, bytes = t => [...new TextEncoder().encode(t)];
 const terms = window.__terms = {}; let tn = 0; const openTerm = (a, hello) => { const id = ++tn; terms[id] = {a, out: t => send(a.onData, bytes(t)), exit: c => { send(a.onExit, c); delete terms[id]; }, got: ''}; setTimeout(() => terms[id]?.out(hello), 30); return id; };
 Object.assign(f, {set_lang: a => { window.__lang = a.code; }, log_error: a => { (window.__logged ??= []).push(a.text); }, has_git: () => window.__nogit ? false : true, sample: () => 'D:/demo/greenhouse', open_url: a => null, open_logs: () => null, app_info: () => ({version: '1.0.0', os: 'Windows 11', webview: '140'}),
  term_shells: () => [{id: 'pwsh', name: 'PowerShell 7', path: 'C:/Program Files/PowerShell/7/pwsh.exe', args: []}, {id: 'cmd', name: 'CMD', path: 'C:/Windows/System32/cmd.exe', args: []}, {id: 'gitbash', name: 'Git Bash', path: 'C:/Program Files/Git/bin/bash.exe', args: ['-i', '-l']}], term_tools: () => window.__tools || [],
  term_open: a => openTerm(a, `PS ${a.opts.cwd}> `), ssh_open: a => openTerm(a, 'Welcome\\r\\n$ '), term_write: a => { const t = terms[a.id]; t.got += a.data; t.out(a.data.replace(/\\r/g, '\\r\\n')); }, term_resize: () => null, term_ack: () => null, term_kill: a => { delete terms[a.id]; }, term_list: () => Object.keys(terms).map(Number),
  ssh_hosts: () => [{alias: 'pi', host: '192.168.1.20', user: 'pi', port: 22}, {alias: 'build-box', host: '10.0.0.8', user: 'dev', port: 2222}], ssh_conns: () => structuredClone(window.__conns ??= []), ssh_save: a => { const l = window.__conns ??= [], c = {...a.conn, id: a.conn.id || 's' + (l.length + 1)}, k = l.findIndex(x => x.id === c.id); k < 0 ? l.push(c) : l[k] = c; return structuredClone(l); }, ssh_remove: a => { window.__conns = window.__conns.filter(c => c.id !== a.id); },
  prompt_file: a => `.vibec/prompts/${a.kind}-${a.id}.md`, plugins: () => structuredClone(window.__plugins ??= []), plugin_inspect: () => structuredClone(window.__pack), plugin_install: a => { const m = window.__pack; window.__plugins = (window.__plugins || []).filter(p => p.id !== m.id).concat({id: m.id, enabled: true, manifest: m, problem: '', new_permissions: []}); }, plugin_uninstall: a => { window.__plugins = window.__plugins.filter(p => p.id !== a.id); }, plugin_enable: a => { window.__plugins.find(p => p.id === a.id).enabled = a.on; }, plugin_folder: () => null, plugin_settings_get: a => ({...(window.__pset ??= {})[a.id]}), plugin_settings_set: a => { ((window.__pset ??= {})[a.id] ??= {})[a.key] = a.value; }, plugin_storage_get: () => null, plugin_storage_set: () => null,
  update_check: () => window.__fresh || null, update_install: async a => { for (const done of [20, 60, 100]) { send(a.onProgress, {done, total: 100}); await new Promise(r => setTimeout(r, 60)); } }});
 (CHAT_MOCK)(f, send, d, log);
 window.__TAURI_INTERNALS__ = {metadata: {currentWindow: {label: 'main'}, currentWebview: {label: 'main'}}, transformCallback: fn => { cbs[++cbn] = fn; return cbn; }, unregisterCallback: id => delete cbs[id], invoke: async (c, a) => { if (c === 'plugin:dialog|open') return window.__pickpath ?? 'C:/tmp/pick'; if (c.startsWith('plugin:')) return 1; log.push([c, a]); if (!f[c]) throw '没有这个命令 ' + c; if (window.__slow && c === 'diff') await new Promise(r => setTimeout(r, window.__slow)); return f[c](a); }}; }"""
MOCK = MOCK.replace("CHAT_MOCK", (HERE / "chat_mock.js").read_text(encoding="utf-8"))
rows = [
    ["@", None, "第 36 行"],
    [" ", 37, "void Logger::write(const std::string& s) {"],
    ["-", None, "    file_ << s;"],
    ["+", 38, "    if (!file_) return;"],
    ["+", 39, "    file_ << s << '\\n';"],
    ["+", 40, "    file_.flush();"],
    [" ", 41, "}"],
]
UAT = [
    {"do": "开着叶片分析关掉补光灯，盯着叶片健康度", "see": "几秒内**跟着变**，不拖后", "fail": "过了一分钟还是老样子"},
    {"do": "看日志里 `photo` 的队列长度", "see": "一直是 0 或 1", "fail": "数字越来越大"},
]
RICH = """放入新照片前，先丢掉队列里**还没算的**旧照片。

<div style="display:grid;grid-template-columns:1fr 1fr;gap:10px"><div style="border:1px solid #e5d5cb;border-radius:10px;padding:10px 13px"><b style="color:#b42318">改之前</b><br>来一帧排一帧<br>60 帧后积压 47 份</div><div style="border:1px solid #bfe0c8;border-radius:10px;padding:10px 13px;background:#f3faf5"><b style="color:#1a7f37">改之后</b><br>先清空，再放最新<br>积压始终是 0</div></div>

队列类型还是 `std::queue<Photo>`，外面用 std::vector<int> 记编号。

| 情况 | 结果 |
|---|---|
| 正在算的那份 | 不受影响 |
| 排队的旧份 | 丢掉 |

<details><summary>为什么用交换而不是逐个弹出</summary>交换只占锁一瞬间。</details>"""
for i in issues:
    i["uat"] = {"steps": [], "status": "", "head": "", "at": 0, "say": ""}
    for p in i["prs"]:
        p["desc"] = {**p["desc"], "uat": UAT if p["n"] == 2 else [], "no_uat": "" if p["n"] == 2 else "只是挪了位置，行为没变"}
        p["desc"].update({"how": RICH} if p["n"] == 2 else {})
# 画布外：一个源文件（四段：改逻辑、只动注释、只动 include、没解释的），一个配置文件
LOG = [
    ["@", None, ""],
    [" ", 1, "#include <fstream>"],
    ["+", 2, "#include <iomanip>"],
    [" ", 3, '#include "common/logger.h"'],
    [" ", 4, ""],
    [" ", 5, "Logger::Logger(const std::string& path) {"],
    [" ", 6, "    file_.open(path, std::ios::app);"],
    [" ", 7, "}"],
    [" ", 8, ""],
    [" ", 9, "void Logger::write(const std::string& s) {"],
    ["-", None, "    file_ << s;"],
    ["+", 10, "    if (!file_) return;"],
    ["+", 11, "    file_ << stamp() << s << '\\n';"],
    ["+", 12, "    file_.flush();"],
    [" ", 13, "}"],
    [" ", 14, ""],
    ["-", None, "// 时间戳"],
    ["+", 15, "// 时间戳，精确到毫秒"],
    [" ", 16, "std::string Logger::stamp() const {"],
    [" ", 17, "    auto now = std::chrono::system_clock::now();"],
    ["-", None, '    return format(now, "%H:%M:%S");'],
    ["+", 18, '    return format(now, "%H:%M:%S.%3f");'],
    [" ", 19, "}"],
]
CONF = [
    ["@", None, ""],
    [" ", 1, "photo:"],
    ["-", None, "  enabled: false"],
    ["+", 2, "  enabled: true"],
    [" ", 3, "  window: 5"],
    [" ", 4, "queue:"],
    ["-", None, "  max_size: 60"],
    ["+", 5, "  max_size: 1"],
    ["+", 6, "  drop_old: true"],
]
MAIN = g["functions"][0]["id"]
hunk = lambda old, new, func="", skip="", say=(), **k: {
    "old": old,
    "new": new,
    "inside": "",
    "func": func,
    "skip": skip,
    "from": 0,
    "say": list(say),
    **k,
}
OUT = {
    "files": [
        {
            "path": "src/common/logger.cpp",
            "kind": "code",
            "hunks": [
                hunk([1, 0], [2, 1], "", "include"),
                hunk(
                    [9, 1], [10, 3], "Logger::write", "", ["写之前先看文件有没有打开，**每条都换行并立刻落盘**。程序崩了也能看到最后一条。"]
                ),
                hunk([13, 1], [15, 1], "Logger::stamp", "comment"),
                hunk([16, 1], [18, 1], "Logger::stamp"),
            ],
            "fns": [
                {
                    "name": "Logger::write",
                    "line": 9,
                    "mark": "chg",
                    "more": 2,
                    "users": [
                        {"func": MAIN, "step": g["functions"][0]["steps"][0]["id"], "path": "src/main.cpp", "line": 40, "name": "main"},
                        {"func": FN["id"], "step": "", "path": FN["file"], "line": FN["line"] + 3, "name": FN["title"]},
                        {"func": "", "step": "", "path": "src/gui/main_window.cpp", "line": 88, "name": "MainWindow::onError"},
                    ],
                },
                {"name": "Logger::stamp", "line": 16, "mark": "chg", "more": 0, "users": []},
            ],
            "values": [],
            "notes": [],
        },
        {
            "path": "config/greenhouse.yaml",
            "kind": "config",
            "hunks": [
                hunk([2, 1], [2, 1], "", "", ["打开叶片分析，才看得到效果。"]),
                hunk([5, 1], [5, 2], "", "", ["队列只留一份，和代码里先清空的做法配套。"]),
            ],
            "fns": [],
            "values": [
                {"key": "photo.enabled", "old": "false", "new": "true", "line": 2},
                {"key": "queue.max_size", "old": "60", "new": "1", "line": 5},
                {"key": "queue.drop_old", "old": None, "new": "true", "line": 6},
            ],
            "notes": [],
        },
    ]
}
SYMBOLS = [
    {
        "name": f["title"].split("(")[0].split("::")[-1].strip(),
        "kind": "method" if "::" in f["title"] else "fn",
        "path": f["file"],
        "line": f["line"],
        "sig": f["code"][0].strip(" {"),
        "owner": f["title"].split("(")[0].split("::")[0] if "::" in f["title"] else "",
        "def": True,
    }
    for f in g["functions"]
] + [
    {"name": "Logger", "kind": "class", "path": "include/common/logger.h", "line": 8, "sig": "class Logger", "owner": "", "def": True},
    {
        "name": "write",
        "kind": "method",
        "path": "src/common/logger.cpp",
        "line": 9,
        "sig": "void Logger::write(const std::string& s)",
        "owner": "Logger",
        "def": True,
    },
    {
        "name": "stamp",
        "kind": "method",
        "path": "src/common/logger.cpp",
        "line": 16,
        "sig": "std::string Logger::stamp() const",
        "owner": "Logger",
        "def": True,
    },
    {
        "name": "kMaxLine",
        "kind": "const",
        "path": "include/common/logger.h",
        "line": 5,
        "sig": "constexpr int kMaxLine = 2000",
        "owner": "",
        "def": True,
    },
]


def payload():
    return {
        "outside": OUT,
        "symbols": SYMBOLS,
        "rules": {"waiting": 3, "steps": 8, "lines": 250},
        "user": {"name": "demo", "email": "demo@example.com", "local": False},
        "byfile": {"src/common/logger.cpp": LOG, "config/greenhouse.yaml": CONF},
        "graph": g,
        "review": r,
        "issues": json.loads(json.dumps(issues)),
        "files": files,
        "changed": changed,
        "rows": rows,
        "problems": [],
        "nodes": nodes,
        "details": {n["hash"]: detail(n) for n in nodes},
        "drawings": {},
        "stamp": {"canvas": "1", "issues": "1", "git": "1", "refs": "1"},
        "project": {
            "name": "greenhouse",
            "is_git": True,
            "has_commit": True,
            "branch": "main",
            "head": "cd36dab",
            "dirty": 2,
            "has_canvas": True,
            "canvas_dirty": True,
            "file_count": 120,
        },
    }


def start(pw, d=None, recent=True, size=(1480, 920), motion=False, lang="zh-CN", init=""):
    b = pw.chromium.launch(channel="msedge")
    c = b.new_context(
        locale=lang,
        viewport={"width": size[0], "height": size[1]},
        permissions=["clipboard-read", "clipboard-write"],
        reduced_motion="no-preference" if motion else "reduce",
    )
    p = c.new_page()
    p.set_default_timeout(15000 if os.environ.get("CI") else 5000)  # CI 的机器慢，5 秒不够
    errs = []
    p.on("pageerror", lambda e: errs.append(str(e)))
    p.on("console", lambda m: m.type == "error" and errs.append(m.text))
    p.add_init_script(f"({MOCK})({json.dumps(d or payload(), ensure_ascii=False)})")
    if init:
        p.add_init_script(init)
    if recent:
        p.add_init_script(
            "if (window === top && !localStorage.getItem('vibec:recent')) localStorage.setItem('vibec:recent', JSON.stringify([{root:'D:/demo/greenhouse',name:'greenhouse'}]))"
        )
    p.goto(os.environ.get("VIBEC_URL", "http://localhost:1437") + "/index.html", timeout=30000)
    p.wait_for_selector("body.ready", timeout=15000)
    p.wait_for_timeout(300)
    return b, p, errs
