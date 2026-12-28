# P3 research and competition

## Prepare for an opponent

Open Workbench → Research & stats → Library research. In Library → Players, Prepare runs the same search for that player. Home offers opponent preparation after a recorded game. Use the position menu on a board to search for that exact standard position. Returning to Research & stats reruns your last search in the current library. Clear research resets the filters. Enter the opponent's full name, choose their side or both, and optionally restrict the year and collection. The name match ignores ASCII case. Scores use one point for a win, half for a draw and exclude unfinished games. Without a player the perspective is White. Each line shows the first four half-moves and the deepest opening classification found in the first 24 half-moves. Open an example in Analysis or use Spar to practise the resulting position.

Research covers indexed standard chess. A page covers up to 500 games in descending import order. Use Older games to examine the next batch. Statistics, groups and downloads describe the current page. Opening groups display the 20 most frequent lines. Examples show up to 60 half-moves of context. A repeated position counts once per game.

## Find a structure or a deviation

Paste a FEN or use Analysis to copy its current position. Exact search includes turn, castling and legal en passant. Pawn structure compares the squares and colors of all pawns. Material compares the counts of every piece by color. Placement accepts just the board field and treats blanks as wildcards. Restrict the range to half-moves 0–512, with the default ending at 256. Exact matching filters games before pagination. Structure modes scan each batch. They ignore turn and castling.

For opening research, enter a source game ID from the examples or use the current Analysis game. Select a reference collection or the full library. The source game is excluded. RBC looks up continuations from the same position across move orders. It stops at the first move absent from a position with at least one known reply in the first 60 half-moves. Counts are distinct reference games per reply. Results describe the chosen reference set only.

## File exchange

The Library file picker accepts plain PGN and UTF-8 .pgn.gz and .pgn.zst files. Compressed input is limited to 47 MiB and expanded text to 64 MiB. Archive decoding completes before the existing batch importer starts. For larger zstd dumps use the existing command-line importer.

Use the research buttons to export the matched games as PGN, positions as EPD, rows as CSV or the query and results as JSON. The EPD identifier contains the game ID and half-move. Position keys omit clock history. Use PGN to retain the game record.

## Engine competitions

In Workbench → Engines, save at least two named UCI profiles. In Tournaments select competitors and a format. Single round robin pairs each competitor once, double round robin reverses colors, Swiss uses the configured rounds and knockout uses the existing tie replay. Step creates games before advancing them. Run plays automatically. Pause and resume use saved match state.

Open Openings and adjudication to enter up to 128 playable standard FENs, one per line. The entrant pair determines the opening, including for reversed colors. Choose profile depth, a per-move time limit or a node limit. Natural endings take precedence over the configured draw limit of 1–1000 half-moves. The default is 300. The event retains profile display names. Engine settings are resolved from the registered profiles, so preserve their settings if you need to reproduce a run.

Watch boards shows up to eight games at a time, prioritizing live games. Running events refresh every two seconds. Select an individual game to open Play. Back to tournament returns to the selected event with Watch boards enabled. Export PGN for replay or CSV for standings, tie-breaks, results and termination reasons. Engine games stay out of the model rating pool.

## Benchmarks

Select Engine benchmarks in Competition. Add Analysis position appends the current position to the suite. Choose a profile or the default local engine. Paste positions or load a text file up to 512 KiB. Each suite accepts 1–128 FEN or EPD rows and 1–10 repetitions. Blank lines and lines starting with # are skipped. For example, this row expects a mating move.

    7k/8/5KQ1/8/8/8/8/8 w - - bm Qg7;

Use bm for accepted moves and am for excluded moves in SAN or UCI. Plain positions contribute latency and node data only. Runs request fresh analysis through the scheduler. Stop cancels remaining work. The panel shows median and 95th percentile elapsed milliseconds including queue time, total reported nodes, and a Wilson interval for scored trials. Repeated trials are correlated. Do not use that interval as an Elo estimate. JSON preserves all trials. Select a recent result to inspect the position in Analysis.

## Verification map

| Scope | Parity records | Exercise |
| --- | --- | --- |
| P3.1–3, research exports | LIB-02, LIB-03, LIB-05, TRAIN-05 | cdp_library_player_stats, cdp_library_filters, cdp_library_collections, research database tests |
| P3.4–5, P3.7, tournament reports | PLAY-09, PLAY-10, PLAY-11 | cdp_engine_profiles, cdp_tournament, cdp_tournament_run, tournament scheduling tests |
| P3.6, EPD | CFG-01, AN-04 | cdp_engine_profiles, EPD parser tests |
| P3.8–9, PGN and file exchange | LIB-01, LIB-05, LIB-09 | cdp_library_import, cdp_library_player_stats, archive decoder tests, packaged native checks |
