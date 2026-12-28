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
  for(const width of [390,900,1440]){
    await command("Emulation.setDeviceMetricsOverride",{width,height:800,deviceScaleFactor:1,mobile:false});
    await evaluate('document.querySelector(".uci-profiles").scrollIntoView()');
    assert.ok(await evaluate('[...document.querySelectorAll(".uci-profiles button,.profile-form input")].every(el=>{const r=el.getBoundingClientRect();return r.width>0 && r.left>=0 && r.right<=innerWidth+1})'),"profile controls clipped at "+width);
    await screenshot("profiles-"+width);
  }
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
  await click('[data-pane-tab="tools"]');
  await clickText(".detailed-analysis button","Engine console");
  await setField(".engine-dock select","profile:"+deep.id,"change");
  const logStart=trace().length;
  await clickText(".engine-dock button","Start");
  await waitFor(()=>trace().slice(logStart).includes("setoption name Hash value 24"),"profile options not applied in console");
  await clickText(".engine-dock button","Stop");
  await click(".dock-close");
  await open("train","practice");await clickText(".practice button.mode","Sparring");
  await choose(quick.id);await setField(".practice-row select","black","change");
  await clickText(".practice-row button","Start");
  await waitFor(()=>evaluate('document.querySelector(".practice .engine-body .best")?.textContent.includes("Your move")'),"sparring did not move");
  assert.match(trace(),/setoption name Hash value 16/);
  assert.match(trace(),/go depth 3/);
  const {openSetup,chooseWatch,start,game}=playHelpers(ctx);
  await openSetup();
  await click("[data-opponent=engine]");
  await choose(deep.id,".play-setup ");
  await click('.play-color [data-choice="black"]');
  await click('.play-time [data-choice="none"]');
  const normal=await start();
  await waitFor(async()=> (await game(normal)).moves.length===1,"engine preset did not play");
  assert.equal((await game(normal)).white.engine,"profile:"+deep.id);
  await openSetup();await chooseWatch("engine:profile:"+quick.id,"engine:profile:"+deep.id);
  const match=await start();
  await waitFor(()=>evaluate('!!document.querySelector(".match-step-5")'),"engine seats missing");
  await click(".match-step-5");
  await waitFor(async()=> (await game(match)).moves.length===5,"custom profile match failed");
  assert.equal((await game(match)).white.engine,"profile:"+quick.id);
  await open("workbench","engines");
  await click(".engine-match");await view("practice");
  const matchSetup=".practice .practice-row";
  await setField(matchSetup+" select:nth-child(1)","2","change");
  await setField(matchSetup+" select:nth-child(2)","1","change");
  await setField(matchSetup+" input[type=number]","4");
  await setField(matchSetup+" input[type=text]","7k/6pp/5KQ1/8/8/8/8/8 w - - 0 1");
  const matchStart=trace().length;
  await clickText(matchSetup+" button","Start");
  await waitFor(()=>evaluate('document.querySelector(".practice-stats")?.textContent.includes("checkmate")'),"profile engine match did not end");
  assert.match(trace().slice(matchStart),/setoption name Hash value 24/);
  assert.match(trace().slice(matchStart),/go depth 4/);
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
  await evaluate("window.profileReload=true");
  await command("Page.reload");
  await waitFor(()=>evaluate('!window.profileReload && !!document.querySelector(".engine-row")'),"registry did not reload");
  await waitFor(async()=> (await row()).profiles?.[0]?.id===deep.id,"surviving profile missing");
  assert.equal((await row()).options.Threads,"1");
  const defaults=".engine-defaults select";
  await waitFor(()=>evaluate('document.querySelectorAll(".engine-defaults select").length===3'),"missing independent defaults");
  await setField(defaults,"profile:"+deep.id,"change");
  await waitFor(()=>evaluate('localStorage.getItem("rbc.engine.play")') .then(key=>key==="profile:"+deep.id),"Play default not saved");
  await evaluate("window.profileReload=true");
  await command("Page.reload");
  await waitFor(()=>evaluate('!window.profileReload && !!document.querySelector(".engine-row")'),"reload defaults");
  assert.deepEqual(await evaluate('[...document.querySelectorAll(".engine-defaults select")].map(s=>s.value)'),["profile:"+deep.id,"",""]);
  console.log("RBC_ENGINE_PROFILES_PASS");
}).catch(err=>{console.error(err);process.exitCode=1});
