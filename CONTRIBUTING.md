# Contributing

This is the one guide for working in this repository: setup, where things are, what to work on
and how to send a change.

RustyBrickChess (RBC) is a local chess app: play, analyse with Stockfish, keep a game database,
build studies. Rust server, Leptos (wasm) frontend, Tauri desktop shell. The chess rules
(`crates/notation`, `crates/core`, `crates/cli`) live here too.

The chess model research, [KnightLM](https://github.com/Quitetall/KnightLM), has its own
repository. The two share only `crates/contract` and an OpenAI-compatible API
([the seam](docs/contract/seam.md)). Where RBC is heading: [roadmap](apps/rusty-brick-chess/ROADMAP.md).

## Your first fifteen minutes

You need [rustup](https://rustup.rs) and Python 3.11+. Then get the command-line tools in one of two ways:

- **With [mise](https://mise.jdx.dev):** `mise install`, run inside the checkout, installs all of them at the versions in
  `mise.toml`. Your shell does not see them until you [activate mise](https://mise.jdx.dev/getting-started.html). Without
  that, put `mise exec --` in front of a command: `mise exec -- just check`.
- **By hand:** install [just](https://just.systems). `just doctor` then lists what else is missing and how to get it.

```sh
git clone https://github.com/Quitetall/RustyBrickChess && cd RustyBrickChess
just brief           # a tour: what each part is, recent work, open issues; `just brief app` for one area
just doctor          # what this machine has, and the command that fixes each gap
just check           # the fast checks CI runs
just                 # every other task
```

## Pick a path

| You want to work on | Code | Read first | Start with |
| --- | --- | --- | --- |
| **The bundled model server** | `model/serve/`, `apps/rusty-brick-chess/src/model_runtime/` | [the seam](docs/contract/seam.md), [models](docs/app/models.md) | the fake server (below) |
| **The chess rules** | `crates/notation`, `crates/core`, `crates/cli` | [graph text](docs/contract/graph-text.md), [modes and tools](docs/contract/modes-and-tools.md) | `just check` |
| **The chess app** | `apps/rusty-brick-chess/` | [running RBC](docs/app/running.md), [app reference](apps/rusty-brick-chess/README.md) | `./packaging/install.sh`, then `~/.local/bin/rusty-brick-chess --open` |

Data, training and evaluation are in [KnightLM](https://github.com/Quitetall/KnightLM). A change to
the rules reaches it as a new `knightlm-tools` wheel ([releasing](docs/app/releasing.md)).

### Python environments

The `model/` directory is the bundled model server only; it goes once RBC connects to any
OpenAI-compatible server instead. `just check` needs only the system `python3`; tests that need
torch skip there and say so.
[uv](https://docs.astral.sh/uv/) builds the full environment from `pyproject.toml` and the
locked versions in `uv.lock` (CPU-only torch, about 1 GB, about a minute):

```sh
uv sync --group ci            # .venv with torch, transformers, peft and the serving packages
just check-torch .venv/bin/python
uv run --group ci python -m model.serve.fake_server --port 8123   # or run anything in it
```

`uv sync --group serve` is the small set for the fake server alone. To add or bump a package,
edit `pyproject.toml` and run `uv lock`; if the package also ships with the app, change
`model/serve/requirements.txt` to the same version (`just check` compares them).

### Serving with no model

The real serving app runs over a fake predictor that answers with the first legal move, so the
whole HTTP contract works with no torch and no GPU:

```sh
uv sync --group serve
.venv/bin/python -m model.serve.fake_server --port 8123
```

Point RBC's **KnightLM server** provider at `http://127.0.0.1:8123/v1`, or post to
`/v1/chat/completions` yourself; the request shape is in [the seam](docs/contract/seam.md).

## Find work

| Work | Where | Good for |
| --- | --- | --- |
| Play a first KnightLM game in RBC and report what was clear and what was not | [#62](https://github.com/Quitetall/RustyBrickChess/issues/62) | anyone, 30 minutes |
| Try RBC from source on native Windows | [#63](https://github.com/Quitetall/RustyBrickChess/issues/63) | a Windows machine |
| Make **Stop** respond when a model provider stalls | [#61](https://github.com/Quitetall/RustyBrickChess/issues/61) | frontend |
| Isolate the RBC browser release gate | [#59](https://github.com/Quitetall/RustyBrickChess/issues/59) | QA |

Open work is in [GitHub Issues](https://github.com/Quitetall/RustyBrickChess/issues). To take one, say so on the issue
or open a draft pull request. An ordinary pull request needs no issue.

## Send a change

1. Branch from current `main`; one short-lived branch per change. Never push to `main`.
2. Open a draft pull request as soon as you push. Link the issue and list the checks
   you ran.
3. Run the checks that fit the change, and fix what they find on your branch.
4. Mark it ready when CI is green. A maintainer reviews and merges with a merge commit.

| Change touches | Run |
| --- | --- |
| Rust workspace, contract, model server code | `just check` (`just fix` formats Rust and Python and applies ruff's safe fixes) |
| Torch-dependent model server code | `just check-torch <venv python>` |
| RBC server or wasm frontend | `just check-apps` |
| Desktop shell | `just check-desktop` (Linux, Tauri libraries, a virtual display) |
| Docs | `python3 scripts/check_doc_links.py` and `typos` (`typos -w` fixes; chess notation is already ignored in `_typos.toml`) |
| A `Cargo.toml` | `just check-deps` (cargo-shear: unused or misplaced dependencies; `cargo shear --fix` removes them) |
| `Cargo.toml` or a `Cargo.lock` | `just deny` (licences, duplicate crates, sources and security advisories; see `deny.toml`) |
| A shell script or a GitHub workflow | `just check-scripts` (shellcheck, and zizmor for workflow security) |
| A release candidate | `just gate` (maintainers; needs Stockfish) |

CI runs on every push and pull request; these jobs must pass:

| Job | What it checks |
| --- | --- |
| `cpu` | `just check` with Stockfish, cargo-deny's licence, ban and source checks, `just check-scripts`, `just check-deps`, then `just check-apps` |
| `model-torch` | `just check-torch` with CPU torch installed; a skip for a missing dependency or an unbuilt binary fails |
| `desktop-shell` | lints and builds the Tauri shell, launches it under a virtual display |
| `secret-scan` | gitleaks over the full history |

The `advisories` workflow checks every lockfile against the RustSec database daily, and on a pull
request that changes a lockfile. A new advisory turns it red without blocking unrelated work.

## Rules of the road

- **No secrets in the tree**, its history, an issue or a fixture. Apps hold a reference to a key
  (an environment variable name or `keyring:<service>/<account>`), never the key. If a key is
  committed, rotate it first; rewriting history does not undo the leak. `just check-secrets` runs
  the same scan as CI.
- **No data in the tree.** Checkpoints, weights and databases go in a directory outside the
  checkout. The only bundled data is the small fixtures in `fixtures/`.
- **Keep docs current with the change**: a wire change updates [the seam](docs/contract/seam.md), and a
  change of direction updates the [roadmap](apps/rusty-brick-chess/ROADMAP.md) and the [README](README.md) together.
- Give commands that can hang a timeout, preserve unrelated edits, and do not rewrite published
  history.
