# RustyBrickChess roadmap

Use this page for product order. See [screen ownership](app/ui-redesign/screens.md), the [60 acceptance rows](app/ui-redesign/plan.md) and [engineering checks](app/housekeeping.md). Dated verification notes describe only their named builds.

P0 through P2.1 are the baseline on main at 2098ad5e. P2.2 is under review in [#233](https://github.com/Quitetall/RustyBrickChess/pull/233). H1 is stacked on it in [#234](https://github.com/Quitetall/RustyBrickChess/pull/234). The [training branch](https://github.com/Quitetall/RustyBrickChess/pull/236) builds on [H1 follow-up](https://github.com/Quitetall/RustyBrickChess/pull/235). See [daily training](app/training.md) and [research and competition](app/research.md) for implemented behavior. A passing ledger does not publish a release.

## H1 before mixed sessions

| Work | Acceptance |
| --- | --- |
| 1. Repository | Refresh main safely, review dependency batches, preserve prototype work, approve P2.2 separately |
| 2. Modules | Split Train, Settings, Review, Library, assistant and state by responsibility |
| 3. Training | One dashboard, consistent eligibility, schedule boundaries and switch protection |
| 4. Components | Shared feedback, profile fields, spacing and focus styles |
| 5. Persistence | Read-only health, migration interruption, backup recovery with exercises |
| 6. Engines | Common resolution, independent defaults, resource release and cache identity |
| 7. Qualification | Muted offline and provider lanes, all 60 rows bound to a candidate |
| 8. Baselines | Record fixture startup, Train rendering and synthetic library timings |
| 9. Interaction | Check narrow and wide layouts, keyboard, language, empty and error states |
| 10. Release | Reproducible commands, ownership, retention and review of platform receipts |

## Product sequence

| Item | Scope |
| --- | --- |
| P0.1 | Shared board toolbar, overflow menu and position actions |
| P0.2 | Workspace chrome, sidebar and drawer consolidation |
| P0.3 | Analysis and Review restructuring |
| P0.4 | Shared opening explorer implementation |
| P0.5 | Workbench reduction from nine cards to six |
| P0.6 | Home consolidation and removal of duplicate solver |
| P0.7 | Trainer feedback and layout simplification |
| P0.8 | Study reading, practice and editing separation |
| P0.9 | Library navigation and management consolidation |
| P0.10 | Dedicated engine manager and Settings cleanup |
| P0.11 | Optional AI navigation and unified Coach entry points |
| P0.12 | Responsive, accessibility and native-window polish |
| P1.1 | Universal position and document handoff contract |
| P1.2 | Engine registry and named profiles |
| P1.3 | Engine scheduling, cancellation and resource limits |
| P1.4 | Persistent analysis cache and background job queue |
| P1.5 | Advanced analysis workspace |
| P1.6 | Interactive deterministic game review |
| P1.7 | Large database browsing and bulk game management |
| P1.8 | Repertoire tree and transposition-aware editing |
| P1.9 | Unified study authoring and annotation tools |
| P1.10 | Settings, storage, backup and recovery |
| P2.1 | Automatic mistake extraction and exercise generation |
| P2.2 | Shared spaced-repetition scheduler |
| P2.3 | Daily training plans and mixed sessions |
| P2.4 | Endgame and tablebase trainer |
| P2.5 | Calculation, visualization and tactical exercises |
| P2.6 | Personal performance analytics |
| P2.7 | Opening weakness and repertoire gap identification |
| P2.8 | Interactive study and lesson authoring |
| P2.9 | Offline content and exercise packs |
| P3.1 | Opponent preparation |
| P3.2 | Advanced position and structure search |
| P3.3 | Opening novelty and reference-game research |
| P3.4 | Full UCI engine tournaments |
| P3.5 | Configurable tournament formats and adjudication |
| P3.6 | Engine benchmark suites and statistical testing |
| P3.7 | Multi-board spectating |
| P3.8 | Advanced file interoperability |
| P3.9 | Tournament and research reporting |
| P4.1 | LAN and multiplayer. |
| P4.2 | Electronic chessboards. |
| P4.3 | Additional chess variants. |
| P4.4 | Plugin architecture. |
| P4.5 | Synchronization between devices. |
| P4.6 | Shared studies and collaboration. |
| P4.7 | Optional content downloads. |
| P4.8 | KnightLM integration. |
| P4.9 | LAMU integration. |
| P4.10 | AI-assisted research, coaching and lesson generation. |

## Boundaries

See [Chess tables and optional extensions](app/table.md) for the P4 workflows and limits.

The local chess workflow includes play, engine review, study, practice, database work and recovery. Each must work with no accounts, remote connections, model weights or AI process. Preserve the [optional model contract](contract/seam.md) across releases. RBC owns chess state and permissions. KnightLM owns model research. LAMU supplies optional inference. No model install or provider enrollment belongs in first-run chess setup.
