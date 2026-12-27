const assert = require("node:assert/strict");
const { withBrowser, waitFor } = require("./browser");
const { playHelpers } = require("./play");

withBrowser(async ctx => {
  const {view,click,evaluate,screenshot,command} = ctx;
  const {openSetup,chooseWatch,start,game,move,status} = playHelpers(ctx);
  await view("home");
  const path = process.env.STOCKFISH_PATH;
  assert.ok(path);
  assert.ok(await evaluate(`fetch("/api/settings",{method:"PUT",headers:{"content-type":"application/json"},body:JSON.stringify({depth:3,engines:[{name:"Fast fixture",path:${JSON.stringify(path)},options:{Threads:"1"}}]})}).then(r=>r.ok)`));
  await command("Page.reload");
  await view("home");
  const setup = async (a,b) => {
    await openSetup();
    await chooseWatch(a,b);
    if (a === "engine:"+path) {
      await waitFor(() => evaluate('document.querySelector(".player-bar.bottom .player-name")?.textContent === "Fast fixture"'),"engine name missing");
    }
    await screenshot("custom-"+a.split(":")[0]+"-"+b.split(":")[0]);
    return start();
  };
  const mixed = await setup("engine:"+path,"bot");
  await waitFor(()=>evaluate('!!document.querySelector(".match-step-5")'),"no controls");
  await click(".match-step-5");
  await waitFor(async ()=>(await game(mixed)).moves.length===5,"mixed match did not advance");
  const match = await game(mixed);
  assert.equal(match.white.engine,path);
  assert.equal(match.black.kind,"model");
  await click(".match-pause");
  await waitFor(async ()=>/paused/i.test(await status()),"mixed pause");
  await click(".match-step");
  await waitFor(()=>evaluate('document.querySelector(".match-error")?.textContent.includes("Paused")'),"paused step was not refused");
  assert.equal((await game(mixed)).moves.length,5);
  await click(".match-resume");
  await waitFor(async ()=>!/paused/i.test(await status()),"mixed resume");
  await click(".match-step");
  await waitFor(async ()=>(await game(mixed)).moves.length===6,"mixed resume did not advance");
  const engines=await setup("engine:","engine:"+path);
  await click(".match-step-5");
  await waitFor(async ()=>(await game(engines)).moves.length===5,"engines did not advance");
  const local=await setup("human","human");
  await waitFor(async ()=>await status()==="White to move","human setup failed");
  await move("e2","e4");
  await waitFor(async ()=>(await game(local)).moves.length===1,"local move");
  const human=await setup("bot","human");
  await waitFor(async ()=>(await game(human)).moves.length===1,"bot did not start");
  assert.equal((await game(human)).black.kind,"human");
  console.log("CUSTOM_GAME_PASS");
}).catch(error=>{console.error(error);process.exitCode=1;});
