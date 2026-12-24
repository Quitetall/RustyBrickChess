"""Exercise an installed RBC in an isolated test desktop. No production DB or profile."""

import ctypes
import hashlib
import json
import os
import secrets
import socket
import sqlite3
import subprocess
import sys
import tempfile
import time
import urllib.request
from pathlib import Path

import pyautogui as ui
import pyperclip
from PIL import ImageGrab

MAC = sys.platform == "darwin"
WIN = sys.platform == "win32"
MOD = "command" if MAC else "ctrl"
out = Path(sys.argv[2]).resolve()
out.mkdir(parents=True, exist_ok=True)
exe = Path(sys.argv[1]).absolute()
ui.PAUSE = 0.12
checks = []
issues = []


def record(check):
    print("PASS", check, flush=True)
    checks.append(check)
    (out / "checks.json").write_text(json.dumps(checks, indent=2))


def wait(fn, reason, seconds=25):
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        try:
            value = fn()
            if value:
                return value
        except (OSError, ValueError):
            pass
        time.sleep(0.3)
    raise RuntimeError(reason)


def shot(name):
    time.sleep(0.45)

    def capture():
        image = ImageGrab.grab()
        if name in ("failure", "02-cancel-picker", "03-pgn-picker", "05-database-picker"):
            return image
        # The DOM can respond to Copy before WebKit has painted its surface.
        pixels = list(image.convert("RGB").resize((100, 80)).get_flattened_data())
        if sum(g > r + 12 and b > r + 10 and g < 155 for r, g, b in pixels) > 350:
            return image
        ui.moveRel(1, 0)
        return None

    wait(capture, "no rendered RBC surface for " + name, 15).save(out / (name + ".png"))


def hot(*keys):
    ui.hotkey(MOD, *keys, interval=0.07)
    time.sleep(0.5)


def page():
    pyperclip.copy("")
    hot("a")
    hot("c")
    text = pyperclip.paste()
    ui.press("esc")
    return text


def windows():
    if WIN:
        desktop = ctypes.windll.user32
        result = []

        @ctypes.WINFUNCTYPE(ctypes.c_bool, ctypes.c_void_p, ctypes.c_void_p)
        def visit(hwnd, _):
            title = ctypes.create_unicode_buffer(256)
            if desktop.IsWindowVisible(ctypes.c_void_p(hwnd)):
                desktop.GetWindowTextW(ctypes.c_void_p(hwnd), title, 256)
                if title.value == "RustyBrickChess":
                    result.append(hwnd)
            return True

        desktop.EnumWindows(visit, 0)
        return len(result)
    if MAC:
        return int(
            subprocess.check_output(
                [
                    "osascript",
                    "-e",
                    f'tell application "System Events" to count windows of (first process whose unix id is {proc.pid})',
                ],
                timeout=8,
                text=True,
            ).strip()
        )
    return len(
        subprocess.run(
            ["xdotool", "search", "--onlyvisible", "--name", "^RustyBrickChess$"],
            capture_output=True,
            text=True,
            timeout=5,
        ).stdout.splitlines()
    )


def dialog():
    hwnd = ctypes.windll.user32.GetForegroundWindow()
    name = ctypes.create_unicode_buffer(256)
    ctypes.windll.user32.GetClassNameW(hwnd, name, 256)
    return name.value == "#32770"


def picker(database=False):
    if WIN:
        ui.click(419, 105)
        time.sleep(0.4)
    hot(*(["shift", "o"] if database else ["o"]))
    time.sleep(1)
    if WIN and not dialog():
        issues.append("missing keyboard picker " + str(database))
        ui.click(24, 43)
        time.sleep(0.5)
        shot("database-menu" if database else "file-menu")
        ui.press("down")
        if database:
            ui.press("down")
        ui.press("enter")
        wait(dialog, "Windows file dialog unavailable", 8)


def choose(path):
    if MAC:
        hot("shift", "g")
    elif not WIN:
        hot("l")
    pyperclip.copy(str(path))
    hot("v")
    time.sleep(0.8)
    ui.press("enter")
    if MAC:
        time.sleep(1.2)
        ui.press("enter")
    time.sleep(1)


def api(path, body=None):
    req = urllib.request.Request(
        base + path,
        headers={"x-rbc-token": token, "Content-Type": "application/json"},
        data=json.dumps(body).encode() if body is not None else None,
        method="PUT" if body is not None else "GET",
    )
    with urllib.request.urlopen(req, timeout=5) as response:
        return response.read()


def current():
    return next(x["name"] for x in json.loads(api("/api/databases")) if x["current"])


def games():
    return json.loads(api("/api/health"))["games"]


def exercise(root):
    wait(lambda: api("/api/health"), "desktop server unavailable", 65)
    api("/api/settings", {"sound_enabled": False, "sound_volume": 0})
    assert not json.loads(api("/api/settings"))["sound_enabled"]
    assets = {}
    for name in ["index.html", "pkg/rbc-frontend.js", "pkg/rbc-frontend_bg.wasm", "styles/shell.css", "styles/app.css"]:
        data = api("/" if name == "index.html" else "/" + name)
        digest = hashlib.sha256(data).hexdigest()
        assert digest == hashlib.sha256((resources / name).read_bytes()).hexdigest(), name
        assets[name] = digest
    (out / "served.json").write_text(json.dumps(assets, indent=2))
    record("installed resources match loopback responses")
    wait(lambda: windows() == 1, "missing desktop window")
    time.sleep(7)
    shot("01-home")
    before = current()
    assert games() == 0
    other = root / "Second.db"
    with sqlite3.connect(db) as source, sqlite3.connect(other) as copy:
        source.backup(copy)
    source.close()
    copy.close()
    file = root / "Native.pgn"
    file.write_text(
        '[Event "Native test"]\n[White "Northwind"]\n[Black "Southwind"]\n[Result "1-0"]\n\n1. e4 e5 2. Nf3 Nc6 1-0\n'
    )
    picker()
    shot("02-cancel-picker")
    ui.press("esc")
    time.sleep(0.7)
    if WIN:
        assert not dialog()
    assert current() == before and games() == 0
    record("cancel leaves database unchanged")
    picker()
    shot("03-pgn-picker")
    choose(file)
    wait(lambda: games() == 1, "PGN not imported")
    time.sleep(1)
    shot("04-imported")
    record("native PGN import")
    text = page()
    for expected, label in [("Northwind", "imported game visible"), ("imported 1 game", "import notification visible")]:
        if expected in text:
            record(label)
        else:
            issues.append(label)
            print("MISSING", label, flush=True)
    if MAC:
        ui.click(145, 13)
        time.sleep(0.5)
        shot("file-menu")
        ui.press("esc")
    picker(True)
    shot("05-database-picker")
    choose(other)
    wait(lambda: current() == "Second" and games() == 0, "database not switched")

    def refreshed():
        text = page()
        return "database: Second" in text and "Northwind" not in text and "Recent games" in text

    try:
        wait(refreshed, "database switch was not reflected in webview", 9)
        record("database notification and refreshed game list")
    except RuntimeError as error:
        issues.append(str(error))
        print("MISSING", error, flush=True)
    shot("06-switched")
    record("native database switch to empty copy")
    hot("r")

    def reloaded():
        text = page()
        return "Recent games" in text and "database: Second" not in text and "Northwind" not in text

    wait(reloaded, "reload did not restore Home and clear the transient notice")
    shot("07-reload")
    assert current() == "Second"
    record("reload refreshed webview")
    hot("n")
    if WIN and windows() == 1:
        time.sleep(3)
        if windows() == 1:
            issues.append("new window shortcut failed")
            ui.click(96, 43)
            time.sleep(0.5)
            shot("view-menu")
            ui.press("down")
            ui.press("enter")
    wait(lambda: windows() == 2, "new window missing")
    wait(lambda: "Recent games" in page(), "new window did not render")
    shot("08-new-window")
    record("two native windows")
    if WIN:
        ui.hotkey("alt", "f4")
    else:
        hot("w")
    wait(lambda: windows() == 1, "close did not leave one window")
    record("close window")
    if WIN:
        ui.click(24, 43)
        ui.press("end")
        ui.press("enter")
    else:
        hot("q")
    wait(lambda: proc.poll() is not None, "quit failed")
    assert proc.returncode == 0
    with socket.socket() as s:
        s.settimeout(2)
        assert s.connect_ex(("127.0.0.1", port)) != 0
    record("quit stopped server")
    if issues:
        raise RuntimeError("Unverified desktop actions: " + ", ".join(issues))


if __name__ == "__main__":
    if not (os.getenv("GITHUB_ACTIONS") == "true" or (sys.platform == "linux" and os.getenv("RBC_ISOLATED_X") == "1")):
        raise SystemExit("Only run on an isolated desktop")
    resources = Path(sys.argv[3]).absolute()
    with tempfile.TemporaryDirectory() as folder:
        root = Path(folder)
        db = root / "data" / "Parity.db"
        db.parent.mkdir()
        with socket.socket() as s:
            s.bind(("127.0.0.1", 0))
            port = s.getsockname()[1]
        token = secrets.token_hex(32)
        base = f"http://127.0.0.1:{port}"
        env = dict(
            os.environ,
            RBC_PORT=str(port),
            RBC_DESKTOP_TOKEN=token,
            RBC_DATA=str(db.parent),
            RBC_DB=str(db),
            WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS="--mute-audio",
        )
        for key in ("RBC_STATIC", "RBC_DESKTOP_PRINT_URL", "STOCKFISH_PATH"):
            env.pop(key, None)
        proc = subprocess.Popen([str(exe)], env=env, cwd=root, stdout=subprocess.DEVNULL)
        try:
            exercise(root)
        except Exception:
            shot("failure")
            raise
        finally:
            if proc.poll() is None:
                proc.terminate()
                proc.wait(timeout=12)
