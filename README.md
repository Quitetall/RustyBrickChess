# RustyBrickChess (RBC)

A local chess workstation: import and search PGNs, analyze with Stockfish, build studies, and play
against a built-in test bot or any language model that speaks the OpenAI-compatible API.

**Status:** pre-alpha. Desktop installers for Linux and Windows are published as pre-releases
(unsigned; only Linux hand-tested). No macOS build.

The chess model research, [KnightLM](https://github.com/Quitetall/KnightLM), has its own
repository. The two share the wire contract in [`crates/contract`](crates/contract) and the
`/v1/chat/completions` endpoint ([the seam](docs/contract/seam.md)). RBC works with no KnightLM
present and with any provider. KnightLM takes the rules binary from this repository as the pinned
`knightlm-tools` wheel ([releasing](docs/app/releasing.md)).

## Where to go

| You want to | Go to |
| --- | --- |
| Embed the Leptos board in another app | [WASM board kit](apps/rusty-brick-chess/frontend/embed/README.md) |
| Use the chess app | [Get RBC](#get-rbc), just below |
| Work on RBC, with nothing but a checkout | [Contributing](CONTRIBUTING.md#your-first-fifteen-minutes) |
| Train or evaluate the chess model | [KnightLM](https://github.com/Quitetall/KnightLM) |
| See what comes next | [Roadmap](apps/rusty-brick-chess/ROADMAP.md) |
| Find any other page | [Documentation index](docs/README.md) |

## Get RBC

- **Installers:** take the newest **RustyBrickChess** entry on the
  [Releases page](https://github.com/Quitetall/RustyBrickChess/releases). GitHub's "Latest" badge may be on
  the `knightlm-tools` wheel, which is not the app.
  There is one file per system (Linux `.AppImage`, `.deb`, `.rpm`; Windows `-setup.exe`, `.msi`; Stockfish 19 is bundled).
  These builds are unsigned. Stop if Windows warns and report the alert. Do not use prealpha.10. Release process:
  [releasing](docs/app/releasing.md).
- **From source:** `./packaging/install.sh` on Linux, `.\packaging\run-rbc.ps1` on Windows. The
  prerequisites and every other way to run it (desktop shell, server from a checkout, environment
  variables) are in [Running RBC](docs/app/running.md).

The desktop app and the web server (`rusty-brick-chess`) are two ways to run the same app.
The interface on `main` has five destinations: Home, Play, Train (puzzles, openings, studies,
practice), Workbench (analysis, database, engines, tournaments, assistant, compare, stats) and
Settings. The published pre-releases still carry the older multi-tab interface.

**Play an AI:** open **Play**, choose **An AI model**, pick a colour and press **Start**. The built-in test
bot (random moves, canned chat, labelled as a test bot) works at once. The real KnightLM model
is opt-in: **Get the model** downloads a private Python, CPU packages and pinned weights (about
1.4 GB, about 2.4 GB on disk). It is weak and does not chat. See
[Playing an AI](docs/app/models.md#playing-an-ai-one-click-opponent).

## Build and check

`just check` runs the Rust workspace, the bundled model server's Python tests and the contract
and layering checks; `just check-apps` and `just check-desktop` cover the server, the wasm frontend and the
Tauri shell. See [CONTRIBUTING](CONTRIBUTING.md#send-a-change) for what CI runs.

## Documentation and contributing

- [Contributing](CONTRIBUTING.md): the one guide for setup, work and pull requests.
- [Documentation index](docs/README.md).
- [Roadmap](apps/rusty-brick-chess/ROADMAP.md): vision, current state and what comes next.

## License

RBC is released under the [GNU Affero General Public License, version 3](LICENSE).
See the [sound asset notices](apps/rusty-brick-chess/frontend/assets/sounds/COPYING.txt)
for the bundled Lichess sound themes.

## Credits

- [Project contributors](https://github.com/Quitetall/RustyBrickChess/graphs/contributors)
- [Lichess](https://lichess.org/) for game data and sound themes, including the
  sound work credited to Enigmahack in the bundled notices.
- [Stockfish](https://stockfishchess.org/) for the optional analysis engine.
- [Hugging Face TB](https://huggingface.co/HuggingFaceTB/SmolVLM-500M-Instruct)
  for the SmolVLM checkpoint used in the KnightLM pilot.
