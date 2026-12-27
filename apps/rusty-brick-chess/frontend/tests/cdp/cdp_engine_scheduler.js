// P1.3 / CFG-01, AN-04, PLAY-09. No network provider or model required.
const assert = require("node:assert/strict");
const { withBrowser, waitFor } = require("./browser");
const { writeFileSync, readFileSync } = require("node:fs");
const { execFileSync } = require("node:child_process");
const { join } = require("node:path");

withBrowser(async ({ clickSquare, evaluate, view, open, click, clickText, setField, screenshot, command }) => {
  const path = join(process.env.TMPDIR, "scheduled-engine");
  const real = execFileSync("which", ["stockfish"], { encoding: "utf8" }).trim();
  writeFileSync(path, `#!/usr/bin/env python3
import sys
with open(${JSON.stringify(path+".log")}, "a", buffering=1) as log:
    for line in sys.stdin:
        log.write(line)
        cmd = line.strip()
        if cmd == "uci": print("id name Waiting\\nuciok", flush=True)
        if cmd == "isready": print("readyok", flush=True)
        if cmd == "stop": print("bestmove e2e4", flush=True)
        if cmd == "quit": break
`, { mode: 0o700 });
  const trace = () => readFileSync(path + ".log", "utf8");
  const goCount = () => (trace().match(/^go /gm) || []).length;
  const api = (url, method = "GET", body) => evaluate(`fetch("/api/"+${JSON.stringify(url)}, {
    method:"${method}", headers:{"content-type":"application/json"},
    body:${JSON.stringify(JSON.stringify(body))}
  }).then(async r=>[r.status,await r.json()])`);
  const snapshot = async () => (await api("engines/scheduler"))[1];
  const jobs = async () => (await snapshot()).jobs;
  const stop = id => api("engines/jobs/" + id + "/cancel", "POST");
  const idle = () => waitFor(async () => !(await jobs()).length, "engine reservation leaked");
  const fen = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";
  const start = async (play = false) => {
    const length = (await jobs()).length;
    await evaluate(`(window.searches ??= []).push(fetch("/api/analyze", {
      method:"POST",headers:{"content-type":"application/json","x-rbc-engine":"${play ? "play" : "analysis"}"},
      body:JSON.stringify({fen:"${fen}", depth:3})
    }).then(r=>r.json()))`);
    await waitFor(async () => (await jobs()).length === length + 1, "missing job");
    return (await jobs()).at(-1).id;
  };
  await view("home");
  const limits = { jobs: 2, threads: 3, hash_mb: 32 };
  for (const patch of [{ jobs: 0 }, { threads: 257 }, { hash_mb: 15 }]) {
    assert.equal((await api("engines/scheduler","PUT",{ ...limits, ...patch }))[0], 400);
  }
  const engines = [
    { name: "Waiting", path, options: { Threads: "2", Hash: "16" } },
    { name: "Oversized", path: real, options: { Threads: "1", Hash: "64" } }
  ];
  assert.equal((await api("settings", "PUT", { engine_path: path, engines, depth: 3 }))[0], 200);
  await command("Page.reload");
  await waitFor(() => evaluate('performance.getEntriesByType("navigation")[0]?.type==="reload" && !!document.querySelector(".home")'), "reload failed");
  await open("workbench","engines");
  await click(".engine-budget summary");
  await waitFor(() => evaluate('!!document.querySelector(".budget-controls input")?.value'), "budget not loaded");
  let n = 0;
  for (const value of Object.values(limits)) {
    await setField(`.budget-controls label:nth-child(${++n}) input`, String(value));
  }
  await click(".budget-controls button");
  await waitFor(async () => (await snapshot()).limits.threads === 3, "limits not saved");
  assert.deepEqual((await snapshot()).limits, limits);
  const oversized = await api("analyze", "POST", { fen, engines: { named: real }, depth: 1 });
  assert.match(oversized[1].engines[0].error, /64 MB/);
  await idle();

  const first = await start();
  const waiting = await start();
  const removed = await start();
  const live = await start(true);
  assert.deepEqual((await jobs()).map(j => [j.running,j.threads,j.hash_mb]), [[true,2,16],[false,2,16],[false,2,16],[false,2,16]]);
  assert.equal((await api("engines/scheduler","PUT",limits))[0],409);
  await waitFor(() => evaluate('document.querySelectorAll(".engine-job").length===4'), "live list missing");
  await screenshot("scheduled");
  assert.equal(goCount(), 1);
  await click(`[data-job="${removed}"] button`);
  await waitFor(async () => (await jobs()).length === 3, "queued stop failed");
  await stop(first);
  await waitFor(async () => (await jobs()).some(j => j.id === live && j.running) && goCount()===2, "play did not get priority");
  assert.match(trace(), /stop\nquit/);
  await stop(live);
  await waitFor(() => goCount() === 3, "waiting job did not start");
  await stop(waiting);
  await idle();
  assert.equal(goCount(), 3);
  for (const reply of await evaluate("Promise.all(window.searches)")) {
    assert.match(reply.engines[0].error,/cancelled/i);
    assert.deepEqual(reply.engines[0].lines, []);
  }
  assert.match(trace(), /setoption name Threads value 2/);
  assert.match(trace(), /setoption name Hash value 16/);

  // Isolate hash pressure, then the job-count ceiling.
  for (const budget of [{ jobs: 2, threads: 4, hash_mb: 16 },{ jobs: 1, threads: 4, hash_mb: 32 }]) {
    assert.equal((await api("engines/scheduler","PUT",budget))[0],200);
    const a = await start(), b = await start();
    assert.deepEqual((await jobs()).map(j => j.running), [true,false]);
    await stop(b); await stop(a); await idle();
  }
  assert.equal((await api("engines/scheduler","PUT",{jobs:2,threads:4,hash_mb:32}))[0],200);
  const a = await start(), b = await start();
  await waitFor(async () => (await jobs()).filter(j => j.running).length===2, "parallel jobs did not run");
  await stop(a); await stop(b); await idle();
  await open("workbench","analysis");
  await click('[data-analysis-view="detailed"]');
  await waitFor(() => evaluate('document.querySelector(".fen-line code")?.textContent.includes(" w ")'), "board not initialized");
  const lines = async () => {
    const before = goCount();
    await clickText(".detailed-analysis button", "Lines");
    await waitFor(() => goCount() > before, "analysis did not start", 8000);
  };
  await lines();
  await clickSquare(".recorded-board", "e2");
  await clickSquare(".recorded-board", "e4");
  await waitFor(() => evaluate('document.querySelector(".recorded-board .fen-line code")?.textContent.includes(" b ")'), "move failed");
  await idle();
  assert.match(trace(), /stop\nquit\n$/);
  await lines();
  await click(".detailed-analysis .stop-search");
  await idle();
  assert.match(trace(), /stop\nquit\n$/);
  assert.equal((await api("settings","PUT",{engine_path:real,engines:[{name:"Stockfish",path:real,options:{}}]}))[0],200);
  const resumed = (await api("analyze","POST",{fen,depth:3}))[1];
  assert.ok(resumed.engines[0].lines.length);
  await idle();
  console.log("RBC_ENGINE_SCHEDULER_PASS");
}).catch(error => { console.error(error); process.exitCode=1; });
