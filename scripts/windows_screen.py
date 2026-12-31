"""Scan explicit Windows build outputs before upload or execution. Never run a candidate."""

import argparse
import hashlib
import json
import os
import subprocess
from pathlib import Path

# Release hold until the Defender report has been resolved and reviewed.
HELD = {"1fc3a25dc4fa418d654ff7c387e277210de48a753342d09793848a25fd47078d"}


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def defender():
    # Use Windows PowerShell for the built-in Defender module. No changes to protection policy.
    shell = Path(os.environ["SystemRoot"]) / "System32/WindowsPowerShell/v1.0/powershell.exe"
    script = """
    $ErrorActionPreference = 'Stop'
    Update-MpSignature
    $s = Get-MpComputerStatus
    if (!$s.AMServiceEnabled -or !$s.AntivirusEnabled -or !$s.AntivirusSignatureVersion -or
        !$s.AntivirusSignatureLastUpdated -or $s.AntivirusSignatureLastUpdated -lt (Get-Date).AddDays(-2)) {
        throw 'Defender unavailable or signatures stale'
    }
    $s | Select-Object AMEngineVersion, AntivirusSignatureVersion | ConvertTo-Json -Compress
    """
    info = subprocess.check_output([shell, "-NoProfile", "-NonInteractive", "-Command", script], text=True, timeout=300)
    return json.loads(info)


def scan(path):
    tool = Path(os.environ["ProgramFiles"]) / "Windows Defender/MpCmdRun.exe"
    # Custom report-only mode ignores exclusions, scans archives and returns detections
    # without treating a successfully remediated threat as a clean scan.
    subprocess.run([tool, "-Scan", "-ScanType", "3", "-File", path, "-DisableRemediation"], check=True, timeout=300)


def candidates(root, mode):
    if mode == "native":
        files = list(root.rglob("*.exe"))
        if len(files) != 1 or not files[0].name.endswith("-setup.exe"):
            raise ValueError("expected exactly one NSIS installer")
        return files
    files = [
        Path("apps/rusty-brick-chess/src-tauri/bundled-engine/stockfish.exe"),
        root / "rusty-brick-chess-desktop.exe",
    ]
    patterns = ["nsis/*-setup.exe"]
    if mode == "release":
        patterns.append("msi/*.msi")
    for pattern in patterns:
        matches = list((root / "bundle").glob(pattern))
        if len(matches) != 1:
            raise ValueError(f"expected one {pattern}")
        files.extend(matches)
    return files


def screen(files):
    if not files or any(not p.is_file() or p.stat().st_size == 0 for p in files):
        raise ValueError("missing or empty build output")
    before = {p: digest(p) for p in files}
    if HELD.intersection(before.values()):
        raise ValueError("held Windows installer, see docs/app/releasing.md")
    status = defender()
    for path in files:
        print(f"Scanning {path.name} {before[path]}", flush=True)
        scan(path.resolve())
    if any(digest(p) != expected for p, expected in before.items()):
        raise ValueError("file changed during scan")
    return {"defender": status, "sha256": {p.name: sha for p, sha in before.items()}}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("mode", choices=["test", "release", "native"])
    args = parser.parse_args()
    root = Path("installer" if args.mode == "native" else "rbc-desktop-target/release")
    report = screen(candidates(root, args.mode))
    report["commit"] = subprocess.check_output(["git", "rev-parse", "HEAD"], text=True, timeout=10).strip()
    output = Path("evidence" if args.mode == "native" else ".") / "windows-defender.json"
    output.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    print(report)
