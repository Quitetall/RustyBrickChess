#!/usr/bin/env python3
"""Run RBC browser suites with a fresh database, owned processes, and build receipts."""

import argparse
import hashlib
import json
import os
import re
import shutil
import signal
import socket
import sqlite3
import subprocess
import time
from contextlib import ExitStack
from pathlib import Path
from tempfile import TemporaryDirectory
from urllib.error import URLError
from urllib.request import Request, urlopen

ROOT = Path(__file__).resolve().parents[1]
APP = ROOT / "apps/rusty-brick-chess"
CDP = APP / "frontend/tests/cdp"
SELF_HOSTED = {"cdp_ai_approvals", "cdp_ai_context", "cdp_ai_scopes", "cdp_ai_stream"}
ASSETS = ("index.html", "pkg/rbc-frontend.js", "pkg/rbc-frontend_bg.wasm")


def free_ports(count):
    with ExitStack() as stack:
        sockets = [stack.enter_context(socket.socket()) for _ in range(count)]
        for sock in sockets:
            sock.bind(("127.0.0.1", 0))
        return [sock.getsockname()[1] for sock in sockets]


def stop(process):
    # Each process owns its group, including browsers spawned by the test.
    try:
        os.killpg(process.pid, signal.SIGTERM)
    except ProcessLookupError:
        return
    try:
        process.wait(timeout=3)
    except subprocess.TimeoutExpired:
        os.killpg(process.pid, signal.SIGKILL)
        process.wait(timeout=3)


def start(stack, cmd, log, env):
    output = stack.enter_context(log.open("wb"))
    proc = subprocess.Popen(cmd, cwd=APP, env=env, stdout=output, stderr=subprocess.STDOUT, start_new_session=True)
    stack.callback(stop, proc)
    return proc


def serve_ready(proc, base):
    # A debug build on a host shared with CI and other projects can take well over 30 s
    # to answer; a slow start is not what these suites test.
    deadline = time.monotonic() + float(os.environ.get("RBC_CDP_HEALTH_TIMEOUT", "120"))
    while time.monotonic() < deadline:
        if proc.poll() is not None:
            raise RuntimeError(f"app process exited ({proc.returncode})")
        try:
            with urlopen(base + "api/health", timeout=1) as response:
                if response.status == 200:
                    return
        except (OSError, URLError):
            time.sleep(0.2)
    raise RuntimeError("app health check timed out")


def cleanup_live_model(server_pid, port, receipt):
    try:
        args = Path(f"/proc/{server_pid}/cmdline").read_bytes().split(b"\0")
        owned = b"serve" in args and f"serve.url=http://127.0.0.1:{port}".encode() in args
    except OSError:
        owned = False
    result = {"owned_runtime": owned, "model_unloaded": None}
    if owned:
        base = f"http://127.0.0.1:{port}/v1"
        try:
            request = Request(
                base + "/models/knightlm-smolvlm-500m/unload",
                data=b"{}",
                headers={"content-type": "application/json"},
            )
            try:
                with urlopen(request, timeout=10) as response:
                    response.read()
            except OSError:
                # Already unloaded is acceptable; verify residency below.
                pass
            with urlopen(base + "/system", timeout=5) as response:
                state = json.load(response)
            result["model_unloaded"] = not any(
                row.get("model") == "knightlm-smolvlm-500m" and row.get("state") == "loaded"
                for row in state["gpu"]["residents"]
            )
        except OSError as error:
            result["error"] = type(error).__name__
    receipt.write_text(json.dumps(result, indent=2) + "\n")


def check_suite(suite, args, scratch, expected_assets):
    started = time.monotonic()
    logs = args.evidence / suite.stem
    logs.mkdir()
    provider_port, cdp_port, lamu_port = free_ports(3)
    database = scratch / "check.db"
    env = dict(
        os.environ,
        TMPDIR=str(scratch),
        RBC_DATA=str(scratch / "data"),
        RBC_DB=str(database),
        RBC_STATIC=str(args.static),
        RBC_ADDR="127.0.0.1:0",
        RBC_LAMU_BIN="/usr/bin/false",
        RBC_LAMU_PORT=str(lamu_port),
        MODEL_URL=f"http://127.0.0.1:{provider_port}/v1/chat",
        RBC_CDP_PORT=str(cdp_port),
        RBC_CDP_PROVIDER_PORT=str(provider_port),
        RBC_CDP_EVIDENCE=str(logs),
        # Suites run from a copy in scratch, so they cannot find the repo by their own path.
        RBC_BIN=str(Path(args.server).resolve()),
        RBC_REPO=str(ROOT),
        MOCK_REASONING="controls the centre",
    )
    env.pop("RBC_LAMU_API_KEY", None)
    if args.runtime:
        env["RBC_MODEL_CODE"] = str(args.runtime)
        env["RBC_REPO"] = str(args.runtime)
    if (
        suite.stem
        in {
            "cdp_chess_core",
            "cdp_engine_preview",
            "cdp_game_report",
            "cdp_home_you",
            "cdp_analysis_v2",
            "cdp_puzzles_v2",
            "cdp_review_ai",
            "cdp_review",
            "cdp_screens",
            "cdp_study_layout",
            "cdp_sparring",
            "cdp_engine_match",
            "cdp_custom_game",
            "cdp_analysis_engine_play",
            "cdp_engine_settings",
        }
        and "STOCKFISH_PATH" not in env
    ):
        if engine := shutil.which("stockfish"):
            env["STOCKFISH_PATH"] = engine
    if suite.stem == "cdp_tournament":
        env["MOCK_FOOLS_MATE"] = "1"
        env["RBC_CDP_TOURNAMENT_FIXTURE"] = "1"
    if suite.stem == "cdp_analysis_dock":
        env["MOCK_ANALYSIS_TOOLS"] = "1"
    if suite.stem == "cdp_provider_settings":
        env["MOCK_PROVIDER_REGISTRY"] = "1"
        env["RBC_PARITY_PROVIDER_KEY"] = os.urandom(24).hex()
        env.pop("RBC_PARITY_PROVIDER_KEY_MISSING", None)
    if suite.stem == "live_model_controls":
        runtime = shutil.which("lamu")
        if not runtime:
            raise RuntimeError("LAMU is not installed")
        env["RBC_LAMU_BIN"] = runtime
        env.pop("LAMU_NO_PRELOAD", None)
        env.pop("LAMU_API_TOKEN", None)
        env.pop("RBC_LAMU_API_KEY", None)
    no_provider = suite.stem in {"cdp_ai_i18n_a11y", "cdp_chess_core"} or os.environ.get("RBC_CDP_NO_AI") == "1"
    if no_provider:
        env.pop("MODEL_URL", None)
    with ExitStack() as stack:
        if not no_provider and suite.stem not in SELF_HOSTED:
            provider = start(
                stack,
                ["python3", ROOT / "scripts/mock_provider.py", "--port", "0"],
                logs / "provider.log",
                env,
            )
            deadline = time.monotonic() + 15
            while True:
                banner = (logs / "provider.log").read_text(errors="replace")
                match = re.search(r"mock provider on (http://127\.0\.0\.1:(\d+)/v1/chat)", banner)
                if match:
                    env.update(MODEL_URL=match[1], RBC_CDP_PROVIDER_PORT=match[2])
                    break
                if provider.poll() is not None or time.monotonic() >= deadline:
                    raise RuntimeError("mock provider did not announce its listener")
                time.sleep(0.025)
        server = start(stack, [args.server], logs / "server.log", env)
        # Port zero lets the kernel reserve the listener until this server exits.
        deadline = time.monotonic() + float(env.get("RBC_CDP_HEALTH_TIMEOUT", "120"))
        while True:
            banner = (logs / "server.log").read_text(errors="replace")
            bound = re.search(r"^RustyBrickChess on (http://127\.0\.0\.1:\d+) ", banner, re.MULTILINE)
            if bound:
                break
            if server.poll() is not None or time.monotonic() >= deadline:
                raise RuntimeError("server did not announce its owned listener")
            time.sleep(0.05)
        base = bound.group(1) + "/"
        env["RBC_CDP_URL"] = base
        serve_ready(server, base)
        (logs / "startup.json").write_text(json.dumps({"ready_ms": round((time.monotonic() - started) * 1000)}))
        if suite.stem == "live_model_controls":
            # Start a private gateway before the UI scans for responsive providers.
            # Keep all runtime state in this fixture and use the installed model registry read-only.
            registry = Path(os.environ.get("RBC_TEST_LAMU_REGISTRY", Path.home() / ".local/share/lamu/models.yaml"))
            if not registry.is_file():
                raise RuntimeError("Set RBC_TEST_LAMU_REGISTRY to a registry containing KnightLM")
            private_registry = scratch / "models.yaml"
            shutil.copyfile(registry, private_registry)
            private = dict(
                env,
                XDG_DATA_HOME=str(scratch / "local"),
                XDG_CONFIG_HOME=str(scratch / "config"),
                XDG_CACHE_HOME=str(scratch / "cache"),
                XDG_STATE_HOME=str(scratch / "state"),
            )
            gateway = start(
                stack,
                [
                    runtime,
                    "serve",
                    "start",
                    "--set",
                    f"serve.url=http://127.0.0.1:{lamu_port}",
                    "--set",
                    f"paths.registry={private_registry}",
                    "--set",
                    "serve.preload_default=false",
                ],
                logs / "lamu.log",
                private,
            )
            deadline = time.monotonic() + 30
            while True:
                if gateway.poll() is not None or time.monotonic() >= deadline:
                    raise RuntimeError("private LAMU gateway failed to start")
                try:
                    with urlopen(f"http://127.0.0.1:{lamu_port}/v1/models", timeout=2) as response:
                        catalog = json.load(response)
                    if not any(m.get("id") == "knightlm-smolvlm-500m" for m in catalog["data"]):
                        raise RuntimeError("KnightLM missing from the private LAMU catalog")
                    break
                except OSError:
                    time.sleep(0.2)
            stack.callback(cleanup_live_model, gateway.pid, lamu_port, logs / "runtime-cleanup.json")
        receipt = {}
        for asset in expected_assets:
            with urlopen(base + ("" if asset == "index.html" else asset), timeout=5) as response:
                served = response.read()
            receipt[asset] = hashlib.sha256(served).hexdigest()
            if receipt[asset] != expected_assets[asset]:
                raise RuntimeError(f"served asset differs from run build: {asset}")
        (logs / "assets.json").write_text(json.dumps(receipt, indent=2) + "\n")
        if suite.stem == "mcp":
            seed = Request(
                base + "api/workspaces",
                data=b'{"title":"MCP scratch","kind":"analysis"}',
                headers={"Content-Type": "application/json"},
            )
            with urlopen(seed, timeout=10) as response:
                json.load(response)["id"]
            env["RBC_URL"] = base.rstrip("/")
            for transport in ("stdio", "http"):
                client = APP / f"tests/mcp/mcp_{transport}_client.js"
                if start(stack, ["node", client], logs / f"{transport}.log", env).wait(timeout=120):
                    raise RuntimeError(f"MCP {transport} client failed")
            print("PASS mcp: MCP_SUITE_PASS", flush=True)
            return
        if suite.stem in {"cdp_session", "cdp_workspace_restore"}:
            with sqlite3.connect(database) as db:
                db.execute("INSERT INTO legacy_sessions (client, payload, updated) VALUES ('check-legacy','{}',1)")
        if suite.stem == "cdp_leaderboard":
            env["RBC_CDP_SEEDED_LEADERBOARD"] = "1"
            with sqlite3.connect(database) as db:
                db.executemany(
                    "INSERT INTO ratings VALUES (?, ?, ?, 0.06, ?, 1, 1)",
                    [("llm:fixture:Quartz", 1701, 50, 8), ("llm:fixture:Zinc", 1550, 110, 4)],
                )
                db.executemany(
                    "INSERT INTO ai_turns (id, session_id, seq, role, model_json, tokens_in, tokens_out, created)"
                    " VALUES (?, 'leaderboard-fixture', ?, 'assistant', ?, ?, ?, 1)",
                    [("q1", 1, '{"model":"Quartz"}', 23, 7), ("q2", 2, '{"model":"Quartz"}', 17, 3)],
                )
                db.execute(
                    "INSERT INTO ai_matches (id, white_json, black_json, state_json, created)"
                    " VALUES ('leaderboard-fixture', ?, ?, ?, 1)",
                    (
                        '{"model":"Quartz"}',
                        '{"model":"Zinc"}',
                        json.dumps(
                            {
                                "moves": [
                                    {"color": "white", "attempts": 1},
                                    {"color": "black", "attempts": 1},
                                    {"color": "white", "attempts": 2},
                                ]
                            }
                        ),
                    ),
                )
        test = start(stack, ["node", suite], logs / "test.log", env)
        status = test.wait(
            timeout=240 if suite.stem in {"live_vision_editor", "live_model_controls", "live_online_accounts"} else 120
        )
        output = (logs / "test.log").read_text(errors="replace")
        markers = re.findall(r"\b[A-Z0-9_]+_(?:PASS|FAIL)\b", output)
        if status != 0 or not markers or not markers[-1].endswith("_PASS"):
            raise RuntimeError(f"exit {status}, marker {markers[-1] if markers else 'missing'}")
        print(f"PASS {suite.stem}: {markers[-1]}", flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--server", type=Path, required=True)
    parser.add_argument("--runtime", type=Path, help="test the packaged model runtime without source fallback")
    parser.add_argument("--static", type=Path, required=True)
    parser.add_argument("--evidence", type=Path, required=True, help="new evidence directory")
    parser.add_argument("suites", nargs="*", help="CDP filename stems, defaults to all")
    args = parser.parse_args()

    # Let ExitStack reap each owned group on timeout or termination.
    def terminate(signum, _frame):
        raise SystemExit(128 + signum)

    signal.signal(signal.SIGTERM, terminate)
    args.server = args.server.resolve()
    args.static = args.static.resolve()
    args.evidence = args.evidence.resolve()
    available = {p.stem: p for p in sorted(CDP.glob("cdp_*.js"))}
    available.update({p.stem: p for p in sorted(CDP.glob("live_*.js"))})
    available["mcp"] = Path("mcp")
    names = args.suites or [name for name in available if name.startswith("cdp_")]
    if len(names) != len(set(names)) or set(names) - available.keys():
        parser.error("choose unique cdp_* or live_* suite stems, or mcp")
    args.evidence.mkdir(parents=True)
    failures = 0
    with TemporaryDirectory(prefix="rbc-") as scratch:
        run = Path(scratch)
        if args.runtime:
            runtime = args.runtime.resolve()
            for entry in (
                "model/serve/server.py",
                "model/serve/fake_server.py",
                "model/serve/requirements.txt",
                "crates/contract/schemas/model_tools.json",
            ):
                if not (runtime / entry).is_file():
                    parser.error(f"missing packaged runtime resource: {entry}")
            args.runtime = run / "model-runtime"
            shutil.copytree(runtime, args.runtime)
        scripts = run / "cdp"
        shutil.copytree(CDP, scripts)
        if "cdp_play_ai" in names:
            subprocess.run(
                [os.environ.get("RBC_KNIGHTLM_PYTHON", "python3"), "-c", "import fastapi, uvicorn"],
                check=True,
                timeout=15,
            )
        static = run / "public"
        shutil.copytree(args.static, static)
        args.static = static
        server = run / "rbc-server"
        shutil.copy2(args.server, server)
        args.server = server
        with server.open("rb") as binary:
            server_sha256 = hashlib.file_digest(binary, "sha256").hexdigest()
        assets = {
            asset: hashlib.sha256((static / asset).read_bytes()).hexdigest()
            for asset in (
                ()
                if names == ["mcp"]
                else (*ASSETS, *(path.relative_to(static).as_posix() for path in (static / "styles").glob("*.css")))
            )
        }
        (args.evidence / "run.json").write_text(
            json.dumps(
                {
                    "server_sha256": server_sha256,
                    "runtime": {
                        str(p.relative_to(args.runtime)): hashlib.sha256(p.read_bytes()).hexdigest()
                        for p in sorted(args.runtime.rglob("*"))
                        if p.is_file()
                    }
                    if args.runtime
                    else None,
                    "assets": assets,
                    "resources": {
                        str(path.relative_to(static)): hashlib.sha256(path.read_bytes()).hexdigest()
                        for path in sorted(static.rglob("*"))
                        if path.is_file()
                    },
                    "suites": names,
                    "scripts": {
                        path.name: hashlib.sha256(path.read_bytes()).hexdigest()
                        for path in sorted(scripts.glob("*.js"))
                    },
                },
                indent=2,
            )
            + "\n"
        )
        # Chrome creates Unix sockets under its profile. Keep the per-suite
        # path short even when a CDP suite has a descriptive filename.
        for index, name in enumerate(names):
            fixture = run / str(index)
            fixture.mkdir()
            try:
                check_suite(scripts / available[name].name, args, fixture, assets)
            except (OSError, RuntimeError, subprocess.TimeoutExpired, sqlite3.Error) as error:
                failures += 1
                print(f"FAIL {name}: {error}; see {args.evidence / name}", flush=True)
    return bool(failures)


if __name__ == "__main__":
    raise SystemExit(main())
