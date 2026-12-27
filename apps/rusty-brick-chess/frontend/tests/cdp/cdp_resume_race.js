const assert = require("node:assert/strict");
const { withBrowser, waitFor } = require("./browser");
const { playHelpers } = require("./play");

withBrowser(async ctx => {
  const { view, evaluate, destination, click, watchFetch, hold, release, fetched } = ctx;
  const { openSetup, opponent, start, status } = playHelpers(ctx);
  await view("home");
  await openSetup();
  await opponent("person");
  const id = await start();
  await waitFor(async () => await status() === "White to move", "local game did not start");
  await destination("home");
  await view("home");
  const route = "GET /api/ai/matches/" + id;
  await watchFetch(route);
  await hold(route);
  await destination("play");
  await view("play");
  await waitFor(async () => (await fetched(route)).some(entry => entry.held), "resume never requested");
  assert.ok(await evaluate('!!document.querySelector(".play-resuming") && !document.querySelector(".play-setup")'));
  await click(".play-resuming .play-leave");
  await opponent("engine");
  await release(route);
  await waitFor(async () => (await fetched(route)).every(entry => !entry.held), "resume never released");
  await evaluate("new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(() => resolve(true))))");
  assert.ok(await evaluate('document.querySelector("[data-opponent=engine]")?.getAttribute("aria-checked") === "true" && !document.querySelector(".play-game")'));
  console.log("RESUME_RACE_PASS");
}).catch(error => { console.error(error); process.exitCode = 1; });
