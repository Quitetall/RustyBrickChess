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
from contextlib import closing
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


def quit_app():
    if WIN:
        ui.click(24, 43)
        time.sleep(0.5)
        shot("exit-menu")
        ui.click(43, 164)
    else:
        hot("q")
    wait(lambda: proc.poll() is not None, "quit failed")
    assert proc.returncode == 0
    with socket.socket() as s:
        s.settimeout(2)
        assert s.connect_ex(("127.0.0.1", port)) != 0
    record("quit stopped server")


def launch():
    global proc, base, port, token
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        port = sock.getsockname()[1]
    token = secrets.token_hex(32)
    base = f"http://127.0.0.1:{port}"
    env.update(RBC_PORT=str(port), RBC_DESKTOP_TOKEN=token)
    proc = subprocess.Popen([str(exe)], env=env, cwd=root, stdout=subprocess.DEVNULL)


def restore_session():
    # A fresh loopback port gives a blank localStorage origin but retains
    # the host cookie. The same client must write back the restored state.
    launch()
    wait(lambda: api("/api/health"), "no fixture server")
    wait(lambda: windows() == 1, "no fixture window")
    time.sleep(5)
    with closing(sqlite3.connect(db)) as c:
        client = c.execute("select client from sessions order by updated desc limit 1").fetchone()[0]

    def post(route, data):
        req = urllib.request.Request(
            base + route,
            headers={"x-rbc-token": token, "Content-Type": "application/json"},
            data=json.dumps(data).encode(),
        )
        return json.loads(urllib.request.urlopen(req, timeout=10).read())

    pgn = '[White "Saved White"]\n[Black "Saved Black"]\n[Result "*"]\n\n1. e4 e5 2. Nf3 *'
    game = post("/api/games", dict(pgn=pgn))["imported"][0]
    ws = post("/api/workspaces", dict(title="Baseline analysis", kind="analysis"))["id"]
    boards = [
        post(
            "/api/boards",
            dict(
                parent_kind="workspace",
                parent_id=ws,
                kind="analysis",
                title=title,
                start_fen="rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1",
                content_json=json.dumps(dict(moves=moves)),
            ),
        )
        for title, moves in [("Baseline A", ["d4", "d5"]), ("Baseline B", ["e4", "e5", "Nf3"])]
    ]
    tabs = [
        dict(
            key=41 + i,
            kind=kind,
            title=title,
            game_id=None,
            pgn="",
            ply=0,
            variant="standard",
            preview_only=False,
            moves=[],
        )
        for i, (kind, title) in enumerate(
            [
                ("database", "Saved games"),
                ("analysis", "Saved analysis"),
                ("openings", "Saved openings"),
                ("puzzles", "Saved puzzles"),
            ]
        )
    ]
    tabs[1].update(game_id=game, pgn=pgn, ply=2, moves=["e4", "e5", "Nf3"], boards=boards, active_board=1, server_id=ws)
    session = dict(workspaces=tabs, active=42, seq=45, tab="analysis")
    with closing(sqlite3.connect(db)) as c, c:
        c.execute("INSERT INTO legacy_sessions (client,payload,updated) VALUES ('check-legacy','{}',1)")
    api("/api/session", dict(client=client, payload=json.dumps(session)))
    quit_app()

    def check(tab):
        value = json.loads(json.loads(api("/api/session?client=" + client))["payload"] or "{}")
        items = value.get("workspaces", [])
        if len(items) != 4 or value["tab"] != tab:
            return False
        assert value["active"] == 42
        assert [(x["key"], x["kind"], x["title"]) for x in items] == [(x["key"], x["kind"], x["title"]) for x in tabs]
        w = items[1]
        assert w["game_id"] == game and w["ply"] == 2 and w["server_id"] == ws and w["active_board"] == 1
        assert w["boards"][1]["id"] == boards[1]["id"] and json.loads(w["boards"][1]["content_json"])["moves"] == [
            "e4",
            "e5",
            "Nf3",
        ]
        return True

    launch()
    wait(lambda: windows() == 1, "cold launch failed")
    wait(lambda: check("home"), "cold launch failed to recover the exact saved session")
    shot("09-restored")
    record("fresh origin restored client, tab order, active game, boards and ply")
    assert "older session" in page()
    ui.click(min(1280, ui.size().width) - 69, 105)
    time.sleep(0.5)
    shot("10-dismissed")
    assert "older session" not in page()
    ui.click(94, 256)
    time.sleep(1)
    shot("11-saved-tabs")
    ui.click(482, 88)
    time.sleep(1)
    shot("12-selected")
    wait(lambda: check("analysis"), "saved analysis did not activate", 6)
    hot("r")
    time.sleep(5)
    shot("13-reloaded")
    text = page()
    assert "older session" not in text and "Advanced" in text and check("analysis")
    record("dismissal and selected analysis survive reload")
    quit_app()


def words():
    import io

    image = ImageGrab.grab()
    data = io.BytesIO()
    image.save(data, format="PNG")
    output = subprocess.run(
        ["tesseract", "stdin", "stdout", "--psm", "11", "-c", "tessedit_create_tsv=1"],
        input=data.getvalue(),
        timeout=12,
        capture_output=True,
        check=True,
    )
    scale = ui.size().width / image.width
    for row in output.stdout.decode().splitlines()[1:]:
        fields = row.split("\t")
        if len(fields) == 12 and fields[-1]:
            x, y, w, h = map(int, fields[6:10])
            yield fields[-1].strip().lower(), int((x + w / 2) * scale), int((y + h / 2) * scale)


def click_word(word, right=False):
    def locate():
        hits = [(x, y) for text, x, y in words() if word in text]
        if hits:
            return max(hits) if right else min(hits)

    x, y = wait(locate, "missing word " + word, 6)
    ui.click(x, y)
    time.sleep(1)


def linux_handoffs(active_game):
    assert tuple(ui.size()) == (1700, 1120)
    click_word("browse")
    shot("09-library")
    click_word("northwind")
    time.sleep(1)
    shot("10-analysis")
    assert any("advanced" in word for word, _, _ in words())
    assert "Northwind" in page()
    game = wait(active_game, "Library did not open in Analysis", 6)
    assert "Northwind" in game["title"] and game["moves"] == ["e4", "e5", "Nf3", "Nc6"]
    record("Library to Analysis")
    ui.click(27, 176)  # Compact rail on the isolated Linux desktop
    shot("11-setup")
    ui.click(934, 201)
    time.sleep(0.8)
    shot("11-person")
    ui.click(1066, 656)
    time.sleep(1)
    ui.click(510, 779)
    ui.click(510, 587)
    time.sleep(0.5)
    shot("12-playing")
    click_word("resign")
    shot("13-confirm")
    ui.click(1124, 936)
    time.sleep(1)
    shot("14-result")
    ui.click(1068, 923)
    time.sleep(1)
    shot("15-analysis")
    assert any("advanced" in word for word, _, _ in words())
    game = wait(active_game, "Play did not open in Analysis", 6)
    assert game["moves"] == ["e4"] and game["ply"] == 1, game
    record("Play to Analysis")


def handoffs():
    # GitHub-hosted desktop images currently use 1024 x 768. Refuse to
    # click outside that fixture. Assert actions using the saved game state.

    def click(x, y):
        ui.click(x, y)
        time.sleep(1)

    def active_game():
        with closing(sqlite3.connect(db)) as conn:
            row = conn.execute("select payload from sessions order by updated desc limit 1").fetchone()
        state = json.loads(row[0])
        if state["tab"] == "analysis":
            return next((w for w in state["workspaces"] if w["key"] == state["active"]), None)

    if sys.platform == "linux":
        return linux_handoffs(active_game)
    assert tuple(ui.size()) == (1024, 768)
    click(923, 324)
    shot("14-library")
    # The empty workspace strip collapses. Locate the selected game's
    # lime left edge instead of assuming a fixed offset below the header.
    image = ImageGrab.grab().convert("RGB")
    # The compact preview toggle and selection toolbar precede the table.
    # The row highlight starts to the right of the checkbox column.
    rows = [y for y in range(300, 480) if any(image.getpixel((x, y)) == (212, 242, 138) for x in range(280, 305))]
    assert len(rows) >= 8, "selected Library row missing"
    click(410, rows[len(rows) // 2])
    shot("15-library-analysis")
    game = wait(active_game, "library handoff failed", 5)
    assert "Northwind" in game["title"] and game["moves"] == ["e4", "e5", "Nf3", "Nc6"]
    record("Library to Analysis")
    click(34, 177)
    if WIN:
        desktop = ctypes.windll.user32
        hwnd = desktop.GetForegroundWindow()
        desktop.ShowWindow(hwnd, 9)
        assert desktop.SetWindowPos(hwnd, 0, 0, 0, 1024, 720, 4)
        time.sleep(1)
    shot("16-setup")
    click(680, 201)
    shot("17-person")

    def primary():
        image = ImageGrab.grab().convert("RGB")
        for y in range(700, 325, -1):
            r, g, b = image.getpixel((899, y)) if y > 640 else image.getpixel((780, y))
            if r > 225 and 80 < g < 160 and b < 140:
                click(899 if y > 640 else 780, y - 12)
                return
        raise RuntimeError("primary action missing")

    primary()
    shot("18-playing")
    # Locate the board by the two square colours.
    image = ImageGrab.grab().convert("RGB")

    def square(x, y):
        r, g, b = image.getpixel((x, y))
        return (70 < r < 125 and 115 < g < 165 and 109 < b < 160) or (185 < r < 229 and 205 < g < 245 and 195 < b < 242)

    ys = [y for y in range(100, 690) if square(298, y)]
    top, bottom = min(ys), max(ys)
    size = (bottom - top + 1) / 8
    assert 48 < size < 75, (top, bottom)
    left = min(x for x in range(70, 400) if square(x, int(top + 3.5 * size)))
    if WIN:
        for move in ("f2f3", "e7e5", "g2g4", "d8h4"):
            for file, rank in (move[:2], move[2:]):
                click(left + (ord(file) - ord("a") + 0.5) * size, top + (8.5 - int(rank)) * size)
            shot("move-" + move)
        expected = ["f3", "e5", "g4", "Qh4#"]
    else:
        click(left + 4.5 * size, top + 6.5 * size)
        click(left + 4.5 * size, top + 4.5 * size)
        shot("19-move")
        click(936, 668)
        shot("20-confirm")
        primary()
        expected = ["e4"]
    shot("21-result")
    click(810, 654 if MAC else 653)
    shot("22-play-analysis")
    game = wait(active_game, "play handoff failed", 6)
    assert game["moves"] == expected and game["ply"] == len(expected)
    record("Play to Analysis")


def exercise(root):
    wait(lambda: api("/api/health"), "desktop server unavailable", 65)
    api("/api/settings", {"sound_enabled": False, "sound_volume": 0})
    assert not json.loads(api("/api/settings"))["sound_enabled"]
    assets = {}
    for name in [
        "index.html",
        "pkg/rbc-frontend.js",
        "pkg/rbc-frontend_bg.wasm",
        *sorted(str(path.relative_to(resources)).replace("\\", "/") for path in (resources / "styles").glob("*.css")),
    ]:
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
    if os.getenv("RBC_HANDOFFS") == "hosted":
        handoffs()
        quit_app()
        return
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
    quit_app()
    if os.getenv("RBC_RESTORE") == "1":
        restore_session()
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
        env = dict(
            os.environ,
            RBC_DATA=str(db.parent),
            RBC_DB=str(db),
            WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS="--mute-audio",
        )
        for key in ("RBC_STATIC", "RBC_DESKTOP_PRINT_URL", "STOCKFISH_PATH"):
            env.pop(key, None)
        launch()
        try:
            exercise(root)
        except Exception:
            shot("failure")
            raise
        finally:
            if proc.poll() is None:
                proc.terminate()
                proc.wait(timeout=12)
