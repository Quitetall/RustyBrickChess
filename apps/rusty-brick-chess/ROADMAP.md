# RustyBrickChess roadmap

Last reviewed against `main` at the repository split (2026-12-23).

## Vision

RustyBrickChess (RBC) is a local, open-source chess workstation that anyone can install: play a
person on the same device, an engine or an AI model; import and search games; analyse with
Stockfish; build studies and run tournaments. It reaches models only through an OpenAI-compatible
API ([the seam](../../docs/contract/seam.md)), so it works with any provider.

The chess model, [KnightLM](https://github.com/Quitetall/KnightLM), is researched in its own repository. The end state:
KnightLM becomes the coach and opponent inside an RBC that people already use for its own sake.

## Where things stand

| Area | State | Where to read |
| --- | --- | --- |
| RBC app | Pre-release `v0.1.0-prealpha.6`; `prealpha.7` is drafted and waits for the owner to publish it. Linux AppImage, deb, rpm; Windows setup.exe, msi. Unsigned; only Linux tried by a person; no macOS build. Stockfish 19 bundled. | [Install](../../docs/app/running.md#install-a-release) |
| RBC interface (`main`) | UI v2 ("Deep water" look; three more in Settings). Home shows your recent games, puzzles from your mistakes and a study in progress. Play is one board-first screen (#94); finished games go to the Library. Game Review gives accuracy, move labels, an eval graph and key moments; with a model set up you can also ask the coach about a move. Analysis has engine lines that preview on hover and an explorer tab. Puzzles come from your games or Lichess. Openings and Library each have their own board. Study supports per-move comments, marks, saved arrows and guess-the-move. Text mode, the command bar (`/`) and the shortcut sheet (`?`) work from the keyboard. The new look, tabs and command bar are in `prealpha.6`; the rest comes with `prealpha.7`. | [Running RBC](../../docs/app/running.md) |
| Playing an AI | Built-in test bot works at once; the KnightLM model is opt-in (**Get the model**, about 1.4 GB). The published adapter plays at about random strength and does not chat. | [Playing an AI](../../docs/app/models.md#playing-an-ai-one-click-opponent) |
| KnightLM serving | `/v1/chat/completions` (play and coach, raw or constrained), `/v1/move`, `/v1/play`, and `knightlm-uci`. | [Seam](../../docs/contract/seam.md) |

## RBC: next

| Order | Work | Done when |
| --- | --- | --- |
| 1 | Publish `prealpha.7`, the finished UI v2. | The owner publishes the draft. |
| 2 | Playtest UI v2. | The owner's playtest notes are fixed or answered. |
| 3 | Release 0.2.0: an isolated browser gate against the packaged build ([#59](https://github.com/Quitetall/RustyBrickChess/issues/59)), then the tag. | All browser suites pass against the bundle; the owner pushes the tag. |
| later | Windows on a native host ([#60](https://github.com/Quitetall/RustyBrickChess/issues/60), [#63](https://github.com/Quitetall/RustyBrickChess/issues/63)); a macOS build (needs a runner or a Mac); signing if wanted; **Stop** during a provider stall ([#61](https://github.com/Quitetall/RustyBrickChess/issues/61)); opening-explorer latency (about 1.3 s on a million games). | Each has its own check in the linked issue. |

## Model connection: next

1. **Connect to any OpenAI-compatible server** and drop the bundled Python model runtime (`model/`,
   **Get the model**). Waits for PR #218, which changes the same code.
2. **A first real KnightLM game in RBC** ([#62](https://github.com/Quitetall/RustyBrickChess/issues/62)),
   once KnightLM has a model worth playing. KnightLM's own plan is in its repository.

## Owner decisions

- Licences: Lichess studies and broadcasts.
- ADR acceptance ([docs/adr](../../docs/adr/)).
- Release tags.
