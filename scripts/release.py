"""发布用。check vX.Y.Z：核对各处版本号和更新记录；pack vX.Y.Z：把要发布的文件放进 target/publish。"""

import hashlib, json, re, shutil, sys
from datetime import datetime, timezone
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
what, tag = sys.argv[1:]
version = tag.removeprefix("v")


def read(p):
    return (ROOT / p).read_text(encoding="utf-8")


found = re.search(rf"^## {re.escape(version)}\n(.*?)(?=^## |\Z)", read("CHANGELOG.md"), re.S | re.M)
notes = found.group(1).strip() if found else ""

if what == "check":
    have = {
        "Cargo.toml": re.search(r'\[workspace\.package\]\s*version = "(.+?)"', read("Cargo.toml")).group(1),
        "package.json": json.loads(read("package.json"))["version"],
        "tauri.conf.json": json.loads(read("src-tauri/tauri.conf.json"))["version"],
    }
    wrong = {k: v for k, v in have.items() if v != version}
    if wrong or not notes:
        sys.exit(f"标签是 {tag}，对不上的：{wrong}" if wrong else f"CHANGELOG.md 里没有 {version}")
    print(f"{version}，都对得上")
else:
    out = ROOT / "target/publish"
    out.mkdir(parents=True, exist_ok=True)
    (setup,) = (ROOT / "target/release/bundle/nsis").glob(f"*_{version}_x64-setup.exe")
    sig = setup.with_name(setup.name + ".sig")
    for f in (setup, sig):
        shutil.copy2(f, out)
    url = f"https://github.com/ana52070/vibec/releases/download/{tag}/{setup.name}"
    latest = {
        "version": version,
        "notes": notes,
        "pub_date": datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
        "platforms": {"windows-x86_64": {"signature": sig.read_text(encoding="utf-8").strip(), "url": url}},
    }
    (out / "latest.json").write_text(json.dumps(latest, ensure_ascii=False, indent=2), encoding="utf-8")
    digest = hashlib.sha256(setup.read_bytes()).hexdigest()
    (ROOT / "target/notes.md").write_text(f"{notes}\n\n---\n\n`{setup.name}`  \nSHA-256 `{digest}`\n", encoding="utf-8")
    print(*(f"{f.name}  {f.stat().st_size}" for f in sorted(out.iterdir())), sep="\n")
