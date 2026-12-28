const { withBrowser, waitFor } = require("../tests/cdp/browser");
const assert = require("node:assert/strict");
withBrowser(async ({ command, evaluate, screenshot, on }) => {
  const errors = [];
  on("Runtime.exceptionThrown", (e) => errors.push(e.exceptionDetails.exception?.description));
  await command("Page.reload", { ignoreCache: true });
  await waitFor(
    () =>
      evaluate('document.querySelector("#result")?.textContent === "Ready" || false').then(
        (v) => v || errors.length,
      ),
    "demo unavailable",
    6000,
  );
  assert.deepEqual(errors, []);
  await screenshot("demo");
  await evaluate(
    'window.mateEvents=[];document.querySelector("#puzzle").addEventListener("rbc-change",e=>mateEvents.push(...e.detail.events));true',
  );
  const board = (id) => 'document.querySelector("#' + id + '").firstElementChild.shadowRoot';
  async function tap(id, square) {
    const point = await evaluate(
      "(()=>{const r=" +
        board(id) +
        '.querySelector("[data-square=' +
        square +
        ']").getBoundingClientRect();return {x:r.x+r.width/2,y:r.y+r.height/2}})()',
    );
    for (const type of ["mousePressed", "mouseReleased"])
      await command("Input.dispatchMouseEvent", { type, button: "left", clickCount: 1, ...point });
  }
  await tap("puzzle", "e1");
  await tap("puzzle", "e8");
  await waitFor(
    () => evaluate('document.querySelector("#result").textContent==="Checkmate!"'),
    "pointer mate",
    2000,
  );
  assert.deepEqual(await evaluate("mateEvents.map(e=>e.event)"), ["move", "game_over"]);
  assert.equal(
    await evaluate(board("game") + '.querySelector("[aria-current=true]").textContent'),
    "Bc5",
  );
  const run = async (expression) => {
    const { exceptionDetails, result } = await command("Runtime.evaluate", {
      expression,
      returnByValue: true,
      awaitPromise: true,
    });
    if (exceptionDetails) throw Error(exceptionDetails.exception?.description);
    return result.value;
  };
  await run(board("game") + '.querySelector("[title=\\\"Previous move\\\"]").click()');
  assert.equal(
    await run(board("game") + '.querySelector("[aria-current=true]").textContent'),
    "3. Bc4",
  );
  await run(`(async()=>{
    const {mountBoard, API_VERSION} = await import("./index.js");
    if (API_VERSION !== 1) throw Error("Unexpected API version");
    window.mount = mountBoard;
    const el = document.createElement("div");
    el.id = "third";
    el.style.cssText = "position:fixed;left:0;top:0;width:340px";
    document.body.append(el);
    window.events = [];
    el.addEventListener("rbc-change",e=>events.push(...e.detail.events));
    window.api = await mountBoard(el,{evaluation:true,readOnly:true});
  })()`);
  await tap("third", "e2");
  await tap("third", "e4");
  assert.equal(await run("api.state().ply"), 0);
  assert.equal(await run("api.state().legal.length"), 20);
  await run('api.play("e4");api.play("e7e5");api.go(1);api.flip();api.setEvaluation(120)');
  assert.equal(await run("api.state().ply"), 1);
  assert.equal(await run("api.state().length"), 2);
  assert.match(await run(board("third") + '.querySelector(".eval-label").textContent'), /1\.2/);
  assert.equal(await run("api.state().orientation"), "black");
  await run('api.command({cmd:"arrow",from:"g1",to:"f3",color:"red"})');
  assert.match(await run('api.export("svg")'), /<line /);
  assert.equal(await run("api.state().shapes.length"), 1);
  assert.equal(await run("api.state().fen"), await run('api.export("fen")'));
  assert.match(await run('api.export("pgn")'), /e4/);
  await assert.rejects(run('api.loadFen("nonsense")'));
  await assert.rejects(run('api.play("e4")'));
  assert.equal(await run("api.state().ply"), 1);
  await run('api.loadPgn("1. f3 e5 2. g4 Qh4# 0-1");api.go(3);api.play("Qh4#")');
  assert.equal(await run('events.some(e=>e.event==="game_over")'), true);
  assert.equal(await run("api.state().shapes.length"), 0);
  await assert.rejects(run('api.command({cmd:"set_variant",variant:"typo"})'));
  await run('api.flip();api.setReadOnly(false);api.loadFen("7k/P7/8/8/8/8/8/7K w - - 0 1")');
  await tap("third", "a7");
  await tap("third", "a8");
  const promotion = board("third") + '.querySelectorAll(".promo-btn").length';
  assert.equal(await run(promotion), 4);
  await run("api.setReadOnly(true)");
  assert.equal(await run(promotion), 0);
  await run("api.setReadOnly(false)");
  await tap("third", "a7");
  await tap("third", "a8");
  await run(board("third") + '.querySelector(".promo-btn").click()');
  assert.equal(await run("api.state().ply"), 1);
  await run("api.destroy();api.destroy()");
  await assert.rejects(run("api.state()"));
  await run(
    '(async()=>{for(let i=0;i<8;i++){const a=await mount(document.querySelector("#third"));a.play("d4");a.destroy();}document.querySelector("#third").remove()})()',
  );
  await command("Emulation.setDeviceMetricsOverride", {
    width: 360,
    height: 760,
    deviceScaleFactor: 1,
    mobile: true,
  });
  assert.equal(await run("document.body.scrollWidth<=360"), true);
  await screenshot("mobile");
  assert.deepEqual(
    await run(
      'performance.getEntriesByType("resource").map(r=>new URL(r.name)).filter(u=>u.origin!==location.origin||/api|sounds/.test(u.pathname)).map(u=>u.pathname)',
    ),
    [],
  );
  assert.deepEqual(errors, []);
  console.log("RBC_EMBED_PASS");
}).catch((err) => {
  console.error(err);
  process.exitCode = 1;
});
