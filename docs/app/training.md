# Training in a local library

Open **Train → Daily training**. Train also offers a direct link to Lessons & packs. The current unsaved lesson draft stays in memory while you navigate this library. Resume lesson draft returns to the editor. Save before replacing the draft with a different lesson, changing libraries or reloading the app. The original Puzzles, Openings, Study and Practice routes still work independently. No account, engine, AI model or network connection is needed for the built-in exercises.

## Session behavior

The default target is 10 exercises with a 15-minute budget. Customize accepts 0–180 minutes, with zero for unlimited time. Set a puzzle tag or rating, adjust the new puzzle share, or leave the rating blank to follow your library rating. Select Mixed to rotate among eligible sources. The new-material slider applies to puzzles, with fallback to the other pool if one is empty. Available material can make a session shorter than the goal.

Use **Save & continue** to commit a result, or enable automatic advancement. Deferred feedback grades the first try, then lists missed lines at the end. Skipped exercises do not grade the source or count toward the target. A retry, hint or tablebase lookup counts as assistance. A revealed or assisted puzzle counts as an unsuccessful rated attempt. Review the result before leaving the card. The timer checks the budget between exercises. Use **Pause and save** to store the current move, typed answer, board visibility, assistance and elapsed time in the library. When browser storage is available, RBC also keeps a local draft for this library, player and card. A newer saved checkpoint invalidates older submissions. Submitting a grade advances the cursor. After three attempts in a mode, the plan suggests the mode with the lowest unassisted success rate.

The calendar follows the database server's local day. Training plans and activity are per library and player. Source records retain their existing scope. Only the latest plan is resumable. Starting another plan replaces the queue, with confirmation for an unfinished one. The activity log survives replacement. If a source changes, refresh and skip the stale exercise, or start a fresh plan.

## Board vision and endgames

**Board vision** offers ungraded coordinates, timed recall, attack and defence maps, and blindfold replay. Enter squares separated by spaces. Recall uses piece letters followed by squares, such as Kf6 Qg6 kh8. The score resets on changing drills. Attack maps use geometric attacks including pinned pieces.

In tablebase practice, scan the configured Syzygy folder to see local WDL and DTZ files. File names alone cannot establish coverage. Enable move checks to compare the current fifty-move outcome before and after a move, switching the perspective to the opponent after the move. Ambiguous results remain ungraded. Retry returns to the original position.

## Exercises

- Board exercises use the saved line. In a Lichess puzzle with multiple moves, RBC plays the setup move first. Standard chess study lines use the side to move and replay the other side's replies.
- Calculation accepts the full variation in SAN or UCI separated by spaces. Compare the matching prefix of candidate lines. Visualization asks which piece occupies the named square at the end of a line. Use uppercase piece letters for White and lowercase for Black.
- **Practice → Endgames** opens the local tablebase board. Select material or supply a FEN. Generated positions are legal nonterminal positions with White to move. No win or draw is assumed. A practical reply uses the configured engine at depth 8. Optimal replies require local Syzygy files. Configure the directory in Settings. Use the sparring handoff to play a full game.
- The WDL field assumes a fresh halfmove clock. The 50 field accounts for the current clock where available. DTZ measures distance to a zeroing move. A leading approximation sign denotes rounding. Neither figure predicts when a human opponent will resign.

## Progress

The report separates daily exercises from game reviews. The previous period is the preceding 30 calendar days. Game statistics sample the newest 500 matches per linked name, deduplicate games and exclude self-play, unfinished games and unsupported variants. Missing reviews contribute no accuracy. Phase accuracy uses the first 20 plies, the next 40 and the remaining plies. Clock-pressure rows use recorded clock comments from the player's previous turn. The 75% and 25% rows group games by reviewed winning chances after the opening moves. These are descriptive samples, not predictions.

Gaps use the first unprepared move within eight moves per side. Prepared positions match by placement, turn, castling and legal en passant rights across saved repertoires of that color. Inspect the example game, open the position in Analysis, or add a legal UCI reply to a matching repertoire. The gap list is limited to 30 groups. A loss alone does not establish that an opening caused the result.

The progress report shows time recorded since schema 21. Retention counts clean repeats by mode, starting with the second graded attempt on the same FEN and main line. You can restrict opening coverage to one repertoire and compare candidate moves against a reference collection. A conflict indicates multiple prepared choices.

## Lessons and packs

Open **Included courses** to install or save Board essentials and the six [Endgame workshop](../assets/endgame-workshop.rbc.json) examples offline. No separate download is needed. The text sheet is for printing. Use the JSON export to preserve branches and metadata.

For guided lessons, enter up to 12 additional lines starting at the same FEN, one per row. Each must diverge on your move. For example, add e4 e5 Bc4 alongside e4 e5 Nf3. The course field groups lessons. Earlier versions loads a saved revision as a draft. Save explicitly to apply it. The editor retains five previous versions per title and lists up to 100 recent revisions across the library.

[Download Board essentials](../assets/board-essentials.rbc.json) and select **Import pack** in Lessons & packs. This optional 15-exercise course covers opening development, king and pawn technique, rook endings, basic mates and two mental exercises. The first lesson accepts either central pawn. Solving it unlocks the second lesson in a subsequent session. The endgame examples illustrate specific moves. Use local Syzygy to check other continuations.

From a Study with a saved line choose **Create lesson from this board**. In **Lessons & packs** you can also enter a FEN and line directly. Preview each step, set a hint and a Markdown explanation, and add alternate answers to a single-move board quiz. A prerequisite is unlocked by a successful review. Save a copy to retain the original. Editing a saved lesson does not change the snapshot in a running session.

The JSON exchange format is version 1. Use one to 200 lessons per import, no more than 1 MB per file. Titles must be unique in the library. The importer checks legal moves, prerequisites and title conflicts in a single transaction. Exports include the SHA-256 of the canonical lesson payload and optional title, author, source and license. The digest detects accidental changes and does not establish authorship. Unsigned legacy JSON is accepted. Uninstalling removes unchanged imported lessons and retains edited copies. Removing a prerequisite still in use is refused.

```json
{
  "format": "rbc-training/1",
  "version": 1,
  "title": "First moves",
  "lessons": [{
    "mode": "lesson",
    "title": "Occupy the center",
    "fen": "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1",
    "line": ["e4"],
    "alternatives": ["d4"],
    "hint": "Use a central pawn.",
    "explanation": "Either move claims central space and opens a bishop."
  }]
}
```

The editor exports the library's custom lessons together. It does not bundle external engines, Syzygy data, credentials or game history. Use Library backup for a complete database.
