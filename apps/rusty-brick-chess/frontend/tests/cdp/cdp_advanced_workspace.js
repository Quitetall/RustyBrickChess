// P1.5 / AN-04, AN-07. Two independent UCI traces and a real library tree.
const assert = require("node:assert/strict");
const { withBrowser, waitFor } = require("./browser");
const { writeFileSync, readFileSync, existsSync } = require("node:fs");
const { join } = require("node:path");

withBrowser(async ({ evaluate, view, open, click, setField, screenshot, command }) => {
  const paths = ["A", "B"].map(name => join(process.env.TMPDIR, "uci-" + name));
  for (const path of paths) {
    writeFileSync(path, `#!/usr/bin/env python3
import sys, time
with open(${JSON.stringify(path + ".log")},"a",buffering=1) as log:
    for line in sys.stdin:
        log.write(line)
        cmd = line.strip()
        if cmd=="uci": print("id name Fixture\\nuciok",flush=True)
        if cmd=="isready": print("readyok",flush=True)
        if cmd=="quit": break
        if cmd.startswith("position fen"): black = " b " in cmd
        if cmd.startswith("go ") and cmd!="go depth 23":
            time.sleep(.35)
            pv = ["c7c5 g1f3","e7e5 g1f3"] if black else ["d2d4 d7d5","e2e4 e7e5"]
            for i,moves in enumerate(pv):
                print("info depth 6 multipv",i+1,"score cp",25-i,"nodes 112 pv",moves,flush=True)
            print("bestmove",pv[0].split()[0],flush=True)
        if cmd=="stop": print("bestmove e2e4",flush=True)
`, {mode:0o700});
  }
  const trace = i => existsSync(paths[i]+".log") ? readFileSync(paths[i]+".log","utf8") : "";
  const api = (path,body) => evaluate(`fetch("/api/"+${JSON.stringify(path)},{
    method:"${body?"POST":"GET"}",headers:{"Content-Type":"application/json"},
    body:${JSON.stringify(JSON.stringify(body))}
  }).then(async r=>[r.status,await r.json()])`);
  await view("home");
  const engines = paths.map((path,i)=>({path,name:"Engine "+(i+1),options:{Threads:"1"}}));
  assert.equal(await evaluate(`fetch("/api/settings",{method:"PUT",headers:{"Content-Type":"application/json"},body:JSON.stringify(${JSON.stringify({engine_path:paths[0],engines,depth:6})})}).then(r=>r.status)`),200);
  const game = (await api("games",{pgn:'[White "Advanced"]\n[Black "Test"]\n[Result "*"]\n\n1. e4 {keep this} e5 2. Nf3 *'}))[1].imported[0];
  const record = async () => (await api("games/"+game))[1];
  const fen = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";
  const before = (await record()).movetext;
  const insert = (moves,position=fen) => api("games/"+game+"/tree/line",{parent:"",fen:position,moves});
  assert.equal((await insert(["d4","Qh5"]))[0],400);
  assert.equal((await insert(["d4"],fen.replace(" w "," b ")))[0],400);
  assert.equal((await record()).movetext,before);
  for(const limit of ["ms=0","nodes=100000001","unknown=9"]){
    assert.equal(await evaluate(`fetch("/api/analyze",{method:"POST",headers:{"Content-Type":"application/json","x-rbc-limit":"${limit}"},body:JSON.stringify({fen:"${fen}"})}).then(r=>r.status)`),400);
  }
  await command("Page.reload");
  await waitFor(()=>evaluate('performance.getEntriesByType("navigation")[0]?.type==="reload" && !!document.querySelector(".home")'),"reload");
  await open("workbench","database");
  await waitFor(()=>evaluate(`!!document.querySelector('[data-game-id="${game}"]')`),"game not found");
  await click(`[data-game-id="${game}"]`);
  await view("analysis");
  const board = () => evaluate('document.querySelector(".recorded-board .fen-line code")?.textContent');
  await waitFor(async()=>await board()===fen,"wrong starting position");
  await click('[data-analysis-view="detailed"]');
  const a = '[data-engine="A"] ', b = '[data-engine="B"] ';
  const field = (root,name,v) => setField(root+".lab-"+name,String(v),"change");
  const lines = root => evaluate(`document.querySelectorAll('${root}.lab-line').length`);
  await field(a,"count",2);
  await click(".lab-compare");
  await field(b,"engine",paths[1]);
  await field(b,"unit","nodes");
  await field(b,"value",1000);
  await field(b,"count",1);
  await click(a+".lab-follow");
  await click(b+".lab-follow");
  await waitFor(async()=>await lines(a)===2 && await lines(b)===1,"concurrent results");
  assert.match(trace(0),/MultiPV value 2[\s\S]*go depth 6/);
  assert.match(trace(1),/MultiPV value 1[\s\S]*go nodes 1000/);
  assert.match(await evaluate(`document.querySelector('${b}.lab-meta').textContent`),/Depth 6/);
  await click(b+".lab-pin");
  await screenshot("comparison");
  await click('.recorded-board button[title="Next"]');
  await waitFor(async()=>trace(0).includes(" b ") && await lines(a)===2,"board did not follow");
  assert.ok(!trace(1).includes(" b "));
  assert.ok(await evaluate(`document.querySelector('${b}.lab-insert').disabled`));
  await click(a+".lab-follow");
  await field(a,"unit","ms");
  await field(a,"value",1000);
  await click(a+".lab-follow");
  await waitFor(async()=>trace(0).includes("go movetime 1000") && await lines(a)===2,"time budget");
  await click(a+".lab-follow");
  await click(a+".lab-insert");
  await waitFor(async()=> (await record()).movetext.includes("c5"),"line not inserted");
  const edited = await record();
  assert.equal(edited.moves,"e4 e5 Nf3");
  assert.match(edited.movetext,/keep this/);
  assert.match(edited.movetext,/c5[\s\S]*Nf3/);
  await waitFor(async()=> (await board())?.includes("/2p5/"),"branch not selected");
  await click(".lab-compare");
  await field(a,"unit","depth");
  await field(a,"value",23);
  await click(a+".lab-run");
  await waitFor(()=>trace(0).includes("go depth 23"),"long search did not start");
  await click(a+".lab-stop");
  await waitFor(()=>trace(0).includes("stop\nquit"),"stop did not cancel UCI");
  await click('[data-analysis-view="simple"]');
  assert.ok(await evaluate('!document.querySelector(".engine-lab").offsetWidth'));
  console.log("RBC_ADVANCED_WORKSPACE_PASS");
}).catch(error=>{console.error(error);process.exitCode=1;});
