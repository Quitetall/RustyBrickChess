# Chess tables and optional extensions

## Host or join

Open Play and choose **LAN, variants & electronic boards**. The host uses a Chess table workspace with the same board and navigation as Play. You can also open it from the workspace picker, command bar or Study picker. Opening it again reuses the existing tab. Switching tabs or closing the workspace leaves the server game running. Reopen the table to reconnect. Use End table to revoke access and discard unsaved state. The standalone /table page remains available for direct links. Guests use a separate lightweight page without workstation controls.

Use Game to select a previous move and inspect it without changing the game. Latest position returns to live play. Analysis opens the game at the selected move in a separate workspace. Study temporarily replaces the game board with the shared chapter. Return to Game to resume. Tools contains board input and local extensions. Invite appears only when the table has an active listener. Save before closing the server. The host can run one untimed table at a time, alongside regular RBC games.

For pass and play, leave the default Players choice. For a second device, select Invite over LAN and enter the host computer's private IPv4 address. Choose your side and start the game. Privately send the opponent link to the other player. The view-only link allows spectators to follow the game and read the shared material. Both links allow snapshot downloads. Anyone using the opponent link controls that seat. Only share content you intend all invited participants to see.

Keep the main RBC server on loopback. The table uses a different randomly assigned port, so allow only that port on a trusted private network if your firewall requires it. Never forward it to the internet. The connection is plain HTTP. Traffic including moves and invitations can be observed or changed on an untrusted network. Closing the tab does not revoke access. Use End table (Close table on the standalone page) to revoke the invitations, or stop the server. Invitations expire after four hours. Offline mode blocks private network hosting and stops a running LAN listener. A loopback-only table can still be used for testing.

The host decides whether moves are legal and rejects stale moves. Reopen the same invitation to catch up. An interrupted connection does not resign. Select a piece then its destination, or type UCI. Use the pocket buttons for Crazyhouse drops. The table supports standard chess, Atomic, Antichess, King of the Hill, Three-check, Horde, Racing Kings and Crazyhouse. Three repetitions, 100 half-moves without a capture or pawn move, or 1024 half-moves end a table in a draw unless the rules already ended it. The original Play screen retains its clocks, Chess960 and engine options.

## Electronic board bridge

The Electronic board field takes a UCI move or the resulting FEN followed by Enter. Compatible browsers on localhost also offer Web Serial for a bridge sending UTF-8 lines at 115200 baud. Select the device explicitly. No board is opened automatically. The input is a complete placement after a move. Lifting a piece early, sending an illegal position or an ambiguous placement cannot advance the game. Use UCI for promotions or special moves if a placement does not uniquely describe the move.

The bridge does not implement proprietary USB or Bluetooth protocols. Physical qualification needs the board, bridge firmware and browser in use. Check castling, en passant, promotion, noisy scans, reconnect and end-of-game behavior on each device.

## Device transfer and shared studies

On the host select a study, then Share PGN. Both sides can step through the study independently. The host can present a position. Follow presenter rejoins the shared cursor. Notes are associated with the presented chapter and move. They use a revision check so an older client cannot silently edit a newer document. A host leaving the table workspace disconnects the optional serial bridge. The host can save a separate study with the notes in its description. Replacing or unsharing a study clears the table notes. Sharing exports PGN, so use the original study bundle export to preserve RBC-specific metadata.

The live table synchronizes the game and presented study through polling. To transfer a copy without an account, download a device snapshot and choose Restore on a second workstation. The snapshot contains the starting position, rules, moves, result, shared PGN and notes. It excludes invitations, credentials and the rest of the database. Restore replays the moves locally. Apply newer snapshot on a local table accepts only the same starting position and rules, an extension of the move list and notes, and an identical study. Divergent work stays separate. Use Library backup for an entire workstation. There is no cloud background synchronization.

## Data-only plugins

Under Tools → Local extensions download the example, edit it and load the JSON file. One extension is active per host browser origin. The version 1 manifest has a name and one to twenty actions. Each action has a label and exactly one of mark, count or move. Mark highlights squares, count reports occupied squares, and move suggests a UCI move that requires confirmation and normal server validation. An extension cannot execute code. Remove clears the stored manifest.

## Optional content and models

Train → Lessons & packs offers a manual download of the Lichess daily puzzle. The server validates the position and solution and imports it into the local tactical deck. This requires a connection only at download time. The included courses remain available offline.

Assistant model settings include the existing KnightLM installer and status, and explicit LAMU load and unload controls for the KnightLM selection. Unloading can affect other LAMU clients. No model is needed for tables, local research or training.

The composer offers /research for the most recent research sample, /coach for guided discovery and /lesson for a lesson proposal. Inspect the draft before sending it to the selected provider. Research can contain a player name and game information. For a correctly formatted lesson reply, Review lesson draft opens an unsaved draft after replaying the proposed UCI line against the recorded position. Check its chess advice before saving.

## Verification

| Slice | Exercises |
| --- | --- |
| P4.1–3 | cdp_play_design with two browser profiles, seat and stale-move tests, legal sensor input, variant save and Rust rule tests |
| P4.4–6 | cdp_play_design with a data extension, presenter, revision conflicts, study copy, device restore and compatible sync |
| P4.7 | live_cloud_tablebase and offline cdp_daily |
| P4.8–10 | cdp_composer_references, cdp_ai_context, live_model_controls and lesson parser tests |

Physical boards, separate physical LAN devices and the quality of a model's explanations require independent evaluation.
