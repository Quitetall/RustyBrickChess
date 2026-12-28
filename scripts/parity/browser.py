"""Recheck recorded suites against pinned test sources in this checkout."""

import hashlib
import json
import re
import subprocess
import sys
from pathlib import Path

if not __debug__ or len(sys.argv) != 2:
    raise SystemExit("Run without -O and pass the evidence directory")
here = Path(__file__).resolve().parent
root = Path(sys.argv[1]).resolve()
out = root
sha = (root / "revision").read_text().strip()
assert re.fullmatch("[0-9a-f]{40}", sha)


def read(p):
    return json.loads(p.read_text())


def git(*args):
    return subprocess.check_output(["git", *args], timeout=20)


def sha256(data):
    return hashlib.sha256(data).hexdigest()


checks = read(here / "checks.json")
manifest = read(out / "acceptance/run-1/run.json")
identity = {k: manifest[k] for k in ("server_sha256", "resources", "runtime")}
build = sha256(json.dumps(identity, sort_keys=True).encode())
cdp = "apps/rusty-brick-chess/frontend/tests/cdp/"


def scripts(commit):
    import io
    import tarfile

    with tarfile.open(fileobj=io.BytesIO(git("archive", commit, cdp))) as tar:
        return {Path(f.name).name: sha256(tar.extractfile(f).read()) for f in tar if f.name.endswith(".js")}


suite_sha = (root / "suite-revision").read_text().strip()
assert re.fullmatch("[0-9a-f]{40}", suite_sha)
assert scripts(suite_sha) == manifest["scripts"]
# A test-only follow-up may qualify the same candidate. Refuse any change
# outside tests, docs and harnesses, including production code in Rust files.
for changed in git("diff", "--name-only", sha, suite_sha).decode().splitlines():
    if changed.startswith((cdp, "docs/", "scripts/parity/", "crates/rbc-db/tests/")) or changed in (
        "justfile",
        "scripts/check_rbc_browser.py",
    ):
        continue
    assert changed in {
        "apps/rusty-brick-chess/src/api/" + p + ".rs" for p in ("storage", "scheduler", "analysis/backlog")
    }, changed

    def production(commit, changed=changed):
        code = git("show", commit + ":" + changed)
        before, tests = code.split(b"#[cfg(test)]\nmod tests {", 1)
        return before

    assert production(sha) == production(suite_sha), changed
assert manifest["runtime"]
for path, digest in manifest["runtime"].items():
    assert sha256(git("show", sha + ":" + path)) == digest, path
assert len(manifest["suites"]) == 114
proof = {}
for run in ["acceptance/run-1", "accounts", "services", "knight"]:
    folder = out
    path = folder / run
    m = read(path / "run.json")
    assert all(m[k] == manifest[k] for k in manifest if k not in ("suites", "scripts"))
    expected = scripts(suite_sha)
    assert m["scripts"] == expected
    for suite in m["suites"]:
        assert expected[suite + ".js"] == manifest["scripts"][suite + ".js"]
    assert expected["browser.js"] == manifest["scripts"]["browser.js"]
    batch = (folder / ("acceptance.log" if run.startswith("acceptance") else run + ".log")).read_text()
    assert "FAIL " not in batch
    for suite in m["suites"]:
        log = path / suite / "test.log"
        assert suite not in proof
        assert re.search(r"^PASS " + suite + r": \w+_PASS$", batch, re.M), suite
        assert log.read_text().strip().endswith("_PASS"), suite
        assert read(log.with_name("assets.json")) == manifest["assets"]
        proof[suite] = str(log)
assert set(proof) == set(sum(checks.values(), [])) and len(proof) == 118
assert "ALL CHECKS PASSED" in (out / "acceptance.log").read_text()
assert '"authenticated":true' in Path(proof["live_online_accounts"]).read_text()
assert read(Path(proof["live_model_controls"]).with_name("runtime-cleanup.json")) == {
    "owned_runtime": True,
    "model_unloaded": True,
}
assert read(out / "acceptance/mcp/run.json")["server_sha256"] == manifest["server_sha256"]
for transport in ["stdio", "http"]:
    assert (out / f"acceptance/mcp/mcp/{transport}.log").read_text().strip().endswith("_PASS")
plan = {}
for line in git("show", suite_sha + ":docs/app/ui-redesign/plan.md").decode().splitlines():
    if line.startswith(("| [ ] RBCUI-", "| [x] RBCUI-")):
        id_, old, new = line.strip("|").split("|", 2)
        plan[id_.split()[-1]] = old.strip(), new.strip()
    if line.startswith("- [x] RBCUI-NEW-"):
        plan[line.split()[2]] = ("New workspace behavior", line.split(" — ", 1)[1])
assert set(plan) == set(checks) and len(checks) == 60
rows = []
for id_, names in checks.items():
    key = id_[6:]
    old, expected = plan[id_]
    item = dict(
        id=id_,
        old_path=old,
        expected=expected,
        new_path=expected.split(". ")[0],
        build=build,
        platform="Linux Chromium",
        input="CDP, HTTP, persisted state or exported files as exercised by named suite",
        fixture="Isolated database, test provider, UCI or live dependency as named",
        check=", ".join(names),
        evidence="; ".join(proof[n] for n in names),
        status="PASS",
    )
    if key == "LIB-09":
        item.update(
            platform="Linux, Windows, macOS",
            status="UNKNOWN",
            fixture="Installed Tauri host required",
            input="Native menus, accelerators, dialogs",
            check="Installed app and webview handoffs pending",
            evidence="docs/app/ui-redesign/plan.md RBCUI-LIB-09",
        )
    rows.append(item)
ledger = out / "parity-ledger.json"
ledger.write_text(json.dumps(rows, indent=2, ensure_ascii=False) + "\n")
(out / "candidate-build.json").write_text(
    json.dumps(dict(identity, build=build, suites=proof, commit=sha), indent=2) + "\n"
)
cmd = ["python3", "-B", "scripts/check_rbc_ui_parity.py", str(ledger), "--build", build]
for name, extra, code in [
    ("cutover", [], 1),
    ("slice", [a for r in rows if r["status"] == "PASS" for a in ("--id", r["id"])], 0),
]:
    result = subprocess.run(cmd + extra, capture_output=True, text=True, timeout=15)
    t = result.stdout + result.stderr
    print(t)
    assert result.returncode == code
    if code:
        assert set(t.splitlines()) == {r["id"] + ": " + r["status"] for r in rows if r["status"] != "PASS"}
    (out / (name + ".log")).write_text(t)
