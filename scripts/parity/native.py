import hashlib
import json
import subprocess
import sys
from pathlib import Path

if not __debug__ or len(sys.argv) != 2:
    raise SystemExit("Run without -O and pass the evidence directory")
here = Path(__file__).resolve().parent
root = Path(sys.argv[1]).resolve()


def read(path):
    return json.loads(path.read_text())


sha = (root / "revision").read_text().strip()
receipt = read(root / "installers.json")
assert receipt["conclusion"] == "success" and receipt["head_sha"] == sha
browser = read(root / "candidate-build.json")
assert browser["commit"] == sha
suite = read(root / "acceptance/run-1/run.json")
proof = {}
needed = set(read(here / "required-linux.json"))
assert len(needed) >= 13
for platform, folder, receipt_dir in [
    ("linux-release", root / "hosted-linux", root),
    ("macos-arm64", root / "macos-arm64", root / "macos-arm64"),
    ("windows-x64", root / "windows-x64", root / "windows-x64"),
]:
    checks = read(folder / "checks.json")
    assert needed <= set(checks) and checks.count("quit stopped server") == 3
    served = read(folder / "served.json")
    for key in ["index.html", *[k for k in suite["resources"] if k.startswith("styles/") and k.endswith(".css")]]:
        data = subprocess.check_output(
            ["git", "show", sha + ":apps/rusty-brick-chess/frontend/public/" + key], timeout=10
        )
        assert hashlib.sha256(data).hexdigest() == suite["resources"][key]
        if platform == "windows-x64":
            data = data.replace(b"\n", b"\r\n")
        assert hashlib.sha256(data).hexdigest() == served[key], key
    if receipt_dir:
        receipt = (receipt_dir / "rbc-build-receipt.txt").read_text().splitlines()
        assert receipt[0] == "commit " + sha
        for line in receipt[1:]:
            digest, key = line.split()
            assert served[key.removeprefix("*")] == digest
    else:
        assert all(suite["resources"][key] == v for key, v in served.items())
    if platform in ("macos-arm64", "windows-x64"):
        run = read(folder / "run.json")
        assert run["conclusion"] == "success" and run["event"] == "workflow_dispatch"
        assert read(folder / "job.json")["conclusion"] == "success"
        assert not (folder / "diagnostic.txt").exists()
    for i in range(1, 14):
        assert any(p.stat().st_size > 1000 for p in folder.glob(f"{i:02}-*.png"))
    proof[platform] = str(folder / "checks.json")
for lane, platform in [
    ("hosted-handoffs", "hosted-linux"),
    ("windows-handoffs", "windows-x64"),
    ("macos-handoffs", "macos-arm64"),
]:
    assert read(root / lane / "served.json") == read(root / platform / "served.json")
    if platform in ["macos-arm64", "windows-x64"]:
        assert read(root / lane / "job.json")["conclusion"] == "success"
        assert (root / lane / "downloads.txt").read_text().split()[0] == (
            root / platform / "downloads.txt"
        ).read_text().split()[0]
    proof[lane] = str(root / lane / "checks.json")
    assert {"Library to Analysis", "Play to Analysis"} <= set(read(root / lane / "checks.json"))
rows = read(root / "parity-ledger.json")
row = next(row for row in rows if row["id"] == "RBCUI-LIB-09")
row.update(
    status="PASS",
    platform="Linux x86_64, macOS arm64, Windows x86_64",
    fixture="Isolated desktop profiles, PGN Northwind / Southwind and Second.db",
    input="Native OS keys and dialogs in installed Tauri windows",
    check="Picker cancel, PGN import and visible notice, database switch and refresh, reload, second window, close, quit and session restore",
    evidence="; ".join(proof.values()),
)
assert len(rows) == 60 and all(row["status"] == "PASS" for row in rows)
dest = root / "native-parity-ledger.json"
dest.write_text(json.dumps(rows, indent=2, ensure_ascii=False) + "\n")
result = subprocess.check_output(
    [sys.executable, "-B", "scripts/check_rbc_ui_parity.py", str(dest), "--build", browser["build"]],
    timeout=15,
    text=True,
)
(root / "native-gate.log").write_text(result)
print(result)
