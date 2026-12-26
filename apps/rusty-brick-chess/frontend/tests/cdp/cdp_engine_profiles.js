// P1.2 / CFG-01, AN-04, PLAY-09–10, TRAIN-05. A recording proxy for real Stockfish.
const assert=require("node:assert/strict");
const {withBrowser,waitFor}=require("./browser");
const {playHelpers}=require("./play");
const {writeFileSync,readFileSync}=require("node:fs");
const {join}=require("node:path");
const {execFileSync}=require("node:child_process");
withBrowser(async ctx=>{
  const {evaluate,view,open,click,setField,clickText,screenshot,command}=ctx;
  const path=join(process.env.TMPDIR,"profile-engine");
  const stockfish=process.env.STOCKFISH_PATH||execFileSync("which",["stockfish"],{encoding:"utf8"}).trim();
  writeFileSync(path,`#!/usr/bin/env python3
import subprocess,sys
with open(${JSON.stringify(path+".log")},"ab",buffering=0) as log:
    with subprocess.Popen([${JSON.stringify(stockfish)}],stdin=subprocess.PIPE) as child:
        for line in sys.stdin.buffer:
            log.write(line)
            child.stdin.write(line)
            child.stdin.flush()
            if line.strip()==b"quit":break
        child.stdin.close()
`,{mode:0o700});
  const trace=()=>readFileSync(path+".log","utf8");
  const api=path=>evaluate(`fetch("/api/"+${JSON.stringify(path)}).then(r=>r.json())`);
  const config=()=>api("settings");
  const row=async()=> (await config()).engines[0];
  const save=body=>evaluate(`fetch("/api/settings",{method:"PUT",headers:{"Content-Type":"application/json"},body:JSON.stringify(${JSON.stringify(body)})}).then(r=>r.status)`);
  await view("home");
  assert.equal(await save({engines:[{name:"Stockfish",path,options:{Threads:"1"}}],engine_path:path,depth:3}),200);
  await command("Page.reload");
  await waitFor(()=>evaluate('performance.getEntriesByType("navigation")[0]?.type==="reload" && !!document.querySelector(".home")'),"reload failed");
  const manage=async()=>{
    await open("workbench","engines");
    await waitFor(()=>evaluate('!!document.querySelector(".engine-row")'),"registry missing");
    await clickText(".engine-row button","Configure");
  };
  await manage();
  const field=(name,value)=>setField('[data-profile-option="'+name+'"]',value);
  await click(".profile-save");
  assert.ok(await evaluate('!!document.querySelector(".profile-error").textContent'),"empty name accepted");
  await setField(".profile-name","Quick");
  await field("Hash","16");
  await field("MultiPV","2");
  await setField(".profile-depth","3","change");
  await click(".profile-save");
  await waitFor(async()=> (await row()).profiles?.length===1,"profile not saved");
  const quick=(await row()).profiles[0];
  await click(".profile-copy");
  await setField(".profile-name","quick");
  await click(".profile-save");
  assert.match(await evaluate('document.querySelector(".profile-error").textContent'),/already/);
  await setField(".profile-name","Deep");
  await field("Hash","24");
  await setField(".profile-depth","5","change");
  await click(".profile-save");
  await waitFor(async()=> (await row()).profiles?.length===2,"duplicate failed");
  const deep=(await row()).profiles[1];
  assert.notEqual(deep.id,quick.id);
  assert.equal(quick.options.Hash,"16");
  assert.equal(deep.options.Hash,"24");
  await click(".profile-edit");
  await setField(".profile-name","Blitz");
  await click(".profile-save");
  await waitFor(async()=> (await row()).profiles[0].name==="Blitz","rename failed");
  assert.equal((await row()).profiles[0].id,quick.id);
  await click(".profile-use");
  await waitFor(async()=> (await row()).active_profile===quick.id,"activation missing");
  const stored=await row();
  const malformed=structuredClone(stored);
  malformed.profiles[0].options.Threads="0";
  assert.equal(await save({engines:[malformed]}),400);
  assert.deepEqual(await row(),stored);
  await evaluate('document.querySelector(".uci-profiles").scrollIntoView()');
  await screenshot("profiles");
  await clickText(".engine-dialog button","Close");
  await open("workbench","analysis");
  await click('[data-analysis-view="detailed"]');
  const choose=async(key,root="")=>setField(root+".profile-picker select","profile:"+key,"change");
  await choose(deep.id);
  await clickText(".detailed-analysis button","Lines");
  await waitFor(()=>evaluate('document.querySelectorAll(".lines .preview-engine-line").length===2'),"expected two PVs");
  assert.match(trace(),/setoption name Hash value 24/);
  assert.match(trace(),/go depth 5/);
  await screenshot("analysis");
  await open("train","practice");await clickText(".practice button.mode","Sparring");
  await choose(quick.id);await setField(".practice-row select","black","change");
  await clickText(".practice-row button","Start");
  await waitFor(()=>evaluate('document.querySelector(".practice .engine-body .best")?.textContent.includes("Your move")'),"sparring did not move");
  assert.match(trace(),/setoption name Hash value 16/);
  assert.match(trace(),/go depth 3/);
  const {openSetup,chooseWatch,start,game}=playHelpers(ctx);
  await openSetup();await chooseWatch("engine:profile:"+quick.id,"engine:profile:"+deep.id);
  const match=await start();
  await waitFor(()=>evaluate('!!document.querySelector(".match-step-5")'),"engine seats missing");
  await click(".match-step-5");
  await waitFor(async()=> (await game(match)).moves.length===5,"custom profile match failed");
  assert.equal((await game(match)).white.engine,"profile:"+quick.id);
  await open("workbench","tournaments");
  await setField(".tournament-name","Offline profiles");
  for(const profile of [quick,deep])await click('.tournament-seat[value="uci|profile:'+profile.id+'"]');
  await click(".tournament-create");
  await waitFor(()=>evaluate('!!document.querySelector(".tournament-step:not([disabled])")'),"event missing");
  const step=async()=>{
    const before=await evaluate('document.querySelector(".tournament-log").textContent');
    await click(".tournament-step");
    await waitFor(()=>evaluate(`document.querySelector(".tournament-log").textContent!==${JSON.stringify(before)} && !document.querySelector(".tournament-step").disabled`),"Step did not finish");
  };
  await step();
  const event=(await api("ai/matches")).find(m=>m.id.startsWith("tour-"));
  assert.ok(event,"Step did not create a game");
  await step();await step();
  assert.equal((await game(event.id)).moves.length,2);
  assert.equal((await game(event.id)).white.kind,"engine");
  await screenshot("tournament");
  await manage();
  await click(".profile-delete");
  await waitFor(async()=> (await row()).profiles?.length===1 && !(await row()).active_profile,"dangling default");
  await command("Page.reload");
  await waitFor(async()=> (await row()).profiles?.[0]?.id===deep.id,"surviving profile missing");
  assert.equal((await row()).options.Threads,"1");
  console.log("RBC_ENGINE_PROFILES_PASS");
}).catch(err=>{console.error(err);process.exitCode=1});
