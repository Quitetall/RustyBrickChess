"use strict";
const $ = (id) => document.getElementById(id);
const host = location.pathname === "/table",
  token = location.hash.slice(1);
let database = "";
let chapters = [],
  cursor = [0, 0],
  following = true,
  studyKey = "";
let state = null,
  flipped = false,
  selected = "",
  pending = false,
  reader = null,
  port = null;
let marks = [],
  extensions = [];
const glyph = { k: "♚", q: "♛", r: "♜", b: "♝", n: "♞", p: "♟" };
const error = (e) => {
  $("error").textContent = e.message || String(e);
};
async function call(path, data) {
  const response = await fetch(path, {
    method: data ? "POST" : "GET",
    headers: {
      "Content-Type": "application/json",
      "x-rbc": "1",
      ...(database && path.startsWith("/api/table/")
        ? { "x-rbc-database": database }
        : {}),
      ...(!host ? { Authorization: "Bearer " + token } : {}),
    },
    body: data ? JSON.stringify(data) : undefined,
    cache: "no-store",
    signal: AbortSignal.timeout(15000),
  });
  const body = await response.json().catch(() => null);
  if (!response.ok)
    throw Error(body?.error || "Connection failed (" + response.status + ")");
  return body;
}
function download(file, text) {
  const a = document.createElement("a");
  a.href = URL.createObjectURL(new Blob([text], { type: "text/plain" }));
  a.download = file;
  a.click();
  setTimeout(() => URL.revokeObjectURL(a.href), 2000);
}
function button(parent, label, action) {
  const b = document.createElement("button");
  b.textContent = label;
  b.onclick = action;
  parent.append(b);
  return b;
}
function pieces(fen) {
  const board = {},
    rows = fen.split(/[ \[]/)[0].replaceAll("~", "").split("/");
  rows.forEach((row, i) => {
    let file = 0;
    for (const c of row) {
      if (+c) file += +c;
      else board["abcdefgh"[file++] + (8 - i)] = c;
    }
  });
  return board;
}
function canPlay() {
  return (
    state &&
    state.result === "*" &&
    (state.seat === 3 || state.seat === state.turn)
  );
}
function paint() {
  const fen = state?.fen || "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR",
    p = pieces(fen);
  const board = $("board"),
    focus = document.activeElement?.dataset.square;
  board.replaceChildren();
  $("pocket").replaceChildren();
  for (let i = 0; i < 64; i++) {
    const n = flipped ? 63 - i : i,
      sq = "abcdefgh"[n % 8] + (8 - Math.floor(n / 8)),
      c = p[sq];
    const b = button(board, c ? glyph[c.toLowerCase()] : "", () => pick(sq));
    b.dataset.square = sq;
    b.setAttribute("aria-label", sq + " " + (c || ""));
    b.classList.toggle("dark", !!(((n % 8) + Math.floor(n / 8)) % 2));
    b.classList.toggle("white", !!c && c === c.toUpperCase());
    b.classList.toggle("picked", selected === sq);
    b.classList.toggle("last", !!state?.last.includes(sq));
    b.classList.toggle(
      "target",
      !!selected && state.legal.some((m) => m.startsWith(selected + sq)),
    );
    b.classList.toggle("mark", marks.includes(sq));
    if (sq === focus) b.focus({ preventScroll: true });
  }
  for (const m of new Set(
    (state?.legal || []).filter((m) => m[1] === "@").map((m) => m.slice(0, 2)),
  )) {
    button($("pocket"), m, () => {
      if (canPlay()) {
        selected = m;
        paint();
      }
    });
  }
}
function pick(sq) {
  if (!canPlay() || pending) return;
  $("promote").replaceChildren();
  if (selected) {
    const possible = state.legal.filter((m) => m.startsWith(selected + sq));
    if (possible.length === 1) return send("move", possible[0]);
    if (possible.length > 1) {
      for (const m of possible)
        button($("promote"), m.at(-1).toUpperCase(), () => send("move", m));
      return;
    }
  }
  selected =
    selected !== sq && state.legal.some((m) => m.startsWith(sq)) ? sq : "";
  paint();
}
function render(old) {
  $("setup").hidden = !host || !!state;
  $("active").hidden = !state;
  if (!state) {
    if (reader) disconnect();
    $("invite").value = $("watch").value = "";
    $("turn").textContent = "";
    $("role").textContent = "";
    $("variant").textContent = "Chess table";
    selected = "";
    paint();
    return;
  }
  if (old?.id !== state.id) {
    if (reader) disconnect();
    flipped = state.seat === 1;
    marks = [];
  }
  const changed = old?.id !== state.id || old?.revision !== state.revision;
  $("variant").textContent = Array.from($("rules").options).find(
    (o) => o.value === state.variant,
  )?.textContent;
  $("turn").textContent =
    state.result === "*"
      ? ["White to move", "Black to move"][state.turn]
      : state.result;
  $("role").textContent = ["White", "Black", "Spectating", "Both sides"][
    state.seat
  ];
  $("move-form").hidden = $("hardware").hidden =
    state.seat === 2 || state.result !== "*";
  $("uci").disabled = !canPlay();
  $("draw").hidden = $("resign").hidden = $("move-form").hidden;
  $("draw").textContent =
    state.draw == null
      ? "Offer draw"
      : state.draw === state.seat
        ? "Withdraw offer"
        : "Accept draw";
  $("sync-label").hidden = !host || !!state.invite;
  $("invites").hidden = !state.invite;
  for (const name of ["invite", "watch"])
    if ($(name).value !== (state[name] || ""))
      $(name).value = state[name] || "";
  if (changed) {
    selected = "";
    $("promote").replaceChildren();
    $("fen").value = state.fen;
    $("moves").textContent = state.pgn.split("\n\n").at(-1);
    $("moves").scrollTop = $("moves").scrollHeight;
    paint();
  }
  $("shared").textContent = state.shared
    ? "Shared study · revision " + state.version
    : "No study shared";
  $("pull").hidden = !state.shared;
  $("note-form").hidden = !state.shared || state.seat === 2;
  $("save-notes").hidden = !host || !state.shared;
  const generation = state.id + "/" + state.generation;
  if (generation !== studyKey) {
    studyKey = generation;
    chapters = [];
    cursor = [0, 0];
    following = true;
    $("study-view").hidden = true;
    if (state.shared) queueMicrotask(() => send("pull"));
  }
  if (state.chapters) {
    chapters = state.chapters;
    $("chapter").replaceChildren();
    chapters.forEach((c, i) =>
      $("chapter").add(new Option(i + 1 + ". " + c.title, i)),
    );
  }
  if (following) cursor = state.cursor.slice();
  if (chapters.length && state.shared) diagram();
  if (old?.version !== state.version || old?.id !== state.id) {
    $("notes").replaceChildren();
    for (const note of state.notes) {
      const li = document.createElement("li");
      li.textContent = note;
      $("notes").append(li);
    }
  }
}
async function send(action, text = "", extra = {}) {
  const from = state?.id,
    rev = state?.revision,
    versionAtClick = state?.version;
  if (pending) {
    if (action === "read") return;
    while (pending) await new Promise((resolve) => setTimeout(resolve, 30));
    if (
      from !== state?.id ||
      rev !== state?.revision ||
      versionAtClick !== state?.version
    ) {
      error("Position changed. Try again.");
      return;
    }
  }
  pending = true;
  if (action !== "read") $("error").textContent = "";
  try {
    const old = state;
    const version = ["note", "share", "present"].includes(action)
      ? state?.version
      : state?.revision;
    const reply = await call(host ? "/api/table" : "/turn", {
      action,
      text,
      revision: version,
      id: state?.id || "",
      ...extra,
    });
    if (action === "snapshot") return reply;
    state = reply;
    render(old);
    if (action !== "read" || !old)
      $("connection").textContent = host ? "Local host" : "Connected";
    if (action === "start") $("invites").open = !!state.invite;
    return state;
  } catch (e) {
    error(e);
    if (action === "read") $("connection").textContent = "Disconnected";
  } finally {
    pending = false;
  }
}
function diagram() {
  const ch = chapters[cursor[0]];
  if (!ch) return;
  $("study-view").hidden = false;
  $("chapter").value = String(cursor[0]);
  $("present").hidden = !host;
  $("prev").disabled = cursor[1] === 0;
  $("next").disabled = cursor[1] + 1 === ch.frames.length;
  $("ply").textContent =
    cursor[1] +
    " / " +
    (ch.frames.length - 1) +
    " · " +
    (ch.moves?.[cursor[1] - 1] || "");
  $("follow").textContent = following
    ? "Following presenter"
    : "Follow presenter";
  const board = pieces(ch.frames[cursor[1]]);
  $("diagram").replaceChildren();
  for (let i = 0; i < 64; i++) {
    const square = "abcdefgh"[i % 8] + (8 - Math.floor(i / 8)),
      piece = board[square],
      el = document.createElement("span");
    el.classList.toggle("white", !!piece && piece === piece.toUpperCase());
    el.classList.toggle("dark", !!(((i % 8) + Math.floor(i / 8)) % 2));
    el.textContent = piece ? glyph[piece.toLowerCase()] : "";
    $("diagram").append(el);
  }
}
$("chapter").onchange = () => {
  following = false;
  cursor = [+$("chapter").value, 0];
  diagram();
};
$("prev").onclick = () => {
  following = false;
  cursor[1]--;
  diagram();
};
$("next").onclick = () => {
  following = false;
  cursor[1]++;
  diagram();
};
$("follow").onclick = () => {
  following = true;
  cursor = state.cursor.slice();
  diagram();
};
$("present").onclick = async () => {
  if (await send("present", "", { cursor: cursor.slice() })) following = true;
};
$("snapshot").onclick = async () => {
  const data = await send("snapshot");
  if (data) download("table.rbc.json", JSON.stringify(data));
};
$("sync").onchange = async () => {
  try {
    const file = $("sync").files[0];
    if (!file || file.size > 1000000)
      throw Error("Select a snapshot under 1 MB");
    const snapshot = JSON.parse(await file.text());
    if (confirm("Apply only compatible moves and notes from this snapshot?"))
      await send("sync", "", { snapshot, study_revision: state.version });
  } catch (e) {
    error(e);
  } finally {
    $("sync").value = "";
  }
};
$("restore").onchange = async () => {
  try {
    const file = $("restore").files[0];
    if (!file || file.size > 1000000)
      throw Error("Select a device snapshot under 1 MB");
    await send("restore", "", { snapshot: JSON.parse(await file.text()) });
  } catch (e) {
    error(e);
  } finally {
    $("restore").value = "";
  }
};
$("mode").onchange = () => {
  $("lan").hidden = !$("mode").value;
};
$("back").hidden = !host;
$("invite").onfocus = $("watch").onfocus = (e) => e.target.select();
$("create").onclick = () => {
  const ip = $("mode").value ? $("address").value.trim() : "";
  if ($("mode").value && !ip) return error("Enter the LAN address first.");
  send("start", $("start").value.trim(), {
    ip,
    variant: $("rules").value,
    seat: +$("side").value,
  });
};
$("flip").onclick = () => {
  flipped = !flipped;
  paint();
};
$("move-form").onsubmit = async (e) => {
  e.preventDefault();
  if (await send("move", $("uci").value)) $("uci").value = "";
};
$("resign").onclick = () => {
  if (confirm("Resign this game?")) send("resign");
};
$("draw").onclick = () =>
  send(state.draw === state.seat ? "withdraw" : "draw", "", {
    seat: state.seat === 3 && state.draw != null ? 1 - state.draw : undefined,
  });
$("download").onclick = () => download("table.pgn", state.pgn);
$("close").onclick = async () => {
  if (confirm("Close table and discard the live game and shared notes?")) {
    await disconnect();
    await send("stop");
  }
};
for (const id of ["invite", "watch", "fen"])
  $(id).onclick = () => $(id).select();
async function scan(line) {
  const input = line.trim();
  if (
    !input ||
    input.length > 512 ||
    !state ||
    input.split(" ")[0] === state.fen.split(" ")[0]
  )
    return;
  const answer = await send(input.includes("/") ? "sensor" : "move", input);
  $("device").textContent = answer
    ? "Accepted " + answer.last
    : "Check board and rescan";
}
$("sensor-form").onsubmit = (e) => {
  e.preventDefault();
  scan($("sensor").value);
  $("sensor").value = "";
};
async function disconnect() {
  if (reader) await reader.cancel().catch(error);
}
$("serial").hidden = !navigator.serial;
$("serial").onclick = async () => {
  if (reader) return disconnect();
  if (port) return;
  try {
    port = await navigator.serial.requestPort();
    await port.open({ baudRate: 115200 });
    reader = port.readable.getReader();
    $("serial").textContent = "Disconnect";
    const decode = new TextDecoder();
    let pendingLine = "";
    while (true) {
      const { value, done } = await reader.read();
      if (done) break;
      pendingLine += decode.decode(value, { stream: true });
      const lines = pendingLine.split("\n");
      pendingLine = lines.pop();
      if (pendingLine.length > 512) throw Error("Board sent an oversized line");
      for (const line of lines) await scan(line);
    }
  } catch (e) {
    error(e);
  } finally {
    reader?.releaseLock();
    reader = null;
    if (port) await port.close().catch(error);
    port = null;
    $("serial").textContent = "Connect serial";
  }
};
$("pull").onclick = async () => {
  const r = await send("pull");
  if (r?.study) download("shared.pgn", r.study);
};
$("note-form").onsubmit = async (e) => {
  e.preventDefault();
  if (await send("note", $("note").value)) $("note").value = "";
};
if (host) {
  for (const id of ["close", "save", "publish", "plugins"])
    $(id).hidden = false;
  $("save").onclick = async () => {
    try {
      const r = await call("/api/table/library", {
        action: "save",
        id: state.id,
        revision: state.revision,
        text: state.pgn,
      });
      $("connection").textContent = "Saved game #" + r.id;
    } catch (e) {
      error(e);
    }
  };
  const studies = $("studies");
  call("/api/databases")
    .then((list) => {
      const active = list.find((d) => d.current);
      if (!active) throw Error("Open a library to save or share");
      database = encodeURIComponent(active.path).replace(
        /[!'()*]/g,
        (c) => "%" + c.charCodeAt(0).toString(16).toUpperCase(),
      );
      return call("/api/table/library", { action: "list" });
    })
    .then((list) => list.forEach((s) => studies.add(new Option(s.title, s.id))))
    .catch(error);
  $("share").onclick = async () => {
    try {
      if (!studies.value)
        throw Error("Create a study in the workstation first.");
      const pgn = await call("/api/table/library", {
        action: "study",
        text: studies.value,
      });
      if (
        confirm(
          "Share this study with all invited seats and reset table notes?",
        )
      )
        await send("share", pgn);
    } catch (e) {
      error(e);
    }
  };
  $("unshare").onclick = () => {
    if (confirm("Remove the shared study and its notes?")) send("share");
  };
  $("save-notes").onclick = async () => {
    try {
      const r = await send("pull");
      if (!r?.study) return;
      const saved = await call("/api/table/library", {
        action: "copy",
        text: r.study,
        snapshot: r.notes,
      });
      $("connection").textContent = "Saved " + saved.chapters + " chapters";
    } catch (e) {
      error(e);
    }
  };
  const sample = {
    version: 1,
    name: "Centre",
    actions: [
      { label: "Mark centre", mark: ["d4", "d5", "e4", "e5"] },
      { label: "King pawn", move: "e2e4" },
      { label: "Centre count", count: ["d4", "d5", "e4", "e5"] },
    ],
  };
  $("sample").onclick = () =>
    download("centre.rbc-extension.json", JSON.stringify(sample, null, 2));
  function install(spec) {
    if (
      spec.version !== 1 ||
      typeof spec.name !== "string" ||
      !Array.isArray(spec.actions) ||
      spec.actions.length > 20 ||
      !spec.actions.length
    )
      throw Error("Invalid extension");
    const squares = (a) =>
      Array.isArray(a) &&
      a.length <= 64 &&
      a.every((s) => typeof s === "string" && /^[a-h][1-8]$/.test(s));
    for (const a of spec.actions) {
      if (
        Object.keys(a).length !== 2 ||
        typeof a.label !== "string" ||
        a.label.length > 60 ||
        !(
          squares(a.mark) ||
          squares(a.count) ||
          (typeof a.move === "string" &&
            /^[a-h][1-8][a-h][1-8][qrbn]?$/.test(a.move))
        )
      )
        throw Error("Unsupported extension action");
    }
    extensions = spec.actions;
    const box = $("extensions");
    box.replaceChildren();
    box.textContent = spec.name;
    for (const a of extensions)
      button(box, a.label, () => {
        if (Array.isArray(a.mark)) {
          marks = a.mark;
          paint();
        } else if (Array.isArray(a.count))
          $("plugin-result").textContent =
            a.label +
            " · " +
            a.count.filter((s) => pieces(state.fen)[s]).length;
        else if (confirm("Play " + a.move + "?")) send("move", a.move);
      });
    button(box, "Remove", () => {
      localStorage.removeItem("rbc.table.extension");
      marks = [];
      extensions = [];
      box.replaceChildren();
      paint();
    });
  }
  $("plugin").onchange = async () => {
    try {
      const file = $("plugin").files[0];
      if (!file || file.size > 32768)
        throw Error("Select a JSON extension under 32 KiB");
      const spec = JSON.parse(await file.text());
      install(spec);
      localStorage.setItem("rbc.table.extension", JSON.stringify(spec));
    } catch (e) {
      error(e);
    }
  };
  try {
    const stored = localStorage.getItem("rbc.table.extension");
    if (stored) install(JSON.parse(stored));
  } catch (e) {
    error(e);
  }
}
send("read");
setInterval(() => {
  if (!document.hidden) send("read");
}, 1500);
