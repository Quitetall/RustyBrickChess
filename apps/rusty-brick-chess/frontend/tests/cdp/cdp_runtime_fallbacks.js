const assert = require("node:assert/strict");
const { withBrowser, waitFor } = require("./browser");
const { playHelpers } = require("./play");

// Hold the managed runtime in each failure state while exercising the two
// opponents that must remain available without downloads or an engine.
withBrowser(async ctx => {
  const { view, evaluate, click } = ctx;
  const { openSetup, chooseAi, choose, opponent, start, move, game, status } = playHelpers(ctx);
  await view("home");
  await evaluate(`(() => {
    const original = window.fetch.bind(window);
    window.fetch = async (...args) => {
      const path = new URL(args[0].url || args[0], location.href).pathname;
      if (path === "/api/knightlm/runtime/stop") window.problem = "cancelled";
      if (path !== "/api/knightlm/runtime") return original(...args);
      if (window.problem === "offline") throw new TypeError("offline");
      if (window.problem === "503") return new Response("", {status:503});
      const data = await (await original(...args)).json();
      data.installed = false;
      data.phase = window.problem === "cancel" ? {state:"verifying"} :
        window.problem === "cancelled" ? {state:"not_installed"} :
        {state:"error", code:window.problem, message:"Test failure " + window.problem};
      return Response.json(data);
    };
  })()`);
  for (const failure of ["503", "offline", "python_missing", "model_code_missing", "hash_mismatch", "cancel"]) {
    await evaluate(`window.problem = ${JSON.stringify(failure)}`);
    await openSetup();
    await chooseAi("knightlm");
    if (failure === "cancel") {
      await waitFor(() => evaluate('!!document.querySelector(".playai-cancel")'), "no Cancel");
      await click(".playai-cancel");
      await waitFor(() => evaluate('window.problem === "cancelled" && !!document.querySelector(".playai-get")'), "cancel did not reset setup");
    } else if (["503", "offline"].includes(failure)) {
      await waitFor(() => evaluate('!!document.querySelector(".playai-retry")'), failure);
    } else {
      await waitFor(() => evaluate('document.querySelector(".playai-model")?.textContent.includes("Test failure " + window.problem)'), failure);
    }
    assert.ok(await evaluate('document.querySelector(".play-start").disabled'), failure);
    await opponent("person");
    await choose("play-time", "none");
    const local = await start();
    await waitFor(async () => await status() === "White to move", "local start");
    await move("e2", "e4");
    await waitFor(async () => (await game(local)).moves[0]?.san === "e4", "human move missing");
    await openSetup();
    await chooseAi("bot");
    await choose("play-color", "black");
    const bot = await start();
    await waitFor(async () => (await game(bot)).moves.length === 1, "bot move missing");
    console.log(failure, "human and bot moved");
  }
  console.log("RBC_RUNTIME_FALLBACKS_PASS");
}).catch(error => { console.error(error); process.exitCode = 1; });
