# RustyBrickChess board kit

Serve the directory over HTTP(S) with JS modules and the WebAssembly MIME type
`application/wasm`. The included index.html demonstrates replay and a mating puzzle.
For another web app, keep index.js, styles.js, core.js and core_bg.wasm together.
Include index.d.ts for TypeScript. Preserve LICENSE and PIECES.txt. The kit uses
the repository's AGPL-3.0 license and the included piece artwork notices.

~~~html
<div id="board" style="max-width: 32rem"></div>
<script type="module">
  import { mountBoard } from "./widget/index.js";
  const host = document.querySelector("#board");
  host.addEventListener("rbc-change", ({detail: {state, events}}) => {
    console.log(state.fen, state.material, events);
  });
  const board = await mountBoard(host, {
    pgn: "1. e4 e5 2. Nf3 Nc6 *", controls: true, moves: true, theme: "look"
  });
  board.go(2);
  board.command({cmd: "arrow", from: "g1", to: "f3", color: "green"});
  // Call board.destroy() before removing the host.
</script>
~~~

Each host gets an independent Leptos owner and an open shadow root. Hosts may
contain other content. Only one board can be mounted per host. Mount is async,
subsequent calls are synchronous. Invalid moves, malformed FEN and commands
can throw. Use a modern browser allowing WebAssembly and shadow-root styles.
No server API, audio, AI, chess engine or application startup is needed.

## Interface v1

The module exports `API_VERSION` as the integer 1. Breaking changes to the documented host interface require a new major version. The generated core.js bindings are private.

- Start with one FEN or single-game PGN. PGN is a playable main line, not a
  lossless study editor. Standard chess is the default. For Chess960 supply
  `variant: "chess960"` and the starting FEN. The kit does not generate starts.
- Use `orientation` (white or black), `coordinates` (default true), `pieces`
  (e.g. cburnett or merida), and `theme` (green, blue, brown, look or custom).
  Custom squares use inherited CSS variables `--board-light` and `--board-dark`.
  Language changes board labels. The optional controls use English labels.
- `controls`, `moves` and `evaluation` independently enable navigation, the SAN
  strip and the evaluation bar. Feed a white-relative centipawn score with
  `setEvaluation(85)`, mate with `setEvaluation(null, 3)`, or clear with
  `setEvaluation()`. The host supplies the score for the displayed position.
- `state()` returns a snapshot. Ply zero is the start. Length counts half-moves.
  Moves covers the whole line. Legal moves are UCI. Material is White minus
  Black in piece points. Listen on the host for `rbc-change` on mount, board
  input and host commands. Events include move (uci, san, fen) and game_over
  (result, reason). Avoid sending an unconditional command from this listener.
- `play("Nf3")`, `play("g1f3")`, `go(0)`, `flip()`, `loadFen(text)`,
  `loadPgn(text)`. Playing from an earlier ply replaces the continuation.
  `readOnly: true` or `setReadOnly(true)` blocks player moves and drawing.
  Host commands and navigation remain available.
- Right-drag to draw, right-click to circle. Use `clearShapes()` to clear.
  Shapes stay across moves until cleared or a new line is loaded.
  `command({cmd:"set_pieces",pieces:"merida"})` and other low-level commands
  follow crates/brick-chess/src/command.rs.
- `export("fen")`, `export("pgn")`, `export("svg")`, `export("ascii")` and
  further formats in index.d.ts return strings. SVG includes annotations.
  SVG uses built-in palettes and cannot capture host CSS.
- `destroy()` releases the Leptos owner and removes only the mounted child.

## Build and test from source

Use the project's Rust toolchain with wasm32-unknown-unknown, Python 3 and
wasm-bindgen-cli matching the frontend Cargo.lock. From the frontend directory
run `./embed/build.sh /absolute/path/to/widget`. Serve the output on loopback.
With Chrome and Node available, run
`RBC_CDP_URL=http://127.0.0.1:18995/ node embed/test.cjs` against that preview.
The test uses the workstation's muted browser harness. The normal app build
leaves the embed feature off.
