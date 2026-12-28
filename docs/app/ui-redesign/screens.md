# Rusty Brick Chess screen map

## First release

The five destinations lead to **12 primary screens**. The 52 numbered items below are review cases for modes, panels and shared controls. Keep their numbers when discussing a bug. The [60 functional checks](plan.md) remain the cutover gate.

| Screen | Layout | Review cases | Entry points and modes |
| --- | --- | --- | --- |
| 01 Home | Hub | 01–03 | Launch, resume, recent games, profile and the blank workspace chooser |
| 02 Play | Board | 04–10 | Setup, play, watch, results and rematch |
| 03 Train | Hub | 11 | Four exercise choices |
| 04 Trainer | Board | 12, 14–17 | Puzzles, mistakes, repertoire recall, chapter exercises, guess and spar |
| 05 Openings | Advanced board | 13, 30 | Explorer and repertoire management in a single board inspector |
| 06 Study | Advanced board / browser | 15, 39, 41–42 | Read, practise, edit and compare |
| 07 Workbench | Hub | 18 | Six primary tools and open workspaces |
| 08 Analysis | Board / advanced board | 19–27 | Simple, Advanced and Review, plus the console and coach |
| 09 Library | Browser | 28–29, 40 | Games, files, collections and statistics |
| 10 Competition | Browser / board | 32–35 | Engine matches, tournaments, standings and leaderboard |
| 11 Assistant | Board | 36–38 | Chat, sessions, context and approvals |
| 12 Settings | Settings | 03, 31, 43–47 | Preferences, engines, providers, linked accounts and MCP |

Cases 48–52 belong to the shell and shared controls. A repeated case exercises the same component in two places. For example, Home links to the profile form in Settings.

[Screen routing](../../../apps/rusty-brick-chess/frontend/src/views/screens.rs) preserves the 18 existing route names, including New tab. They remain valid for saved sessions, workspace links, and the command palette. The shell exposes the screen as `data-screen` and the original address as `data-view`. Review inside Analysis keeps the recorded board mounted. Use the **Review in new tab** icon beside Review for an independent review. A saved review can still open from the workspace strip.

[Shared layouts](../../../apps/rusty-brick-chess/frontend/src/views/layouts.rs) own frame structure. The [Trainer](../../../apps/rusty-brick-chess/frontend/src/views/trainer.rs) supplies board and feedback slots. Each exercise retains its own scoring, persistence and move rules. Test screen ownership, the shortcuts and variation round trips with `cdp_screens` alongside the feature suites.

## Shared board and workspace controls

- The board toolbar steps to the first, previous, next or last position and flips the board. **Position actions** opens the FEN, PGN, diagram, appearance and reset tools. Study's board settings control opens the same sheet.
- Analysis, Openings, Study and Assistant use the position currently on their own board. Review and completed games use the replay cursor. Restricted exercises and live games omit the analysis handoffs.
- **Analyze in new tab** opens an independent snapshot. To keep the recorded game and its variations, use the existing game or review tab. **Find position** searches the active Library. Standard positions also support sparring, local opening exploration and saving a new study.
- **Workspace** on the rail contains board management, history, closed workspaces and chats. Use **+** for a full blank tab or the adjacent arrow for a specific type. The drawer also offers New tab and Focus when the tab strip is hidden.
- Simple Analysis switches between Moves and Explorer. Advanced keeps the variation tree available alongside Engine, Explorer, Notes and Tools. Report and files, repertoire actions, console, and game deletion live in named groups under Tools. Board commands are in Coach → Quick question. Review's game summary, key move navigation and retry use local chess analysis. With a configured model the single Coach tab also offers Quick question.
- Openings and Analysis share the source selector and continuation table. A local database is the default. Lichess and Masters require online access or cached data. Stale rows are disabled during a pending request.

## Position and document handoffs (P1.1)

Open **Position actions** on Analysis, Study, Openings, Assistant, Review or a completed game. The menu reads the board at activation. Live games and graded attempts keep their existing controls.

| Action | What the destination receives |
| --- | --- |
| Analyze in new tab | The displayed position as a new root, with its source attached. |
| Analyze full line | An independent Analysis tab with the line and its cursor. From a variation this is the selected branch. From a Review experiment it includes the moves played in that experiment. |
| Play from here | A new setup showing the position. Choose the seats and clock, then press Play. Use normal setup clears the starting position. |
| Find position | Exact position and variant search in the open database. |
| Open in Openings / Spar from here | Local Explorer / training setup, with the displayed position. |
| Save position | A bookmark for this database and device. Reopen it from Workspace → Boards → Saved positions. |
| Compare position | Select this and another position or bookmark. The comparison uses a common orientation. |
| Draft puzzle | The next recorded move becomes the answer to a single-move puzzle. Step back first if at the end. Check the CSV before import. |
| Send line to repertoire | The line through the cursor as an editable PGN draft. For a linked game use the existing repertoire tools. |
| Save as new study / Add chapter to study | A new study or a new chapter starting at this position. The chapter picker lists writable drafts. |
| Ask Coach | When enabled, opens Coach on a new position without sending a message. |

The document records the starting FEN, variant, SAN line, cursor, displayed FEN (including the side to move), orientation, database and origin. The selected note and drawings travel with the copy where the board supplies them. The origin identifies the source without assigning its game ID or board write target to the copy. A full line must replay to the captured FEN. The user can still open a position snapshot when that check fails. Standard-only destinations are unavailable for other variants.

**Checks.** Run cdp_handoff with cdp_chess_core, cdp_engine_preview, cdp_study_layout, cdp_workspace_restore and cdp_db_switch_fence. Verify SHELL-04, BOARD-01, AN-01, LIB-06, TRAIN-02 and NEW-02–03. Keep the complete 60-row gate, including native LIB-09, separate from owner playtesting.

## Engine registry and named profiles (P1.2)

Open **Workbench → Engines**. Register each UCI executable once. **Configure** opens its defaults, handshake test and profiles. A successful test exposes the options reported by that executable. Check those limits before choosing settings for a particular engine.

A profile has a stable ID, a name unique within its engine, a depth and UCI overrides. Use **Duplicate** to tune a second setup for the same executable. Editing the display name preserves existing references. **Use** selects that engine and the profile as its default. **Use engine defaults** switches back to the base options. Deleting a profile does not delete its executable. Install settings hold the registry across database switches. A database cannot register a program.

| Where | Behavior |
| --- | --- |
| Advanced Analysis | Choose a profile for the current session. Analyze asks for one line. Lines uses the profile's MultiPV count. Variant positions use the variant engine where required. |
| Engine console | Select a profile to send its UCI options after the handshake. Commands entered in the console remain manual. |
| Play | The strength slider overrides the profile's strength limits. Custom seats can select two different profiles of one binary. |
| Practice | Sparring uses the chosen profile. Engine match selects each side independently with one shared match depth. |
| Tournaments | Select profiles alongside other entrants. Engine moves use no model tokens. Engine entrants are excluded from the model rating pool. |

Saved match seats reference live installed profiles. Editing a profile affects subsequent searches. Removing it makes future requests for its ID fail explicitly. These are not immutable benchmark snapshots. Scheduling and resource admission belong to P1.3. Existing reports keep their existing depth-based cache behavior.

**Verification.** Run cdp_engine_profiles against an isolated, muted build with Stockfish available. The test records real UCI commands and checks CFG-01, AN-04, AN-07, PLAY-09, PLAY-10 and TRAIN-05. Also run the original engine settings, engine match, engine preview, custom game, tournament and sparring suites, the standalone chess suite and all 60 parity rows.

### Offline verification

Run the isolated browser harness with `RBC_CDP_NO_AI=1`, a clean home directory, a local Stockfish binary on PATH, no model credentials or runtime and only loopback networking. Include `cdp_chess_core`, `cdp_play_design`, `cdp_play_local_layout`, `cdp_study_v2`, `cdp_analysis_engine_play`, `cdp_train`, `cdp_review` and `cdp_openings_v2`. The two mixed Play suites use the built-in bot in this mode. Their normal provider paths remain in the full gate. Use a separate database for each suite. Chrome is muted by the shared launcher.

## Post-parity verification

| Slice | Parity rows | What to verify |
| --- | --- | --- |
| P0.5 | SHELL-01, NEW-01 | Six primary tools, direct shortcuts and restored workspaces. Openings respects the entry hub. |
| P0.6 | SHELL-02, LIB-05, TRAIN-01 | Resume, edit the profile in Settings, check Insights and solve the selected Home mistake in Trainer. |
| P0.7 | TRAIN-01–05, LIB-07 | Change each exercise layout without changing its position or grade. Inspect scheduling details during recall. |
| P0.8 | LIB-06–08 | Switch studies from the title, practise and edit without discarding drafts. |
| P0.9 | LIB-01–05, SHELL-03 | Focus and dismiss Import, search and filter from Players and Events, check Insights across databases. |
| P0.10 | CFG-01–06 | Search, jump, expand and collapse groups. Open Engines for registration, options and UCI tests. |
| P0.11 | AN-10, SHELL-07, AI suites | Check optional Coach visibility, settings access, board actions, approvals and offline chess. |
| P0.12 | SHELL-08, LIB-09, NEW-01 | Hit-test hub, library and settings controls at 390, 900 and 1180 px. Repeat native handoffs and restore. |

## Screen handoffs

- **Workbench** groups six tools in two rows and lists open workspaces underneath. Selecting a workspace activates its existing tab.
- **Analysis** and **Review** share Simple and Advanced controls. Advanced retains the saved `detailed` identifier. Review stays in the current workspace unless the separate tab action is selected.
- **Library** opens Import games and Databases and collections from its header. Import opens a modal with progress and results. Database management expands in place.
- **Competition** puts setup next to the event list, controls, pairings and standings. Narrow screens stack them.
- **Assistant** offers editable starter questions when a board is available and the conversation and draft are empty. Sending remains a separate action.
- **Settings** has eight independently collapsible groups. Expand all restores the full page, and section shortcuts open the selected group before scrolling.

## Which destination owns a task?

**Train** asks the player to try something and gives feedback. The next action should be a move, an answer or the next repetition. Keep four tiles for Puzzles, Openings, Study and Practice.

**Workbench** lets the player inspect, create, organize or run something. The next action should open an existing object or create one. Use the six main tools below. Review, Compare, Stats and optional Assistant remain secondary shortcuts.

| | | |
| --- | --- | --- |
| Analysis | Library | Study |
| Openings | Engines | Tournaments |

**Play** owns a game in progress. **Home** launches or resumes work. **Settings** owns defaults, connections and preferences.

| Shared object | Train entry | Workbench entry | Preserve on handoff |
| --- | --- | --- | --- |
| Study | Continue the chapter and try its moves | Import a study file, progress through chapters, edit or publish | Study, chapter, board, progress, version and lock |
| Opening | Review due cards or explore continuations | Inspect a position in Analysis or edit a repertoire via Library | FEN, side, repertoire and scheduling history |
| Engine | Spar against it from a position | Configure a UCI engine or run a two-engine experiment | Engine selection, options and starting position |
| Played game | Guess a move or retry a mistake | Review, annotate and compare lines | Database, game, ply, variant and branch |

The two Study entries share the same reader and editor. Opening Study from the Library or Workbench keeps Workbench selected. Train keeps Train selected. A direct restore without a saved origin defaults to Train. Engine match is a Workbench task even when reached from Practice. Train → Practice returns to a player exercise. Play → Custom runs a match with independent seats. Use Engines → Engine match for repeatable UCI experiments with depth and start FEN.

Openings keeps the board mounted while Explorer and Repertoires share one inspector. Enter a FEN and choose Explore, use Current board, or play a continuation. On narrow screens the inspector follows the board. Selecting Train on a repertoire opens its recall exercise. Return through Repertoires without losing the selected record.

## Review case index

Use the final column to find the corresponding RBCUI rows. A range includes both ends. Review one screen at a time, then follow its outgoing links and confirm that Back or reopening the originating workspace retains the expected position and identity.

| ID | Surface or mode | Focus for playtesting | Parity |
| --- | --- | --- | --- |
| 01 | Home | Empty launch, shortcuts, recent games and resume | SHELL-02, NEW-01 |
| 02 | Home → Your chess | Last review and mistake previews linking to Trainer. Personal form and openings live in Library → Insights. | SHELL-02, TRAIN-01 |
| 03 | Settings → Profile and linked accounts | Name, player record, Lichess and Chess.com | LIB-04–05 |
| 04 | Play → Person | Pass and play, clocks, orientation and Chess960 | PLAY-07, NEW-03 |
| 05 | Play → Engine | Strength, side, starting position and first reply | PLAY-06 |
| 06 | Play → AI model | Provider, model, download, thinking, coach and competitive restrictions | PLAY-01–02, CFG-02 |
| 07 | Play → Custom | Independent seats, reasoning and links to Sparring and Edit position | PLAY-08, AN-08, TRAIN-05, NEW-03 |
| 08 | Live game | Board, clocks, moves, premove, Stop, chat and takeback | PLAY-03, PLAY-07, BOARD-01 |
| 09 | Watch | Step one or five plies, pause, resume, reset and annotations | PLAY-08 |
| 10 | Recent games and result | Reopen, save, rematch, export or analyze the selected ply | PLAY-04–05 |
| 11 | Train | Choose an exercise and see the correct active destination | SHELL-01, NEW-01 |
| 12 | Puzzles | Filters, CSV import, solve, reveal, retry and history | TRAIN-01 |
| 13 | Openings → Explorer | FEN, local, Lichess and Masters continuations | TRAIN-02 |
| 14 | Openings → Repertoire review | Due cards, move feedback and scheduling after reopen | TRAIN-03 |
| 15 | Study → Practice | Resume chapter, answer and mark complete | LIB-06–07 |
| 16 | Practice → Guess the move | Pick a game or position, reveal and restart | TRAIN-04 |
| 17 | Practice → Sparring | Both colors, FEN handoff, restart and result | TRAIN-05 |
| 18 | Workbench | Nine tools, contextual shortcuts and return paths | SHELL-01, NEW-01 |
| 19 | Game review | Game picker, accuracy, mistakes, coaching and report | AN-06, PLAY-05 |
| 20 | Analysis → Simple | Replay, engine suggestion, line preview and return | AN-01, AN-04, NEW-02 |
| 21 | Analysis → Advanced → Engine | MultiPV, multiple engines, cloud, tablebase, clocks and play from here | AN-04–05, PLAY-06–07 |
| 22 | Advanced → Explorer | Continuations from the selected variation | TRAIN-02 |
| 23 | Advanced → Notes | Comments, NAGs, arrows and circles per node | AN-03 |
| 24 | Advanced → Tools | Move tree edits, report, tags, files, collections and repertoires | AN-01–02, AN-06, AN-09 |
| 25 | Tools → Position editor | Piece placement, transforms, image scan, FEN and variant | AN-08, CFG-06 |
| 26 | Analysis → Coach dock | Position prompts, board actions and full Assistant handoff | AN-10, AI-03 |
| 27 | Analysis → UCI console | Start, send commands, inspect and stop | AN-07 |
| 28 | Library → Databases and imports | Switch files, import PGN or online games and verify counts | LIB-01, LIB-04 |
| 29 | Library → Search and collections | Filters, paging, sorting, membership and open game | SHELL-03, LIB-02–03 |
| 30 | Library → Repertoires | Create, import branches and pass to training | TRAIN-03 |
| 31 | Engines → Manager and configuration | Add, test, select, edit UCI options and remove | CFG-01 |
| 32 | Engines → Engine match | Start FEN, depth, selected engines, pause and terminal result | PLAY-09 |
| 33 | Tournaments → Setup | Format, participants and schedule | PLAY-10 |
| 34 | Tournaments → Run and standings | Step, actual match creation, pairings and results | PLAY-10 |
| 35 | Tournaments → Leaderboard | Rating, confidence, games, tokens and filters | PLAY-11 |
| 36 | Assistant → Conversation | First message, model, attachments, streaming, Stop and retry | AI-02–03 |
| 37 | Assistant → Sessions | Search, rename, pin, archive, restore and delete | AI-01 |
| 38 | Assistant → Context and approvals | Target board, replay, scope, revocation and stale actions | SHELL-07, AI-04–05 |
| 39 | Compare | Differences, divergence, export and scoped coaching | LIB-08 |
| 40 | Stats | Counts for the active database, players and events | LIB-05 |
| 41 | Study → Files and chapters | Import, export, order, progress and resume | LIB-06 |
| 42 | Study → Board and notes | Replay, edit, preview, publish, lock and reopen | LIB-07 |
| 43 | Settings → Board and pieces | Colors, coordinates, themes and custom assets | CFG-03 |
| 44 | Settings → Sound | Playback, volume, theme and upload | CFG-04 |
| 45 | Settings → Language and controls | English, Spanish, shortcuts and reset | CFG-05, SHELL-08 |
| 46 | Settings → Analysis defaults and vision | Engine paths, resources, tablebases and image model | CFG-01, CFG-06 |
| 47 | Settings → Providers and MCP | Connect, test, scan, refresh, edit, revoke and transport settings | CFG-02, AI-05 |
| 48 | New tab and workspace strip | Create, reorder, rename, close, reopen and restore | SHELL-04–05 |
| 49 | Boards navigator and history | Identity, revisions, copy, move, lock and Assistant target | SHELL-06–07 |
| 50 | Shared board and text mode | Pointer, touch, keyboard, notation, files and focus | BOARD-01–03, SHELL-08 |
| 51 | Command palette and shortcuts | Find a tool, keyboard navigation and focus return | SHELL-01, SHELL-08 |
| 52 | Installed desktop shell | Native pickers, cancel, import refresh, accelerators, new window, reload, quit | LIB-09 |

## Suggested review sequence

1. Follow 07 → 25 → 46 and 07 → 17. Verify the shortcuts land on the right control without starting a match.
2. Follow 41 → 15 → 42. Use an imported multi-chapter study, complete one chapter and reopen through the other hub. Confirm progress and notes belong to the same study.
3. Follow 31 → 32 and 31 → 07 → 09. Verify configured UCI options, a paused step, model reasoning and one saved move per ply.
4. Follow 08 → 10 → 20 → 21 → 36. Compare game ID, variation, FEN, ply and target before approving a board edit.
5. Repeat with a restored profile, a narrow window and Spanish labels. Record the screen ID, build, viewport, action, expected result and observed result with each issue. Verify 52 on the installed platforms separately.

Source landmarks are [page and workspace kinds](../../../apps/rusty-brick-chess/frontend/src/model.rs), [hub routing](../../../apps/rusty-brick-chess/frontend/src/lib.rs) and [view implementations](../../../apps/rusty-brick-chess/frontend/src/views/).

## Cross-screen shortcuts

Use Ctrl+K or / and search for Daily training, Lessons & packs, Library research, Opponent preparation, Engine benchmarks or Data, storage and recovery. Each command opens the existing screen.

Selecting a move in Play before choosing Review opens that move in the game's review workspace. A standalone review remembers its current game move across workspace changes and reloads. A temporary exploration line or retry is separate from the saved cursor.

| Workflow | Browser regression coverage |
| --- | --- |
| Play replay → Review → Home → Review → reload | cdp_review |
| Board position menu → Research → Analysis | cdp_handoff |
| Library → Players → Prepare → Analysis → Research, switch library | cdp_library_player_stats |
| Train → lesson draft → Daily training → editor | cdp_daily |
| Benchmarks → Tournaments → watched game → tournament | cdp_engine_profiles |
| Keyboard commands across destinations | cdp_shell_tabs |
