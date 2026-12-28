// RBCUI-TRAIN-01/03, AN-06 and LIB-07. Advance dates in the isolated test
// library only. Real review, board answers, Study and Recall use the UI.
const assert = require("node:assert/strict");
const {execFileSync} = require("node:child_process");
const {resolve,dirname} = require("node:path");
const {withBrowser,waitFor}=require("./browser");

withBrowser(async({evaluate,command,destination,view,click,clickSquare,screenshot,watchFetch,fetched})=>{
  assert.ok(process.env.RBC_DB && process.env.TMPDIR);
  assert.equal(dirname(resolve(process.env.RBC_DB)),resolve(process.env.TMPDIR));
  const api=(path,body,method="POST")=>evaluate(`(async()=>{
    const r=await fetch("/api/"+${JSON.stringify(path)},${body?JSON.stringify({method,headers:{"content-type":"application/json"},body:JSON.stringify(body)}):"{}"});
    if(!r.ok)throw Error(r.status+" "+await r.text());
    return r.json();
  })()`);
  const dashboardRoute = "GET /api/training/dashboard";
  await view("home");
  await watchFetch(dashboardRoute);
  const start = performance.now();
  await destination("train");
  await waitFor(()=>evaluate('!!document.querySelector(".train-copy h2")'),"dashboard did not render");
  assert.equal((await fetched(dashboardRoute)).length,1,"one dashboard request per entry");
  console.log("train_ready_ms",Math.round(performance.now()-start));
  for(const width of [1180,768,390]){
    await command("Emulation.setDeviceMetricsOverride",{width,height:780,deviceScaleFactor:1,mobile:false});
    assert.ok(await evaluate('document.documentElement.scrollWidth<=innerWidth'),"page overflow "+width);
    assert.equal(await evaluate('document.querySelectorAll(".train-tile [data-train-link]").length'),4);
    await screenshot("train-"+width);
  }
  await command("Emulation.clearDeviceMetricsOverride");
  await evaluate('document.querySelector(".train-copy button").focus()');
  await command("Input.dispatchKeyEvent",{type:"keyDown",key:"Tab",code:"Tab",windowsVirtualKeyCode:9});
  await command("Input.dispatchKeyEvent",{type:"keyUp",key:"Tab",code:"Tab",windowsVirtualKeyCode:9});
  assert.ok(await evaluate('document.activeElement.matches("button:focus-visible, summary:focus-visible, a:focus-visible, input:focus-visible")'),"Train keyboard focus lost");
  await destination("home");
  await view("home");
  // Compare the endpoints only after the pending write has committed.
  // Otherwise it may land between the two reads and make both answers valid.
  const queue=async()=>{
    const due=await api("training/due");
    const dashboard=await api("training/dashboard?rating=1500");
    assert.equal(dashboard.failed,false);
    assert.deepEqual(dashboard.queue,due,"Train and the standalone queue disagree");
    return due;
  };
  const hub=async n=>{
    await destination("train");
    await view("train");
    await waitFor(()=>evaluate(`document.querySelector(".review-schedule")?.dataset.due==="${n}"`),"wrong due count "+n);
  };
  const move=async(scope,uci)=>{
    for(const sq of [uci.slice(0,2),uci.slice(2,4)])await clickSquare(scope,sq);
  };
  const ready=selector=>waitFor(()=>evaluate(`!!document.querySelector(${JSON.stringify(selector)})`),selector);
  const launch=async(kind,page)=>{
    await click('[data-review-kind="'+kind+'"]');
    await view(page);
  };
  const board=".puzzle-board:not([hidden])";
  await view("home");
  assert.equal((await queue()).scheduled,0);
  const engine=execFileSync("which",["stockfish"],{encoding:"utf8"}).trim();
  await api("settings",{engine_path:engine},"PUT");
  const game=(await api("games",{pgn:'[White "You"]\n[Black "Alex"]\n[Result "0-1"]\n\n1. f3 e5 2. g4 Qh4# 0-1'})).imported[0];
  await api("games/"+game+"/report?depth=8");
  const card=(await api("you")).mistakes[0];
  await evaluate(`(async()=>{
    const db=(await fetch("/api/databases").then(r=>r.json())).find(d=>d.current);
    const res=await fetch("/api/exercises/attempt",{method:"POST",headers:{"content-type":"application/json","x-rbc-database":encodeURIComponent(db.path)},body:JSON.stringify(${JSON.stringify({...card,variant:"standard",result:"solved"})})});
    if(!res.ok)throw Error(await res.text());
  })()`);
  const fen="rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";
  await api("puzzles/import",{csv:"scheduled,"+fen+",e2e4,1300,50,90,50,review,,"});
  await api("puzzles/attempt",{puzzle_id:"scheduled",solved:false});
  const rep=await api("repertoires",{name:"English",color:"white"});
  await api("repertoires/"+rep.id+"/import",{pgn:"1. c4 *"});
  const study=await api("studies",{title:"First moves",description_md:""});
  const path="studies/"+study.id;
  await api(path+"/chapters",{title:"Start",start_fen:""});
  await api(path+"/chapters",{title:"Central control",start_fen:""});
  const chapter=(await api(path+"/chapters"))[1];
  const target="boards/"+chapter.primary_board_id;
  const b=await api(target);
  await api(target,{expected_revision:b.revision,content_json:JSON.stringify({moves:["d4","d5"]})},"PUT");
  await api(path+"/practice",{chapter_id:chapter.id,board_id:b.id,user:"you",moves:1,missed:0,hints:0});
  const q=await queue();
  assert.deepEqual([q.scheduled,q.cards,q.studies,q.mistakes,q.puzzles],[4,1,0,0,0]);
  execFileSync("python3",["-c",`import os,sqlite3
with sqlite3.connect(os.environ["RBC_DB"]) as db:
 db.execute("UPDATE repetition SET due_at=datetime('now','-1 day')")`]);
  await hub(4);
  await screenshot("due");
  await launch("puzzle","puzzles");
  await waitFor(()=>evaluate('document.querySelector("[data-pane=library]:not([hidden]) .puzzle-now")?.textContent.includes("scheduled")'),"wrong scheduled puzzle");
  await move(board,"e2e4");
  await waitFor(async()=> (await api("training/due")).puzzles===0,"puzzle did not advance");
  assert.equal((await queue()).puzzles,0);
  await hub(3);
  await launch("mistake","puzzles");
  await ready('.mine-now[data-state="waiting"]');
  await move(board,card.best);
  await waitFor(async()=> (await api("training/due")).mistakes===0,"mistake did not advance");
  assert.equal((await queue()).mistakes,0);
  await hub(2);
  await launch("chapter","study");
  await ready('.study-practice-pane[data-guess="waiting"]');
  await move(".study-practice-pane","d2d4");
  await waitFor(async()=> (await api("training/due")).studies===0,"chapter did not advance");
  assert.equal((await queue()).studies,0);
  await hub(1);
  await launch("recall","openings");
  await ready(".opening-shell .analysis .board");
  await move(".opening-shell .analysis .board","c2c4");
  await waitFor(async()=> (await api("training/due")).cards===0,"card did not advance");
  assert.equal((await queue()).cards,0);
  await hub(0);
  assert.ok((await queue()).next_at);
  await screenshot("caught-up");
  await evaluate("window.wasHere=true");
  await command("Page.reload");
  await waitFor(()=>evaluate('!window.wasHere && document.querySelector(".review-schedule")?.dataset.due==="0"'),"review queue lost on reload");
  console.log("RBC_REPETITION_PASS");
}).catch(error=>{console.error(error);process.exitCode=1;});
