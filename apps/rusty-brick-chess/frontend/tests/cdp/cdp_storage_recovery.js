// RBCUI-LIB-01/06. Only the harness's disposable database and data directory.
const {withBrowser, waitFor} = require("./browser");
const assert = require("node:assert/strict");
const {join,resolve,dirname} = require("node:path");
const {appendFileSync} = require("node:fs");
const {execFileSync} = require("node:child_process");

withBrowser(async ({evaluate, click, setField, view, destination, screenshot}) => {
  assert.ok(process.env.RBC_DB && process.env.RBC_DATA && process.env.TMPDIR);
  assert.equal(dirname(resolve(process.env.RBC_DB)),resolve(process.env.TMPDIR));
  assert.equal(resolve(process.env.RBC_DATA),join(resolve(process.env.TMPDIR),"data"));
  const post = (route,body) => evaluate(`fetch("/api/"+${JSON.stringify(route)},{method:"POST",headers:{"content-type":"application/json"},body:JSON.stringify(${JSON.stringify(body)})}).then(async r=>({ok:r.ok,data:await r.json()}))`);
  const get = path => evaluate(`fetch("/api/"+${JSON.stringify(path)}).then(r=>r.json())`);
  const db = async () => (await get("databases")).find(d=>d.current).name;
  const result = text => waitFor(()=>evaluate(`document.querySelector(".storage-result")?.textContent.includes(${JSON.stringify(text)})`), text);
  await view("home");
  const original = await db();
  const game = white => post("games",{pgn:`[White "${white}"]\n[Black "Player"]\n[Result "*"]\n\n1. e4 c5 *`});
  assert.ok((await game("Before")).ok);
  assert.ok((await post("studies",{title:"Endgame technique",description_md:""})).ok);
  execFileSync("python3",["-c",`import os,sqlite3
with sqlite3.connect(os.environ["RBC_DB"]) as c:
 c.execute("INSERT OR REPLACE INTO explorer_cache(source,fen,body) VALUES('masters','fixture','{}')")`]);
  await destination("settings");
  await view("settings");
  await setField(".settings-jump",".storage-settings","change");
  await waitFor(()=>evaluate('document.querySelector(".storage-settings")?.open && !!document.querySelector(".make-backup")'),"storage missing");
  await click(".offline-toggle");
  await result("Network preference saved");
  assert.equal(await evaluate('fetch("/api/training/daily-puzzle",{method:"POST",headers:{"x-rbc":"1"}}).then(r=>r.status)'),503);
  assert.equal(await evaluate('fetch("/api/table",{method:"POST",headers:{"x-rbc":"1","Content-Type":"application/json"},body:JSON.stringify({action:"start",variant:"chess",ip:"192.168.52.10"})}).then(r=>r.json()).then(r=>r.error.includes("online mode"))'),true);
  assert.equal(await evaluate('fetch("/api/cloud-eval?fen=x").then(r=>r.status)'),503);
  assert.equal(await evaluate('fetch("/api/health").then(r=>r.ok)'),true);
  await click(".check-db");
  await result("integrity check passed");
  await click(".make-backup");
  await result("Backup created");
  const id=await evaluate('document.querySelector(".backup-row").dataset.backup');
  assert.match(id,/^[a-f0-9]{32}$/);
  await click(".verify-backup");
  await result("Checksum and integrity verified");
  await screenshot("backup");
  assert.ok((await game("After")).ok);
  await evaluate("window.confirm=()=>true");
  await click(".clear-explorer");
  await result("Cache cleared");
  assert.equal((await post("storage",{action:"inspect"})).data.explorer_entries,0);
  await click(".restore-backup");
  await setField(".restore-name",original);
  await click(".restore-confirm");
  await waitFor(()=>evaluate('!!document.querySelector(".storage-error").textContent'),"existing name was allowed");
  await setField(".restore-name","Recovered");
  await click(".restore-confirm");
  await result("Recovered copy ready");
  assert.equal(await db(),original);
  assert.equal((await get("health")).games,2);
  assert.ok((await post("databases/switch",{name:"Recovered"})).ok);
  assert.equal((await get("health")).games,1);
  assert.equal((await get("studies"))[0].title,"Endgame technique");
  assert.equal((await post("storage",{action:"inspect"})).data.explorer_entries,1);
  assert.equal((await get("games/1")).white,"Before");
  assert.ok((await post("databases/switch",{name:original})).ok);
  assert.equal((await get("health")).games,2);
  appendFileSync(join(process.env.RBC_DATA,"backups",id+".sqlite"),"corrupt fixture");
  for (const command of [{action:"verify",id},{action:"restore",id,name:"Broken"},{action:"restore",id:"../bad",name:"Unsafe"}]) {
    assert.equal((await post("storage",command)).ok,false);
  }
  assert.equal((await get("databases")).some(d=>["Broken","Unsafe"].includes(d.name)),false);
  await click(".offline-toggle");
  await result("Network preference saved");
  assert.equal((await post("storage",{action:"inspect"})).data.offline,false);
  console.log("RBC_STORAGE_RECOVERY_PASS");
}).catch(error=>{console.error(error);process.exitCode=1;});
