# Documentation

RustyBrickChess (RBC) is the open-source chess workstation. KnightLM is one
small language model that learns to play chess and to talk about it. They meet at [the seam](model/seam.md).

| I want to… | Start here |
| --- | --- |
| Install RBC or open the app | [Running RBC](app/running.md) |
| Contribute: set up, pick a path, find work, open a pull request | [CONTRIBUTING](../CONTRIBUTING.md) |
| See what comes next | [App and model roadmap](../apps/rusty-brick-chess/ROADMAP.md) |
| Understand KnightLM and where it is going | [One model](model/one-model.md), then the [glossary](model/training-glossary.md) |
| Add a training experiment | [Add an experiment](../CONTRIBUTING.md#add-an-experiment), [arms](../arms/README.md) |
| Find a model package or command | [Model map and reading order](model/README.md) |
| Evaluate or serve a checkpoint | [scorecard](model/scorecard.md), [serving](model/serving.md) |
| See what trained before, and what it cost | [training gate](model/training-gate.md) |

## App reference

- [RBC developer reference](../apps/rusty-brick-chess/README.md) covers the API and desktop shell.
- [MCP](app/mcp.md) covers external tools and approvals. [Security](app/security.md) covers the trust boundaries.
- [Database migrations](app/migrations.md) covers schema upgrades and session recovery.

## Release and research evidence

- [Releasing](app/releasing.md) describes how a desktop pre-release is cut.
- [1.0 release notes](releases/release-notes-1.0.md) describe the feature set. The [release candidate](releases/release-candidate.md) records the checks for a specific build.
- [Benchmarks](releases/benchmarks.md) record measured performance and test conditions.
- [Burn and SmolVLM study](model/trackb-smolvlm-study.md) tracks backend parity. [Scaffold verification](model/history/verification.md) records the original fixture checks.

## Decisions

[`adr/`](adr/) holds the architecture decision records. Planning records from the OpenWarrant period
(Warrants, tickets, SPEC, SAS) were removed in the repository split; they are at tag `archive/pre-split`.
