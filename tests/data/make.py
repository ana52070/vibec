"""由示例工程生成界面检查用的数据：python tests/data/make.py。示例工程或画布格式变了才需要重跑。"""

import json, shutil, subprocess, tempfile
from pathlib import Path

HERE = Path(__file__).parent
ROOT = HERE.parent.parent
SRC = ROOT / "examples" / "greenhouse" / "zh"


def run(*a, cwd=None):
    return subprocess.run(a, cwd=cwd, check=True, capture_output=True, text=True, encoding="utf-8").stdout


with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as t:
    repo = Path(t) / "greenhouse"
    shutil.copytree(SRC / "main", repo)
    heads = []
    git = lambda *a: run("git", "-c", "user.name=demo", "-c", "user.email=demo@example.com", "-c", "core.autocrlf=false", *a, cwd=repo)
    dump = lambda *a: json.loads(run("cargo", "run", "-q", "-p", "vibec-canvas", "--example", "dump", "--", str(repo), *a, cwd=ROOT))

    def commit():
        git("add", "-A")
        git("commit", "-qm", "x")
        heads.append(git("rev-parse", "HEAD").strip())

    git("init", "-q")
    commit()
    out = {}
    for n in ("1", "2"):
        shutil.copytree(SRC / "prs" / n / "files", repo, dirs_exist_ok=True)
        commit()
        out["before" if n == "1" else "after"] = dump()
    out["review"] = dump(heads[1], heads[2])
(HERE / "greenhouse.json").write_text(json.dumps(out, ensure_ascii=False, separators=(",", ":")), encoding="utf-8", newline="\n")
print("步骤", {k: sum(len(f["steps"]) for f in v["functions"]) for k, v in out.items()})
