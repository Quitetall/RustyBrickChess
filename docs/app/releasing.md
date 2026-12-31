# Releasing a desktop pre-release

Releases are cut by a human. Nothing publishes itself. This describes what
`.github/workflows/release.yml` does today.

## Steps

1. **Merge to `main` first.** The workflow builds whatever the tag points at. Check that the
   version in `apps/rusty-brick-chess/src-tauri/tauri.conf.json` is what you want (installer file
   names carry it: the `v0.1.0-prealpha.4` assets are named `0.1.0`).
2. **A human pushes a tag** matching `v*`, for example `v0.1.0-prealpha.5`. A tag containing `-`
   is marked a pre-release. (The workflow can also be started by hand with `workflow_dispatch`.)
3. **The workflow builds drafts.** It runs one `bundle` job per platform: `ubuntu-22.04`,
   `macos-14` and `windows-2022`. Each builds the frontend, downloads and checks the pinned
   Stockfish 19 (`scripts/fetch_bundled_stockfish.sh`, smoke-tested with `uci`), then
   builds installers for a **draft** release. Windows uses the pinned Tauri CLI and the
   Defender check below. Other platforms use `tauri-action`.
4. **Verify the assets.** Linux: `.AppImage`, `.deb`, `.rpm`, and `rusty-brick-chess-web-linux-x64.tar.gz` (the web server; the `web` job attaches it). Windows: `-setup.exe`, `.msi`.
   Compare against the previous release (`gh release view <tag> --json assets`).
   `python3 scripts/check_release.py <tag> --deep` does steps 3 to 5 in one go: the tag is on
   `main`, the pre-release flag matches the tag, every job passed (macOS is a known WARN),
   every asset is there, the `.deb`'s Stockfish answers `uci`, the web tarball serves its page
   and `/api/health`, and the notes are no longer the generic draft. It changes nothing.
5. **Edit the notes.** The draft body is generic. State what changed, and keep the honest
   limits true for this build (see below).
6. **Publish the draft** (GitHub UI, or `gh release edit <tag> --draft=false`).

## Windows release hold and screening

Keep prealpha.10 withdrawn. Defender reported Wacatac.B!ml on its setup file.
The report is unresolved. Keep the hash hold in `scripts/windows_screen.py` until
the exact file has been reviewed. Signing establishes publisher identity. It cannot
clear a malware alert. Never advise a user to ignore either kind of warning.

For both club and regular builds, require a successful Defender scan on a Windows
host with updated definitions before sharing. The scanner checks Stockfish, the desktop
binary and each installer. It stops on missing files, stale signatures, scan failure
or changed bytes. Native tests rescan downloaded packages before execution. A runner
without working Defender blocks delivery. Use a clean Windows host with Defender
enabled for verification if the hosted runner lacks it.

Compare the commit and every installer SHA-256 in `windows-defender.json` with the
tag commit and actual release assets. Keep the receipt alongside club build evidence.
Do not promote older artifacts without that evidence. The automated hash hold also
applies to renamed files. A clean scan covers only that engine and definition set.
For an unexpected alert, pause distribution, retain the hash and build receipts,
and request [Microsoft review](https://www.microsoft.com/en-us/wdsi/filesubmission)
with approval before sharing a sample.

## Known gaps

- **No macOS build.** GitHub assigned no macOS runner, so the `macos-14` job is cancelled and
  the workflow run shows as cancelled even though the Linux and Windows jobs succeed. No macOS
  installer is published; Mac users build from source ([Running RBC](running.md)).
- **Unsigned.** There is no code signing and no updater. Stop on Windows security warnings.
- **Hand-testing.** Only Linux has been run by a person. The Windows installers come from CI.
  Do not claim otherwise in the notes until someone has installed them.
- Playing the real model is opt-in and not part of the installer; the notes should say it plays
  at about random strength and does not chat.

## The knightlm-tools wheel

KnightLM's Python code gets the `knightlm`, `knightlm-uci` and `knightlm-match` binaries, the
contract schemas (`crates/contract/schemas`) and the rules provenance (the git trees of
`crates/core` and `crates/notation`) from one wheel, `knightlm-tools`, defined in
`crates/cli/pyproject.toml`. In this checkout `model/tools.py` prefers the local build and
schemas; without a checkout it uses the installed wheel.

1. Bump `version` in `crates/cli/pyproject.toml` in a pull request; CI builds and smoke-tests the wheel.
2. After it merges, tag that commit `knightlm-tools-vX.Y.Z` and push the tag. The `knightlm-tools`
   workflow builds a manylinux_2_28 x86_64 wheel and publishes it with `SHA256SUMS` as a release.
3. Pin the new wheel in KnightLM by URL and hash.

Build one locally with `MATURIN="uvx maturin@1.17.0" scripts/build_knightlm_tools.sh --out DIR`.
