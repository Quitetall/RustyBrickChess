// RBCUI-LIB-06/07. Chapter drafts, PGN annotations and drawings share a board.
const assert = require("node:assert/strict");
const { withBrowser, waitFor } = require("./browser");

withBrowser(async ({ evaluate, view, open, click, press, setField, drag, screenshot }) => {
  await view("home");
  const { study, id } = await evaluate(`(async () => {
    const json=async (url,method="GET",body)=>{
      const r=await fetch(url,{method,headers:{"content-type":"application/json"},body:body && JSON.stringify(body)});
      if (!r.ok) throw new Error(url+" "+r.status);
      return r.json();
    };
    const study=await json("/api/studies","POST",{title:"Open games",description_md:""});
    const chapters="/api/studies/"+study.id+"/chapters";
    for(const title of ["Centre control","Development"]) await json(chapters,"POST",{title,start_fen:""});
    const first=(await json(chapters))[0];
    const id=JSON.parse(first.board_ids_json||"[]")[0] || first.primary_board_id;
    const b=await json("/api/boards/"+id);
    await json("/api/boards/"+id,"PUT",{expected_revision:b.revision,content_json:JSON.stringify({
      notes_md:"Find the open files.",moves:["e4","e5","Nf3","Nc6"],
      annotations:[{ply:0,nag:"! += $87",comment:"Occupy the centre."}]
    })});
    return {study:study.id,id};
  })()`);
  const content = () => evaluate(`fetch("/api/boards/${id}").then(r=>r.json()).then(b=>JSON.parse(b.content_json))`);
  const field = sel => evaluate(`document.querySelector(${JSON.stringify(sel)})?.value`);
  const ready = sel => waitFor(() => evaluate(`!!document.querySelector(${JSON.stringify(sel)})`),sel);
  const chapter = async n => {
    await click(".chapter-row:nth-child("+n+")");
    await ready(".chapter-row:nth-child("+n+").selected");
  };
  await open("train","study");
  await ready(".study-row");
  await click(".study-row");
  await ready('.move-san[data-move-index="0"]');
  await click('.study-modes [data-mode="edit"]');
  await ready(".notes-editor");
  await setField(".notes-editor","Central tension");
  await evaluate('document.querySelector(".notes-editor").select();true');
  await press(".lesson-format button","Bold");
  assert.equal(await field(".notes-editor"),"**Central tension**");
  await chapter(2);
  await waitFor(async () => (await field(".notes-editor")) === "", "draft leaked");
  await setField(".notes-editor","Knights before bishops");
  await setField(".chapter-filter","tension");
  assert.equal(await evaluate('document.querySelectorAll(".chapter-row:not([hidden])").length'),1);
  await setField(".chapter-filter","");
  await chapter(1);
  await waitFor(async () => (await field(".notes-editor"))==="**Central tension**","draft lost");
  await click(".notes-save");
  await waitFor(() => evaluate(`fetch("/api/studies/${study}/chapters").then(r=>r.json()).then(rows=>rows[0].notes_md==="**Central tension**")`),"lesson not saved");
  await ready('.move-san[data-move-index="0"]');
  await click('[data-study-tab="moves"]');
  await click('.annotation-move[data-position="0"]');
  await waitFor(async () => (await field(".move-comment"))==="Find the open files.","starting note missing");
  await setField(".move-comment","Choose a central pawn.","change");
  await waitFor(async () => (await content()).notes_md==="Choose a central pawn.","intro not saved");
  await click('.move-san[data-move-index="0"]');
  await waitFor(async () => (await field(".move-comment"))==="Occupy the centre.","wrong ply");
  const marks = async () => (await content()).annotations[0].nag;
  await click('.move-glyphs [data-nag="!!"]');
  await waitFor(async () => (await marks())==="+= $87 !!","imported marks lost");
  await click(".note-undo");
  await waitFor(async () => (await marks())==="! += $87","undo lost marks");
  await click(".note-redo");
  await waitFor(async () => (await marks())==="+= $87 !!","redo lost marks");
  await drag(".study-board-slot","g8","f6",{button:"right"});
  const arrows = async () => (await content()).ply_shapes?.["1"]?.length || 0;
  await waitFor(async () => await arrows()===1,"arrow not saved");
  await click(".clear-diagram");
  await waitFor(async () => await arrows()===0,"clear did not save");
  await click(".note-undo");
  await waitFor(async () => await arrows()===1,"undo diagram failed");
  await setField(".annotation-search","diagram");
  assert.equal(await evaluate('document.querySelectorAll(".annotation-row").length'),1);
  await screenshot("annotations");
  const pgn=await evaluate(`fetch("/api/studies/${study}/pgn").then(r=>r.text())`);
  for(const expected of ["Choose a central pawn.","$14","$87","$3","Occupy the centre.","g8f6"]) assert.ok(pgn.includes(expected),pgn);
  await chapter(2);
  await waitFor(async () => (await field(".notes-editor"))==="Knights before bishops","second draft lost");
  await waitFor(() => evaluate('!document.querySelector(".move-san")'),"previous board still shown");
  await chapter(1);
  await ready('.move-san[data-move-index="0"]');
  await click('.study-modes [data-mode="read"]');
  await ready(".notes-preview b");
  assert.equal(await evaluate('document.querySelector(".notes-preview b").textContent'),"Central tension");
  await click('.move-san[data-move-index="0"]');
  await waitFor(() => evaluate('document.querySelector(".current-comment").textContent.includes("Occupy")'),"reading comment missing");
  assert.ok(await evaluate('document.querySelector(".note-undo").offsetParent===null'));
  await screenshot("reader");
  console.log("RBC_STUDY_ANNOTATIONS_PASS");
}).catch(error => {console.error(error);process.exitCode=1;});
