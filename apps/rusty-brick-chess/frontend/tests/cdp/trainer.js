const assert = require("node:assert/strict");
const { waitFor } = require("./browser");

// A layout change must not reconstruct the exercise, advance a move or grade it.
async function layouts({evaluate,click,screenshot},type) {
  const initial = ["guess","recall","chapter"].includes(type) ? "workspace" : "standard";
  const snapshot = () => evaluate(`(() => {
    const root = document.querySelector('.trainer-frame');
    const board = [...root.querySelectorAll('.board')].find(b=>b.offsetWidth);
    return {
      squares: [...board.querySelectorAll('[data-square]')].map(s=>s.getAttribute('aria-label')),
      score: [...root.querySelectorAll('.exercise-record,.practice-stats,.puzzle-feedback,.mine-said,.recall-answer')].map(e=>e.textContent)
    };
  })()`);
  const before=await snapshot();
  assert.equal(before.squares.length,64);
  assert.equal(await evaluate('document.querySelector(".trainer-frame").dataset.trainer'),initial);
  for(const layout of ["focus","standard","workspace",initial]){
    await evaluate(`(() => {const field=document.querySelector(".trainer-layout");field.value="${layout}";field.dispatchEvent(new Event("change",{bubbles:true}))})()`);
    await waitFor(()=>evaluate(`document.querySelector(".trainer-frame").dataset.trainer==="${layout}" && [...document.querySelectorAll(".exercise-stage .board")].some(b=>b.offsetWidth>200)`),"board not visible in "+layout,4000);
    assert.deepEqual(await snapshot(),before);
    assert.equal(await evaluate(`JSON.parse(localStorage.getItem("rbc.trainer.layouts")).${type}`),layout);
    if(layout==="focus")await screenshot(type+"-focus");
  }
}
module.exports={layouts};
