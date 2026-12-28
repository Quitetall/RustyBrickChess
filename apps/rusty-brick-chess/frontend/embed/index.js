import init, { BoardHandle } from "./core.js";
import { css } from "./styles.js";

export const API_VERSION = 1;
const mounted = new WeakSet();
let ready;
function validate(variant, orientation) {
  if (variant !== undefined && !["standard", "chess960"].includes(variant))
    throw new Error("Expected standard or chess960");
  if (orientation !== undefined && !["white", "black"].includes(orientation))
    throw new Error("Expected white or black");
}

export async function mountBoard(container, options = {}) {
  if (!(container instanceof HTMLElement)) throw new TypeError("Expected a host element");
  if (options.fen && options.pgn) throw new Error("Supply either FEN or PGN");
  validate(options.variant, options.orientation);
  await (ready ??= init().catch((err) => {
    ready = undefined;
    throw err;
  }));
  if (mounted.has(container)) throw new Error("Board already mounted");
  const host = document.createElement("div");
  const root = host.attachShadow({ mode: "open" });
  function add(parent, tag, text = "") {
    const el = document.createElement(tag);
    el.textContent = text;
    parent.append(el);
    return el;
  }
  add(root, "style", css);
  const surface = add(root, "div");
  if (!options.evaluation) surface.className = "plain";
  const rail = options.moves && add(root, "div");
  if (rail) rail.className = "moves";
  const tools = options.controls && add(root, "nav");
  const buttons = [];
  function button(parent, label, title, action) {
    const el = add(parent, "button", label);
    el.type = "button";
    el.title = title;
    el.setAttribute("aria-label", title);
    el.onclick = action;
    return el;
  }
  function current() {
    if (!raw) throw new Error("Board was destroyed");
    return raw;
  }
  function refresh(events) {
    const state = api.state();
    if (tools) {
      buttons[0].disabled = buttons[1].disabled = state.ply === 0;
      buttons[2].disabled = buttons[3].disabled = state.ply === state.length;
    }
    if (rail) {
      const [, turn, , , , number] = state.start.split(" ");
      const first = 2 * (Number(number || 1) - 1) + Number(turn === "b");
      state.moves.forEach((move, i) => {
        const n = first + i;
        const prefix = n % 2 ? (i === 0 ? Math.floor(n / 2) + 1 + "…" : "") : n / 2 + 1 + ". ";
        const item = rail.children[i] || button(rail, "", "", () => api.go(i + 1));
        item.textContent = item.title = prefix + move;
        item.setAttribute("aria-label", item.title);
        item.setAttribute("aria-current", String(i + 1 === state.ply));
      });
      while (rail.children.length > state.moves.length) rail.lastChild.remove();
      const active = rail.children[state.ply - 1];
      rail.scrollLeft = active ? active.offsetLeft - rail.clientWidth / 2 : 0;
    }
    container.dispatchEvent(new CustomEvent("rbc-change", { detail: { state, events } }));
  }
  const api = {
    state: () => JSON.parse(current().snapshot()),
    command(cmd) {
      if (cmd.cmd === "export") return api.export(cmd.format);
      if (cmd.cmd === "set_variant") validate(cmd.variant);
      if (cmd.cmd === "orient") validate(undefined, cmd.color);
      const events = JSON.parse(current().dispatch(JSON.stringify(cmd)));
      refresh(events);
      return events;
    },
    play: (move) =>
      api.command(
        /^[a-h][1-8][a-h][1-8][qrbn]?$/.test(move)
          ? { cmd: "play", uci: move }
          : { cmd: "play", san: move },
      ),
    go: (index) => api.command({ cmd: "goto", index }),
    flip: () => api.command({ cmd: "flip" }),
    loadFen: (fen) => api.command({ cmd: "load_fen", fen }),
    loadPgn: (pgn) => api.command({ cmd: "load_pgn", pgn }),
    export: (format) => current().export(format),
    setReadOnly(value) {
      current().lock(Boolean(value));
      refresh([]);
    },
    setEvaluation(cp, mate) {
      current().evaluate(cp, mate);
    },
    clearShapes() {
      current().clear();
      refresh([]);
    },
    destroy() {
      if (!raw) return;
      raw.free();
      raw = null;
      mounted.delete(container);
      host.remove();
    },
  };
  if (tools) {
    tools.setAttribute("aria-label", "Board controls");
    for (const [label, title, action] of [
      ["⇤", "First move", () => api.go(0)],
      ["←", "Previous move", () => api.go(api.state().ply - 1)],
      ["→", "Next move", () => api.go(api.state().ply + 1)],
      ["⇥", "Last move", () => api.go(api.state().length)],
      ["⇅", "Flip board", api.flip],
    ])
      buttons.push(button(tools, label, title, action));
  }
  let raw;
  // Leptos delegates events at document level. Deliver after the Rust callback
  // unwinds, allowing a listener to dispose its own board safely.
  const pending = [];
  function notify(event) {
    pending.push(JSON.parse(event));
    if (pending.length === 1)
      queueMicrotask(() => {
        if (raw) refresh(pending.splice(0));
      });
  }
  container.append(host);
  try {
    raw = new BoardHandle(surface, JSON.stringify(options), notify);
    mounted.add(container);
    refresh([]);
    return api;
  } catch (err) {
    api.destroy();
    host.remove();
    throw err;
  }
}
