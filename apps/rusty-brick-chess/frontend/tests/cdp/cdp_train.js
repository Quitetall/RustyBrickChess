// Screen 03 uses the current database and routes into the existing trainers.
const assert = require("node:assert/strict");
const { withBrowser, waitFor } = require("./browser");
withBrowser(async ({ command, destination, view, evaluate, click, screenshot }) => {
  const viewport = width => command("Emulation.setDeviceMetricsOverride",{width,height:width===390?844:781,deviceScaleFactor:1,mobile:width===390});
  const hub = async () => {
    await destination("train");
    await view("train");
    await waitFor(()=>evaluate('!!document.querySelector(".train-start")'),"missing suggestion");
  };
  await view("home");
  await viewport(1180);
  await hub();
  await screenshot("train-empty");
  assert.equal(await evaluate('document.querySelectorAll(".train-tile").length'),4);
  const preview=await evaluate('document.querySelector(".train-copy p").textContent');
  await click(".train-start");
  await view("puzzles");
  await waitFor(()=>evaluate(`document.querySelector(".puzzle-now")?.textContent.includes(${JSON.stringify(preview.split(" · ")[0])})`),"preview opened a different puzzle");
  await click(".trainer-back");
  await view("train");
  await click("[data-train-link=puzzles]");
  await view("puzzles");
  await waitFor(()=>evaluate('!!document.querySelector("[data-exercise=mistake]")'),"mistake shortcut");
  await hub();
  await click("[data-train-link=practice]");
  await view("practice");
  await waitFor(()=>evaluate('!!document.querySelector("[data-exercise=spar]")'),"sparring shortcut");
  await destination("home");
  await evaluate("window.beforeReload = true");
  await command("Page.reload");
  await waitFor(()=>evaluate('!window.beforeReload && !!document.querySelector(".home")'),"home did not reload");
  const id=await evaluate(`(async()=>{
    const post=(p,b)=>fetch(p,{method:"POST",headers:{"content-type":"application/json"},body:JSON.stringify(b)}).then(r=>r.json());
    const r=await post("/api/repertoires",{name:"Italian Game",color:"white"});
    await post("/api/repertoires/"+r.id+"/import",{pgn:"1. e4 e5 2. Nf3 Nc6 3. Bc4 *"});
    return r.id;
  })()`);
  assert.ok(id);
  await hub();
  assert.equal(await evaluate('document.querySelector(".train-copy h2").textContent'),"Italian Game");
  assert.match(await evaluate('document.querySelector(".train-copy p").textContent'),/3 cards due/);
  for(const width of [1180,390]){
    await viewport(width);
    await waitFor(()=>evaluate(`(() => {
      const [a,b,c,d]=[...document.querySelectorAll(".train-tile")].map(e=>e.getBoundingClientRect());
      const hero=document.querySelector(".train-feature .board")?.getBoundingClientRect();
      return hero?.width>80 && hero.right<=innerWidth && d.right<=innerWidth &&
        (innerWidth<500 ? b.top>=a.bottom && c.top>=b.bottom : a.top===b.top && c.top===d.top && d.bottom<=innerHeight);
    })()`),"Train layout at "+width);
    await screenshot("train-"+width);
  }
  await viewport(1180);
  await click(".train-start");
  await view("openings");
  await waitFor(()=>evaluate('!!document.querySelector("[data-exercise=recall]")'),"review failed");
  await require("./trainer").layouts({evaluate,click,screenshot},"recall");
  await screenshot("recall");
  await hub();
  await click("[data-train-link=openings]");
  await view("openings");
  await waitFor(()=>evaluate('!!document.querySelector(".opening-board:not([hidden])")'),"explorer unavailable");
  console.log("RBC_TRAIN_PASS");
});
