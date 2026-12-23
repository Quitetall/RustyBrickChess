const assert = require("node:assert/strict");
const { withBrowser, waitFor } = require("./browser");

withBrowser(async ({ view, open, click, evaluate, screenshot, command, destination }) => {
  await view("home");
  await command("Emulation.setDeviceMetricsOverride", {width:1180,height:781,deviceScaleFactor:1,mobile:false});
  await destination("workbench");
  await view("workbench");
  for (const width of [1440,1180]) {
    await command("Emulation.setDeviceMetricsOverride", {width,height:781,deviceScaleFactor:1,mobile:false});
    await waitFor(() => evaluate(`(() => {
      const cards = [...document.querySelectorAll(".destination-hub .newtab-card")];
      return cards.length === 9 && cards.every((card, i) =>
        card.offsetLeft === cards[i % 3].offsetLeft &&
        card.offsetTop === cards[Math.floor(i / 3) * 3].offsetTop) &&
        new Set(cards.map(card => card.offsetTop)).size === 3;
    })()`), "Workbench needs three rows of three tools at " + width);
    await screenshot("workbench-" + width);
  }
  await screenshot("workbench");
  await click('[data-open-view="study"]');
  await view("study");
  assert.ok(await evaluate('!!document.querySelector("[data-destination=workbench][aria-current=page]")'), "Study left Workbench");
  await open("train","study");
  assert.ok(await evaluate('!!document.querySelector("[data-destination=train][aria-current=page]")'), "Study left Train");
  await open("workbench","engines");
  await screenshot("engines");
  await click(".manage-models");
  await view("settings");
  await waitFor(() => evaluate('document.querySelector(".settings-providers")?.getBoundingClientRect().top < innerHeight'),"provider manager is off screen");
  await screenshot("providers");
  await open("workbench","assistant");
  await waitFor(() => evaluate('!!document.querySelector(".assistant-page .board [data-square]")'), "missing assistant board");
  await screenshot("assistant");
  assert.ok(await evaluate(`(() => {
    const board = document.querySelector(".assistant-page .board").getBoundingClientRect();
    const compose = document.querySelector(".chat-compose-box").getBoundingClientRect();
    return board.width >= 440 && board.bottom <= innerHeight && compose.bottom <= innerHeight && !document.querySelector(".chat-history").open;
  })()`), "board or composer does not fit");
  for (const menu of ["chat-history","model-menu","attachment-menu","composer-more"]) {
    await click("." + menu + " summary");
    assert.ok(await evaluate(`document.querySelector(".${menu}").open && document.querySelector(".${menu} summary + div").getBoundingClientRect().top >= 0`),menu);
    await screenshot(menu);
    await click("." + menu + " summary");
  }
  for (const width of [900,390]) {
    await command("Emulation.setDeviceMetricsOverride",{width,height:740,deviceScaleFactor:1,mobile:false});
    await evaluate('document.querySelector(".composer").scrollIntoView({block:"center"})');
    await screenshot("assistant-"+width);
    assert.ok(await evaluate('document.querySelector(".assistant-page").scrollWidth <= document.querySelector(".assistant-page").clientWidth + 1'), "assistant overflow");
  }
  console.log("ASSISTANT_LAYOUT_PASS");
}).catch(error => {console.error(error); process.exitCode=1;});
