// P1.4 / AN-04, CFG-01. UCI process trace, board controls and persistent queue.
const assert = require("node:assert/strict");
const { withBrowser, waitFor } = require("./browser");
const { writeFileSync, readFileSync, appendFileSync } = require("node:fs");
const { join } = require("node:path");

withBrowser(async ({ evaluate, view, open, click, clickText, command, screenshot }) => {
  const path = join(process.env.TMPDIR, "cache-uci");
  writeFileSync(path, `#!/usr/bin/env python3
import sys, time
with open(${JSON.stringify(path + ".log")}, "a", buffering=1) as log:
    for line in sys.stdin:
        log.write(line)
        cmd = line.strip()
        if cmd == "uci": print("id name Recorder\\nuciok", flush=True)
        if cmd == "isready": print("readyok", flush=True)
        if cmd == "quit": break
        if cmd.startswith("go depth ") and not cmd.endswith(" 9"):
            time.sleep(.25)
            print("info depth 4 multipv 1 score cp 25 pv e2e4 e7e5", flush=True)
            print("bestmove e2e4", flush=True)
        if cmd == "stop": print("bestmove e2e4", flush=True)
`, { mode: 0o700 });
  const count = () => (readFileSync(path + ".log", "utf8").match(/^go /gm) || []).length;
  const api = (url, method = "GET", body, play = false) => evaluate(`fetch("/api/"+${JSON.stringify(url)},{
    method:"${method}",headers:{"content-type":"application/json","x-rbc-engine":"${play ? "play" : "analysis"}"},
    body:${JSON.stringify(JSON.stringify(body))}
  }).then(async r=>{if(!r.ok) throw Error(await r.text());return r.json()})`);
  const fen = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";
  const body = { fen, depth: 4, lines: 1 };
  const analyze = async (options = {}, play = false) =>
    (await api("analyze", "POST", { ...body, ...options }, play)).engines[0].lines[0];
  const queue = () => api("analysis-queue");
  const setup = hash => api("settings", "PUT", { engine_path: path, depth: 4,
    engines:[{ name: "Recorder", path, options: { Threads: "1", Hash: String(hash) } }] });
  await view("home");
  await setup(16);
  const first = await analyze();
  assert.equal(first.source.cached, false);
  assert.equal(first.source.binary.length, 64);
  assert.ok(first.source.options.includes("setoption name Hash value 16"));
  assert.equal((await analyze()).source.cached, true);
  assert.equal(count(), 1);
  assert.equal((await analyze({}, true)).source, undefined);
  assert.equal(count(), 2);
  assert.equal((await analyze({ depth: 5 })).source.cached, false);
  assert.equal((await analyze({ lines: 2 })).source.cached, false);
  assert.equal((await analyze({ fen: fen.replace("0 1","1 2") })).source.cached, false);
  await setup(32);
  assert.equal((await analyze()).source.cached, false);
  appendFileSync(path, "\n# new version\n");
  assert.notEqual((await analyze()).source.binary, first.source.binary);
  assert.equal(count(), 7);
  await command("Page.reload");
  await waitFor(() => evaluate('performance.getEntriesByType("navigation")[0]?.type==="reload" && !!document.querySelector(".home")'), "reload failed");
  await open("workbench", "analysis");
  await click('[data-analysis-view="detailed"]');
  await clickText(".detailed-analysis button","Analyze");
  const source = () => evaluate('document.querySelector(".eval-card .analysis-source summary")?.textContent');
  await waitFor(async () => (await source()) === "Cached analysis", "missing provenance");
  await click(".queue-fresh");
  await waitFor(async () => (await source()) === "Fresh analysis", "refresh did not recompute");
  assert.equal(count(), 8);
  await click(".queue-add");
  await waitFor(async () => (await queue()).items.length === 1, "submission missing");
  await open("workbench","engines");
  await click(".queue-toggle");
  await waitFor(() => evaluate('!!document.querySelector(".queued-position[data-state=done] .queued-line")'), "job did not finish after navigating");
  assert.equal(count(), 9);
  await screenshot("queue");
  const slow = { ...body, depth: 9 };
  const id = await api("analysis-queue", "POST", slow);
  assert.equal(await api("analysis-queue", "POST", slow), id);
  await waitFor(() => count() === 10, "duplicate submission launched extra engines");
  await waitFor(() => evaluate('!!document.querySelector(".queue-stop")'), "pending job missing");
  await click(".queue-stop");
  await waitFor(async () => (await queue()).items[0].status === "cancelled" && !(await api("engines/scheduler")).jobs.length, "cancel leaked a search");
  assert.deepEqual((await queue()).items[0].results, []);
  await waitFor(() => evaluate('!!document.querySelector("[data-state=cancelled] .queue-remove")'), "cancelled item missing");
  await click("[data-state=cancelled] .queue-remove");
  await waitFor(async () => (await queue()).items.length === 1, "remove failed");
  await click(".clear-cache");
  assert.ok((await queue()).entries > 0);
  await click(".clear-cache");
  await waitFor(async () => (await queue()).entries === 0, "cache did not clear");
  assert.equal((await queue()).items[0].results[0].best_move,"e2e4");
  await click(".queue-open");
  await view("analysis");
  await waitFor(() => evaluate('document.querySelector(".recorded-board .fen-line code")?.textContent') .then(v => v === fen), "wrong queued position");
  console.log("RBC_ANALYSIS_CACHE_PASS");
}).catch(error => { console.error(error); process.exitCode = 1; });
