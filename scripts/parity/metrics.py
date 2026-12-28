"""Summarize raw browser measurements without conflating them with release approval."""

import json
import statistics
import sys
from pathlib import Path


def read(folder, suite, key):
    log = folder / ("cdp_" + suite) / "test.log"
    lines = log.read_text().splitlines()
    if not lines[-1].endswith("_PASS"):
        raise ValueError(f"scenario incomplete: {log}")
    return json.loads(next(line for line in lines if line.startswith(key + " ")).split(" ", 1)[1])


def timing(values):
    return {"median": statistics.median(values), "max": max(values), "count": len(values)}


def report(folder):
    nav = read(folder, "shell_tabs", "navigation")
    tabs = read(folder, "shell_tabs", "workspaces")
    scroll = read(folder, "library_paging", "scroll")
    samples = tabs["samples"]
    return {
        "warm_reload_ms": nav["warm"],
        "transition_ms": timing(nav["transitions"]),
        "workspace_switch_ms": timing(tabs["switchTimes"]),
        "workspace_cycles": len(samples) * 4,
        "retained_samples": {
            key: [sample[key] for sample in samples] for key in ("nodes", "jsEventListeners", "usedSize", "wasmBytes")
        },
        "idle_renderer_task_ms_over_1500": tabs["idleTaskMs"],
        "idle_engine_jobs": tabs["jobs"],
        "scroll_frame_ms": timing(scroll["frames"]),
        "scroll_fps": 1000 / statistics.mean(scroll["frames"]),
        "board_keyboard_dispatch_ms": read(folder, "keyboard_access", "board_keyboard_dispatch_ms"),
        "train_ready_ms": read(folder, "repetition", "train_ready_ms"),
    }


if __name__ == "__main__":
    root = Path(sys.argv[1])
    data = {lane: report(root / lane) for lane in ["offline", "acceptance/run-1"]}
    (root / "performance.json").write_text(json.dumps(data, indent=2) + "\n")
