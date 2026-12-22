"""收集随安装包发出的开源组件和许可全文，写进 target/THIRD-PARTY.txt。先 npm ci 和 cargo fetch。"""

import json, re, subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
TARGET = "x86_64-pc-windows-msvc"
NAMES = re.compile(r"^(licen[sc]e|copying|notice|unlicense)", re.I)


def texts(d):
    return [f.read_text(encoding="utf-8", errors="replace").strip() for f in sorted(d.iterdir()) if f.is_file() and NAMES.match(f.name)]


def crates():
    meta = json.loads(
        subprocess.run(
            ["cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", TARGET],
            cwd=ROOT,
            capture_output=True,
            check=True,
        ).stdout
    )
    deps = {n["id"]: [d["pkg"] for d in n["deps"] if any(k["kind"] is None for k in d["dep_kinds"])] for n in meta["resolve"]["nodes"]}
    todo, seen = list(meta["workspace_members"]), set()
    while todo:
        i = todo.pop()
        if i not in seen:
            seen.add(i)
            todo += deps[i]
    for p in meta["packages"]:
        if p["id"] in seen and p["source"]:
            yield p["name"], p["version"], p["license"], p["repository"], texts(Path(p["manifest_path"]).parent)


def modules():
    lock = json.loads((ROOT / "package-lock.json").read_text(encoding="utf-8"))["packages"]
    for path, p in lock.items():
        d = ROOT / path
        if path and not p.get("dev") and d.is_dir():
            m = json.loads((d / "package.json").read_text(encoding="utf-8"))
            r = m.get("repository") or ""
            yield m["name"], m["version"], m.get("license"), r if isinstance(r, str) else r.get("url"), texts(d)


agents = ROOT / "src/agents"
parts = sorted([*crates(), *modules()], key=lambda p: (p[0].lower(), p[1]))
parts.insert(
    0,
    (
        "AI tool icons, from Codeg",
        "",
        "Apache-2.0",
        "https://github.com/spacering-net/codeg",
        [(agents / "LICENSE").read_text(encoding="utf-8").strip()],
    ),
)
missing = [p[0] for p in parts if not p[2] and not p[4]]
assert not missing, f"没有写明许可：{missing}"

same = {}
for name, version, licence, url, found in parts:
    for t in found:
        same.setdefault(t, []).append(f"{name} {version}".strip())
out = ["Vibec includes the open-source components listed below. Full licence texts follow the list.", ""]
out += [f"{n} {v}  {l or ''}  {u or ''}".rstrip() for n, v, l, u, _ in parts]
for t, who in same.items():
    out += ["", "=" * 78, ", ".join(who), "-" * 78, t]
to = ROOT / "target/THIRD-PARTY.txt"
to.parent.mkdir(exist_ok=True)
to.write_text("\n".join(out) + "\n", encoding="utf-8")
print(f"{len(parts)} 个组件，{len(same)} 份许可全文，{to.stat().st_size // 1024} KB")
