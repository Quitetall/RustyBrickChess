// RBCUI-TRAIN-01, AN-06 and SHELL-02. Review with real Stockfish, then
// practise from saved evaluations, including after a database switch.
const { withBrowser, waitFor } = require("./browser");
const assert = require("node:assert/strict");

withBrowser(async ({evaluate,command,view,open,click,clickSquare,setField,screenshot})=>{
  const api=(path,body)=>evaluate(`(async()=>{
    const r=await fetch("/api/"+${JSON.stringify(path)},${body ? JSON.stringify({method:"POST",headers:{"content-type":"application/json"},body:JSON.stringify(body)}) : "{}"});
    if(!r.ok)throw Error(r.status+" "+await r.text());
    return r.json();
  })()`);
  const mistakes=async()=> (await api("you")).mistakes;
  const review=async opponent=>{
    const pgn=`[White "You"]\n[Black "${opponent}"]\n[Result "0-1"]\n\n1. f3 e5 2. g4 Qh4# 0-1`;
    const id=(await api("games",{pgn})).imported[0];
    await api("games/"+id+"/report?depth=8");
    return id;
  };
  const reload=async()=>{
    await evaluate("window.oldExercisePage=true");
    await command("Page.reload");
    await waitFor(()=>evaluate('!window.oldExercisePage && document.querySelector("main")?.dataset.view'),"reload");
  };
  const state=()=>evaluate('document.querySelector(".mine-now")?.dataset.state');
  const ready=async()=>waitFor(async()=>await state()==="waiting","exercise missing");
  const play=async uci=>{
    for(const sq of [uci.slice(0,2),uci.slice(2,4)])await clickSquare(".puzzle-board:not([hidden])",sq);
  };
  await view("home");
  const engine=require("node:child_process").execFileSync("which",["stockfish"],{encoding:"utf8"}).trim();
  assert.ok(await evaluate(`fetch("/api/settings",{method:"PUT",headers:{"content-type":"application/json"},body:JSON.stringify({engine_path:${JSON.stringify(engine)}})}).then(r=>r.ok)`));
  const original=(await api("databases")).find(d=>d.current).name;
  const first=await review("Alex");
  await api("games/"+first+"/report?depth=8");
  let cards=await mistakes();
  assert.equal(cards.length,1);
  assert.equal(cards[0].exercise.occurrences,1);
  assert.equal(cards[0].exercise.depth,8);
  assert.equal(cards[0].exercise.solved,false);
  assert.equal(cards[0].played,"g4");
  const best=cards[0].best;
  await reload();
  await open("train","puzzles");
  await ready();
  await setField(".drill-query","Missing");
  await waitFor(()=>evaluate('!!document.querySelector("[data-pane=mine] .puzzle-empty")'),"opponent filter");
  await setField(".drill-query","alex");
  await ready();
  await setField(".drill-filter","opening","change");
  await ready();
  assert.ok(!await evaluate('!!document.querySelector(".drill-feedback")'));
  await screenshot("position");
  await click('[data-mine="show"]');
  await waitFor(async()=> (await mistakes())[0].exercise.attempts===1,"reveal not saved");
  assert.equal((await mistakes())[0].exercise.solved,false);
  await click('[data-mine="retry"]');
  await ready();
  await play("g2g4");
  await waitFor(async()=> (await mistakes())[0].exercise.attempts===2,"miss not saved");
  await waitFor(()=>evaluate('!!document.querySelector(\'.puzzle-board:not([hidden]) [data-square="g2"] svg\')'),"wrong move remained");
  await play(best);
  await waitFor(async()=> (await mistakes())[0].exercise.solved,"solve not saved");
  assert.equal((await mistakes())[0].exercise.attempts,3);
  assert.match(await evaluate('document.querySelector(".drill-feedback").textContent'),/Depth 8/);
  await screenshot("solution");
  await evaluate('localStorage.removeItem("rbc.home.solved")');
  await reload();
  await open("train","puzzles");
  await click('[data-puzzle-tab="mine"]');
  await waitFor(()=>evaluate('!!document.querySelector(".drill-filters:not([hidden])")'),"solved list not available");
  await setField(".drill-filter","solved","change");
  await ready();
  assert.match(await evaluate('document.querySelector(".drill-context").textContent'),/Previous attempts · 3/);
  await api("databases",{name:"Separate"});
  assert.equal(await review("Alex"),first);
  assert.equal((await mistakes())[0].exercise.solved,false);
  await api("databases/switch",{name:original});
  assert.equal((await mistakes())[0].exercise.solved,true);
  console.log("RBC_MISTAKE_EXTRACTION_PASS");
}).catch(error=>{console.error(error);process.exitCode=1;});
