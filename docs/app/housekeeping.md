# Workstation engineering and qualification

[Product order](../roadmap.md) · [User setup](running.md) · [Recovery and migrations](migrations.md) · [Release procedure](releasing.md)

## Ownership

- Train gets one dashboard via GET /api/training/dashboard with the current database header. The guard protects the chosen database. Sections are separate reads and can race concurrent writes. A failed section sets the partial flag. A database or player change invalidates older UI tickets. Focus and expiry refresh the schedule.
- The due queue is the scheduled workload. Unsolved exercises and suggested puzzles are also available for practice. For the separate repetition table only the first attempt in a due window grades the interval. Ordinary scores still update on retry. Repertoire recall checks the native card deadline. Sessions should retain an ordered set of source references and check the active database and revision before any write.
- A report is keyed by game and engine depth. Generated review_exercises occurrences reference game and ply. exercise_progress and mistake repetitions follow player, normalized position and best answer. When games move to Trash, these records can become inactive and later usable again. Do not garbage collect them from a health count.
- Puzzle attempts reference puzzle IDs. Repertoire cards have native intervals and belong to a repertoire. Editing a line recomputes reachable cards. Study progress references study, chapter, board and user. A study review matches the board revision and chapter membership. A revision change makes the old schedule inactive.
- The engine registry resolves a profile ID to a named entry, options and depth. engine_config handles path and variant selection. The scheduler owns CPU and hash reservations until workers finish. Analysis backlog keys include the binary digest, normalized commands, position, variant, limit and line count. Raw console reservations use a high water mark. User choices in Engines apply to Play, Analysis or training on the current device. Inline picks override them for the session.
- Installation settings, the analysis cache, external engines, models and OS credential references are separate from the library. Inspect the current file with `RBC_DB=/absolute/path/library.db rusty-brick-chess health`. This opens SQLite read-only and reports quick check, foreign keys and inactive references. Inspect the JSON even on a successful exit. A mismatched schema skips version-specific counts. Recover to a new name and inspect before switching. Never overwrite the only copy.

## Browser storage inventory

SQLite owns chess records, schedules and saved scores. Browser storage is origin-specific. A SQLite recovery does not recover a browser-only draft. Preserve exported documents before resetting site data.

| Keys and templates | Purpose |
| --- | --- |
| rbc.client, rbc.session.v1, rbc.recentFiles, rbc.resetNotice.seen | Client identity, workspace restoration, recent paths and notice |
| rbc:positions:v1:{path}, rbc.library.searches.{} | Database-specific position documents and searches |
| rbc-look, rbc.colors, rbc.text_mode, rbc.preferences.profiles.v1 | Appearance, accessible display and preference presets |
| rbc.sidebar.key, rbc.sidebar.mode, rbc.sidebar.screens, rbc.board_px.{key} | Navigation and sizing |
| rbc.opening.hub, rbc.study.hub, rbc.study.split, rbc.study.{study_id}.chapter | Modes, split position and reading cursor |
| rbc.trainer.layouts, rbc.trainer.split, rbc.play.setup | Training and game setup |
| rbc.engine.play, rbc.engine.analysis, rbc.engine.train | Named profile references validated against the registry |
| rbc.ai.session, rbc.coach.visible | Optional assistant session and visibility |
| rbc.home.solved | Compatibility receipt for older clients. The database determines current eligibility. |

## Development

Use the locked Rust workspace and each application's own lockfile. Run `just check`, `just check-apps`, `just check-desktop` and `just check-scripts` in the appropriate isolated build environment. The top-level workspace excludes the app. For manual iteration run `./deploy.sh` from apps/rusty-brick-chess/frontend with the wasm-bindgen CLI version in that directory's Cargo.lock. Use a dedicated profile and run `cargo run --locked -- --open` from apps/rusty-brick-chess. For schema and snapshot tests run `just rbc-parity storage "$evidence"`. For the opt-in synthetic benchmark run the following from the repo root with an empty temporary directory and at least 2 GB free.

```sh
cargo test --locked --manifest-path apps/rusty-brick-chess/Cargo.toml --lib library_baseline -- --ignored --nocapture
```

The 1k, 100k and 1M fixtures contain two-ply games with no position index or populated exercise queue. Timings include actual backup validation and recovery. Record build mode, storage medium and contention when comparing runs.

## Candidate workflow on Linux

Use a fresh short TMPDIR, an empty RBC_CHECK_PACKAGE and an absolute evidence directory per build. Install Chrome, Node, Stockfish, jq, bsdtar and gh. Set RBC_KNIGHTLM_PYTHON to the interpreter with the locked serving dependencies for optional fixtures. For native Linux place a Python venv with pyautogui, pyperclip and Pillow at TMPDIR/venv, and English OCR data at TMPDIR/eng.traineddata. The desktop lane needs bubblewrap with overlay support, Xvfb, Openbox, xprop, a private D-Bus session and the Tauri runtime. Keep the test desktop isolated and audio disconnected.

1. Dispatch RBC test installers on the candidate branch on GitHub-hosted runners. After success run `bash scripts/parity/hosted.sh installer "$run" "$evidence"`. It stages the Linux package, server and runtime from the selected revision. Use a clean checkout with the intended test revision. Keep the run ID, artifact receipts and commit IDs.
2. Run `just rbc-parity training "$evidence"` for a quick slice and `just rbc-parity offline "$evidence"` for standalone chess. Offline uses a fresh environment with only loopback. Chrome runs muted in a new profile per suite. Browser and server logs, screenshots and startup measurements live under evidence.
3. Run `just rbc-parity acceptance "$evidence"` for both MCP transports and the browser suite. Run separate lanes named services, accounts and knight with the same arguments for external services, authorized account access and the optional model. Supply only the required secret through the host secret runner. Preserve the active AI service and use an isolated test gateway. A skipped lane does not qualify for release.
4. Run the native and handoffs lanes sequentially. Dispatch the same hosted workflow twice with installer_run set to the original run, both platforms selected and handoffs false then true. Collect each successful run with `bash scripts/parity/hosted.sh native "$normal_run" "$evidence"` and `bash scripts/parity/hosted.sh handoffs "$handoff_run" "$evidence"`.
5. Run `just rbc-parity verify "$evidence"`. The browser ledger leaves LIB-09 unknown. Only native proof closes that row. Keep the final ledger, exact artifacts and failure evidence privately. Discard isolated profiles and generated build scratch after verification. Never publish account logs or reusable credentials. Release approval is separate.

## Dependency review

Keep the existing grouped minor and patch policy. Review actions #226 and the gitleaks major #141 independently. Retest tower-http #196 with the server, then gloo-net #145 and gloo-timers #146 with the browser. Keep the Python update #205 with optional serving tests. Cargo batch #232 and rusqlite #231 had failed checks during H1 review. Rebase and diagnose those separately before taking them. These are review groups, not approved merges.
