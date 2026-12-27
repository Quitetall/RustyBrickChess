const assert = require("node:assert/strict");
const { withBrowser, waitFor } = require("./browser");
const { playHelpers } = require("./play");

withBrowser(async ctx => {
  const { view, evaluate, destination, click } = ctx;
  await view("home");
  await evaluate(`(() => {
    const original = window.fetch.bind(window);
    window.fetch = (...args) => {
      const path = new URL(args[0].url || args[0], location.href).pathname;
      if (path === "/api/knightlm/runtime" && !window.recovered)
        return Promise.resolve(new Response("unavailable", {status:503}));
      return original(...args);
    };
  })()`);
  await destination("play");
  await view("play");
  await playHelpers(ctx).chooseAi("knightlm");
  await waitFor(() => evaluate('!!document.querySelector(".playai-retry")'), "status failure has no retry");
  assert.ok(await evaluate('document.querySelector(".play-start").disabled'));
  await evaluate("window.recovered = true");
  await click(".playai-retry");
  await waitFor(() => evaluate('!!document.querySelector(".playai-get")'), "status did not recover");
  assert.ok(await evaluate('document.querySelector(".play-start").disabled'));
  await click(".play-providers");
  await view("settings");
  await waitFor(() => evaluate('document.querySelector(".settings-providers")?.getBoundingClientRect().top < innerHeight'), "provider manager not shown from Play");
  await click(".provider-preset-lamu");
  await waitFor(() => evaluate('fetch("/api/providers").then(r=>r.json()).then(data=>data.providers.some(p=>p.kind==="lamu" && p.label==="LAMU"))'), "LAMU registration missing");
  console.log("RUNTIME_RECOVERY_PASS");
}).catch(error => { console.error(error); process.exitCode = 1; });
