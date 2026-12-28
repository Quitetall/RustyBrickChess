// Every legacy address remains reachable through one of twelve screen owners.
const assert = require("node:assert/strict");
const { withBrowser, waitFor } = require("./browser");
withBrowser(async ({view,open,destination,evaluate,click,screenshot,command,setField}) => {
  const seen = new Set();
  const screen = async name => {
    await waitFor(()=>evaluate(`document.querySelector("main").dataset.screen === "${name}"`),"wrong screen: "+name);
    if(!seen.has(name)){
      const {nodes}=await command("Accessibility.getFullAXTree");
      const visible=nodes.filter(node=>!node.ignored);
      assert.ok(visible.some(node=>node.role.value==="main"),"missing main landmark on "+name);
      const unnamed=visible.filter(node=>["button","tab","radio","checkbox","searchbox"].includes(node.role.value)&&!node.name?.value?.trim());
      assert.deepEqual(unnamed.map(n=>n.role.value),[],"unnamed accessibility controls on "+name);
      console.log("access",name,visible.length);
    }
    seen.add(name);
  };
  await view("home");
  await screen("home");
  await command("Emulation.setDeviceMetricsOverride",{width:1180,height:781,deviceScaleFactor:1,mobile:false});
  // Exercise real controls, including the compact rail and touch-sized layout.
  for (const [width,height] of [[390,844],[900,600],[1180,781]]) {
    await command("Emulation.setDeviceMetricsOverride",{width,height,deviceScaleFactor:1,mobile:false});
    for(const route of ["workbench","settings","database"]){
      if(route==="database") await open("workbench",route);
      else {await destination(route);await view(route);}
      const selector={workbench:".destination-grid button",settings:".settings-find,.settings-jump",database:"[data-library-mode]"}[route];
      const blocked=await evaluate(`[...document.querySelectorAll("${selector}")].filter(e=>{
        e.scrollIntoView({block:"nearest"});
        const b=e.getBoundingClientRect();
        return b.width<20||b.left<0||b.right>innerWidth+1||!e.contains(document.elementFromPoint(b.x+b.width/2,b.y+b.height/2));
      }).map(e=>e.dataset.openView||e.dataset.libraryMode||e.className)`);
      assert.deepEqual(blocked,[],route+" unreachable at "+width+": "+blocked);
      await screenshot(route+"-"+width);
    }
    await click("[data-library-mode=players]");
    assert.ok(await evaluate('!document.querySelector(".catalog-row").hidden && !document.querySelector(".lib-main").getClientRects().length'));
    await click("[data-library-mode=games]");
    await click("[data-library-mode=insights]");
    await view("stats");
  }
  await destination("home");await view("home");
  for (const hub of ["train","workbench"]) {
    await destination(hub);
    await view(hub);
    await screen(hub);
    if(hub==="workbench")assert.equal(await evaluate('document.querySelectorAll(".destination-grid .newtab-card").length'),6);
    await screenshot(hub);
  }
  for(const hub of ["workbench","train"]){
    await open(hub,"openings");
    assert.equal(await evaluate('document.querySelector("[data-destination][aria-current=page]")?.dataset.destination'),hub);
  }
  await destination("play");
  await view("play");
  await screen("play");
  await click("[data-opponent=engine]");
  await click(".play-setup [data-screen-link=engines]");
  await view("engines");
  await screen("settings");
  await setField(".settings-jump",".settings-providers","change");
  await view("settings");
  await waitFor(()=>evaluate('document.querySelector(".settings-providers").getBoundingClientRect().top < innerHeight'),"provider settings off screen");
  await setField(".settings-jump",".settings-card.general","change");
  await setField(".settings-find","Syzygy");
  await waitFor(()=>evaluate('document.querySelector(".settings-hits button")?.textContent==="Engines"'),"settings search did not find engine defaults");
  await click(".settings-hits button");
  await screenshot("settings");
  const groups = ".preferences :is(.settings-card,.settings-mcp,.settings-providers,.home-profile)[open]";
  const count = () => evaluate(`document.querySelectorAll("${groups}").length`);
  await click(".preferences-actions button:last-child");
  assert.equal(await count(),0);
  await screenshot("settings-collapsed");
  await setField(".settings-jump",".look","change");
  await waitFor(()=>evaluate('document.querySelector(".settings-card.look").open'),"collapsed group did not reopen");
  assert.equal(await count(),1);
  await click(".preferences-actions button:first-child");
  assert.equal(await count(),8);
  await setField(".settings-jump",".home-profile","change");
  await waitFor(()=>evaluate('document.querySelector(".preferences .home-profile")?.open && document.querySelector(".preferences #home-name").getBoundingClientRect().top < innerHeight'),"settings profile not reachable");
  for (const [tab,owner] of [["puzzles","trainer"],["openings","openings"],["study","study"],["practice","trainer"]]) {
    await open("train",tab);
    await screen(owner);
  }
  await click(".practice-modes button:last-child");
  await screen("competition");
  await click(".practice [data-screen-link=tournaments]");
  await view("tournaments");
  await screen("competition");
  await screenshot("competition");
  await click("[data-competition=matches]");
  await view("practice");
  await screen("competition");
  for (const [tab,owner] of [["assistant","assistant"],["compare","study"],["stats","library"],["review","analysis"]]) {
    await open("workbench",tab);
    await screen(owner);
  }
  assert.equal(seen.size,12);
  await open("workbench","stats");
  await click(".library-stats [data-screen-link=database]");
  await view("database");
  for(const action of ["import","manage"]) {
    await click(`[data-library-tools="${action}"]`);
    if(action==="import"){
      await waitFor(()=>evaluate('document.activeElement.closest(".library-import[open]")!==null'),"import dialog was not focused");
      await click(".import-close");
      await waitFor(()=>evaluate('!document.querySelector(".library-import").open'),"dialog did not close");
      continue;
    }
    await waitFor(()=>evaluate('document.activeElement.matches(".lib-tools[open] > summary")'),"library tool was not focused");
    await evaluate('document.activeElement.click()');
  }
  const id=await evaluate(`(async()=> {
    const pgn='[White "Switch"]\\n[Black "Modes"]\\n[Result "*"]\\n\\n1. e4 e5 (1... c5) 2. Nf3 *';
    return (await (await fetch("/api/games",{method:"POST",headers:{"content-type":"application/json"},body:JSON.stringify({pgn})})).json()).imported[0];
  })()`);
  await click(".lib-search button");
  await waitFor(()=>evaluate(`!!document.querySelector('[data-game-id="${id}"]')`),"fixture missing");
  await screenshot("library");
  await click('[data-game-id="'+id+'"]');
  await view("analysis");
  await click('[data-analysis-view="detailed"]');
  await waitFor(()=>evaluate('!!document.querySelector(".recorded-board .tnode.variation")?.offsetWidth'),"move tree not available beside the engine");
  await screenshot("advanced");
  await click('[data-pane-tab="tools"]');
  await waitFor(()=>evaluate('!!document.querySelector(".tnode.variation")'),"branch missing");
  await click(".tnode.variation");
  const fen=()=>evaluate('document.querySelector(".recorded-board .fen-line code").textContent');
  await waitFor(async()=> (await fen()).includes("2p5"),"branch not selected");
  const before=await fen();
  await evaluate('window.originalBoard=document.querySelector(".recorded-board .board");true');
  await click('.analysis [data-analysis-view="review"]');
  await waitFor(()=>evaluate('!!document.querySelector(".review [data-square=c5] svg")'),"review lost the selected variation");
  await screenshot("inline-review");
  await click('.review [data-analysis-view="detailed"]');
  await waitFor(()=>evaluate('!!document.querySelector(".tnode.current.variation") && !document.querySelector(".review")'),"review reset the tree");
  assert.equal(await fen(),before);
  assert.ok(await evaluate('document.querySelector(".recorded-board .board")===window.originalBoard'));
  await click('.analysis [data-analysis-view="review"]');
  await waitFor(()=>evaluate(`!!document.querySelector('.review [data-ply="1"]')`),"missing review ply");
  await click('.review [data-ply="1"]');
  await click('.review [data-analysis-view="simple"]');
  await waitFor(async()=> (await fen()).includes(" b ") && (await fen()).includes("4P3"),"changed review ply not transferred");
  await waitFor(()=>evaluate(`(() => {
    const b=document.querySelector(".recorded-board .board").getBoundingClientRect();
    const viewport=document.querySelector(".analysis[data-analysis-mode=simple]").getBoundingClientRect();
    return b.top >= viewport.top-1 && b.bottom <= viewport.bottom+1 && b.width > 400;
  })()`),"mode change scrolled the chessboard out of view");
  await screenshot("simple");
  assert.equal(await evaluate('document.querySelectorAll(".analysis .review-open").length'),1);
  await destination("workbench");
  await view("workbench");
  await screenshot("resume");
  await click(".hub-resume button:last-child");
  await view("analysis");
  await open("workbench","assistant");
  await waitFor(()=>evaluate('!!document.querySelector(".assistant-page .coach-prompts button")'),"no position prompts");
  await screenshot("assistant");
  await click(".assistant-page .coach-prompts button");
  await waitFor(()=>evaluate('!!document.querySelector(".assistant-page .composer").value && !document.querySelector(".assistant-page .coach-prompts")'),"prompt should fill a draft");
  console.log("RBC_SCREENS_PASS");
}).catch(error=>{console.error(error);process.exitCode=1;});
