const assert = require("node:assert/strict");
const { withBrowser, waitFor } = require("./browser");

withBrowser(async ({ command, evaluate, click, clickText, setField, destination, view, open }) => {
  const key = async (key, code = key) => {
    await command("Input.dispatchKeyEvent", {type:"keyDown",key,code,text:key === "Enter" ? "\r" : "",unmodifiedText:key === "Enter" ? "\r" : "",windowsVirtualKeyCode:({Enter:13,Tab:9,Escape:27}[key] || 0)});
    await command("Input.dispatchKeyEvent", {type:"keyUp",key,code,windowsVirtualKeyCode:({Enter:13,Tab:9,Escape:27}[key] || 0)});
  };
  await view("home");
  await command("Emulation.setEmulatedMedia",{features:[{name:"prefers-reduced-motion",value:"reduce"}]});
  assert.ok(await evaluate('matchMedia("(prefers-reduced-motion: reduce)").matches'));
  assert.ok(await evaluate('parseFloat(getComputedStyle(document.querySelector(".nav")).transitionDuration)<0.001'));

  await evaluate('document.querySelector(".skip-link").focus()');
  await key("Enter");
  assert.equal(await evaluate("document.activeElement.id"), "app-main", "skip link did not focus main");
  await key("Tab");
  assert.ok(await evaluate('document.activeElement.closest("main") !== null'), "skip link did not skip navigation");
  const activate = async selector => {
    await evaluate(`document.querySelector(${JSON.stringify(selector)}).focus()`);
    await key("Enter");
  };
  for (const name of ["home","play","train","workbench","settings"]) {
    await activate(`[data-destination="${name}"]`);
    await view(name);
    assert.equal(await evaluate('getComputedStyle(document.activeElement).outlineStyle !== "none"'),true,"visible keyboard focus missing");
  }
  for (const [group, tools] of [["train",["puzzles","openings","study","practice"]],["workbench",["analysis","database","engines","tournaments","assistant","compare","stats"]]]) {
    for (const tool of tools) {
      await activate(`[data-destination="${group}"]`);
      await view(group);
      if(tool==="assistant" && await evaluate('document.querySelector("[data-open-view=assistant]").hidden')){
        await activate('[data-destination="settings"]');
        await view("settings");
        await evaluate('const link=document.querySelector("[data-screen-link=assistant]");link.closest("details")?.setAttribute("open","");');
        await activate('[data-screen-link="assistant"]');
      }else await activate(`[data-open-view="${tool}"]`);
      await view(tool);
    }
  }
  await destination("play");
  await view("play");
  await evaluate('document.querySelector(".opponents [aria-checked=true]").focus()');
  const opponent=()=>evaluate('document.querySelector(".opponents [aria-checked=true]").textContent');
  const previous=await opponent();
  await key("ArrowRight");
  assert.notEqual(await opponent(),previous);
  await key("ArrowLeft");
  assert.equal(await opponent(),previous);
  await command("Emulation.setTouchEmulationEnabled",{enabled:true,maxTouchPoints:1});
  await command("Emulation.setDeviceMetricsOverride",{width:390,height:844,deviceScaleFactor:1,mobile:true});
  assert.ok(await evaluate('Array.from(document.querySelectorAll(".opponents [role=radio]")).every(e=>e.offsetHeight>=44 && e.getBoundingClientRect().right<=innerWidth+1)'));
  await command("Emulation.clearDeviceMetricsOverride");
  await command("Emulation.setTouchEmulationEnabled",{enabled:false});
  await open("workbench", "analysis");
  await click('[data-analysis-view="detailed"]');
  const focus = name => evaluate(`document.querySelector('.recorded-board [data-square="${name}"]').focus()`);
  await focus("e2");
  await key("Enter");
  await waitFor(() => evaluate('document.querySelector(\'.recorded-board [data-square="e2"]\').classList.contains("selected")'), "keyboard did not select square");
  await evaluate('window.boardStamp=performance.now()');
  await focus("e4");
  await key("Enter");
  console.log("board_keyboard_dispatch_ms",await evaluate("performance.now()-window.boardStamp"));
  await waitFor(() => evaluate('document.querySelector(".recorded-board .fen-line code")?.textContent.includes("/4P3/")'), "keyboard did not play move");
  await waitFor(() => evaluate('document.activeElement.dataset.square === "e4"'), "move lost keyboard focus");
  const tree = await command("Accessibility.getFullAXTree");
  assert.ok(tree.nodes.some(node => node.role?.value === "button" && node.name?.value?.includes("e4") && node.name.value.includes("pawn")), "board square missing from accessibility tree");
  await click(".recorded-board .position-menu > summary");
  await setField(".recorded-board .load input", "7k/P7/8/8/8/8/8/7K w - - 0 1");
  await click(".recorded-board .load button");
  await waitFor(() => evaluate('document.querySelector(".recorded-board .fen-line code")?.textContent.startsWith("7k/P7")'), "promotion fixture not loaded");
  await focus("a7");
  await key("Enter");
  await waitFor(() => evaluate('document.activeElement.matches(".recorded-board [data-square=a7].selected")'), "promotion pawn did not receive selection and focus");
  await focus("a8");
  await key("Enter");
  await waitFor(() => evaluate('document.activeElement.classList.contains("promo-btn")'), "promotion did not receive focus");
  const promotionTree = await command("Accessibility.getFullAXTree");
  assert.ok(promotionTree.nodes.some(node => node.role?.value === "dialog"), "promotion dialog role missing");
  assert.ok(promotionTree.nodes.some(node => node.role?.value === "button" && node.name?.value?.includes("queen")), "promotion choice unnamed");
  await evaluate('document.querySelector(".promo-btn:last-child").focus()');
  await key("Tab");
  await waitFor(() => evaluate('document.activeElement === document.querySelector(".promo-btn:first-child")'), "Tab escaped the promotion dialog");
  await key("Escape");
  await waitFor(() => evaluate('!document.querySelector(".promo-overlay") && document.activeElement.dataset.square === "a7"'), "cancelled promotion did not restore focus");
  await focus("a8");
  await key("Enter");
  await waitFor(() => evaluate('document.activeElement.classList.contains("promo-btn")'), "promotion did not reopen");
  await key("Enter");
  await waitFor(() => evaluate('document.querySelector(".recorded-board .fen-line code")?.textContent.startsWith("Q6k/")'), "keyboard promotion did not apply");
  await waitFor(() => evaluate('document.activeElement.dataset.square === "a8"'), "promotion lost keyboard focus");
  await setField(".ws-new","analysis","change");
  await view("analysis");
  await evaluate('document.querySelector(".ws-tab.active .ws-name").focus()');
  await key("F2");
  await waitFor(()=>evaluate('document.activeElement.classList.contains("ws-rename")'),"workspace rename did not focus its input");
  await setField(".ws-rename","Keyboard workspace");
  await key("Enter");
  await waitFor(()=>evaluate('document.activeElement.classList.contains("ws-name") && document.activeElement.textContent === "Keyboard workspace"'),"workspace rename did not restore focus");
  await destination("settings");
  await view("settings");
  await activate(".manage-engines"); await view("engines");
  await setField('input[placeholder="Engine name"]',"Keyboard fixture");
  await setField('input[placeholder="/path/to/engine"]',"/fixture-missing-engine");
  await clickText(".settings-form button","Add engine");
  await waitFor(()=>evaluate('!!document.querySelector(".engine-row")'),"engine fixture missing");
  await activate(".engine-row button");
  await waitFor(()=>evaluate('!!document.activeElement.closest(".engine-dialog")'),"engine configuration did not receive keyboard focus");
  await key("Escape");
  await waitFor(()=>evaluate('!document.querySelector(".engine-dialog") && !!document.activeElement.closest(".engine-row")'),"engine dialog did not close and restore focus");

  // Keys rebound in Settings hold on every board, not only Analysis.
  await destination("settings");await view("settings");
  const flipKey = ".keybinds label:nth-child(5) input";
  await setField(flipKey, "x", "change");
  await open("train", "openings");
  await waitFor(() => evaluate('!!document.querySelector(".opening-board .board-wrap")'), "the Openings board is missing");
  const corner = () => evaluate('document.querySelector(".opening-board .board [data-square]")?.dataset.square');
  const press = name => evaluate(`document.querySelector(".opening-board .board-wrap").dispatchEvent(new KeyboardEvent("keydown", {key:${JSON.stringify(name)}, bubbles:true}))`);
  const before = await corner();
  await press("f");
  await evaluate("new Promise(resolve => setTimeout(resolve, 150))");
  assert.equal(await corner(), before, "the default flip key still flips the Openings board");
  await press("x");
  await waitFor(async () => (await corner()) !== before, "the rebound flip key did not flip the Openings board");
  await destination("settings");
  await view("settings");
  await setField(flipKey, "f", "change");
  console.log("RBC_KEYBOARD_ACCESS_PASS");
}).catch(error => {
  console.error(error);
  console.log("RBC_KEYBOARD_ACCESS_FAIL");
  process.exitCode = 1;
});
