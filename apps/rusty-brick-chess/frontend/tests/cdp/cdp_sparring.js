// RBCUI-TRAIN-05. Use an actual engine and play from each side.
const { withBrowser, waitFor } = require("./browser");

withBrowser(async ({ screenshot, evaluate, click, clickText, setField, view, open, clickSquare }) => {
  await view("home");
  if (!process.env.STOCKFISH_PATH) throw new Error("Set STOCKFISH_PATH for sparring verification");
  const custom = async () => {
    await click("[data-destination=play]");
    await view("play");
    await click("[data-opponent=watch]");
  };
  await custom();
  await click(".custom-editor");
  await view("analysis");
  await waitFor(() => evaluate('document.querySelector(".detailed-analysis [data-pane=tools] .editor")?.offsetWidth > 0'), "Custom did not show the position editor");
  await click(".editor-vision-settings");
  await view("settings");
  await waitFor(() => evaluate('document.activeElement.matches(".vision-settings") && document.activeElement.getClientRects().length && document.activeElement.getBoundingClientRect().top < innerHeight'),"vision settings missing");
  await custom();
  await click(".custom-spar");
  await view("practice");
  await waitFor(() => evaluate('document.querySelector(".practice-modes .active")?.textContent === "Sparring" && !!document.querySelector("[data-destination=train][aria-current=page]")'), "Custom did not open Sparring in Train");
  await open("train", "practice");
  await clickText(".practice button.mode", "Sparring");
  const fen = () => evaluate('document.querySelector(".practice .fen-line code")?.textContent');
  const status = () => evaluate('document.querySelector(".practice .engine-body .best")?.textContent');
  const move = async (from, to) => {
    for (const name of [from, to]) await clickSquare(".practice", name);
  };

  await setField(".practice-row select", "black", "change");
  await clickText(".practice-row button", "Start");
  await waitFor(async () => (await fen())?.includes(" b ") && (await status())?.includes("Your move"), "White engine did not play the first move");
  if (await evaluate('document.querySelector(".practice .board [data-square]")?.dataset.square') !== "h1") throw new Error("Black orientation missing");
  await move("e7", "e5");
  await waitFor(async () => (await fen())?.includes(" b ") && (await fen())?.endsWith(" 2") && (await status())?.includes("Your move"), "Black move did not receive an engine reply");

  const position = await fen();
  await click("[data-destination=train]");
  await waitFor(()=>evaluate('document.querySelector(".train-copy h2")?.textContent === "Sparring"'),"sparring missing");
  await click(".train-start");
  await view("practice");
  await waitFor(async () => await fen() === position && (await status())?.includes("Your move"),"sparring position lost");
  await require("./trainer").layouts({evaluate,click,screenshot},"spar");
  await screenshot("spar-resumed");
  const mate = "7k/6pp/5KQ1/8/8/8/8/8 w - - 0 1";
  await open("workbench", "analysis");
  await click('[data-analysis-view="detailed"]');
  await setField(".recorded-board .load input", mate);
  await click(".recorded-board .load button");
  await waitFor(() => evaluate(`document.querySelector(".recorded-board .fen-line code")?.textContent === "${mate}"`), "custom position did not load");
  await clickText(".detailed-analysis button", "Spar from here");
  await view("practice");
  await waitFor(() => evaluate(`document.querySelector(".practice-row input")?.value === "${mate}"`), "Analysis position was not transferred");
  await setField(".practice-row select", "white", "change");
  await clickText(".practice-row button", "Start");
  await waitFor(async () => await fen() === mate && (await status())?.includes("Your move"), "White custom game did not start");
  await move("g6", "g7");
  await waitFor(async () => (await status())?.includes("checkmate"), "mate did not report an outcome");
  await clickText(".practice .engine-body button", "New game");
  await waitFor(async () => await fen() === mate && (await status())?.includes("Your move"), "new game did not restore the position");
  console.log("RBC_SPARRING_PASS");
}).catch(error => {
  console.error(error);
  console.log("RBC_SPARRING_FAIL");
  process.exitCode = 1;
});
