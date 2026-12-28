# Documentation

RustyBrickChess (RBC) is the open-source chess workstation. The chess model research,
[KnightLM](https://github.com/Quitetall/KnightLM), has its own repository; the two meet at [the seam](contract/seam.md).

| I want to… | Start here |
| --- | --- |
| Plan the next milestone | [Roadmap](roadmap.md) and [engineering checks](app/housekeeping.md) |
| Train and share exercises offline | [Daily training](app/training.md) |
| Install RBC or open the app | [Running RBC](app/running.md) |
| Contribute: set up, pick a path, find work, open a pull request | [CONTRIBUTING](../CONTRIBUTING.md) |
| See what comes next | [Roadmap](../apps/rusty-brick-chess/ROADMAP.md) |
| Understand the wire contract with a model | [The seam](contract/seam.md), [modes and tools](contract/modes-and-tools.md), [graph text](contract/graph-text.md) |
| Train, evaluate or serve the chess model | [KnightLM](https://github.com/Quitetall/KnightLM) |

## App reference

- [RBC developer reference](../apps/rusty-brick-chess/README.md) covers the API and desktop shell.
- [MCP](app/mcp.md) covers external tools and approvals. [Security](app/security.md) covers the trust boundaries.
- [Database migrations](app/migrations.md) covers schema upgrades and session recovery.

## Release evidence

- [Releasing](app/releasing.md) describes how a desktop pre-release is cut.
- [1.0 release notes](releases/release-notes-1.0.md) describe the feature set. The [release candidate](releases/release-candidate.md) records the checks for a specific build.
- [Benchmarks](releases/benchmarks.md) record measured performance and test conditions.

## Decisions

[`adr/`](adr/) holds the architecture decision records. Planning records from the OpenWarrant period
(Warrants, tickets, SPEC, SAS) were removed in the repository split; they are at tag `archive/pre-split`.
