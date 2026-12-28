# Database migrations, and the one reset

The database is a single SQLite file. Its shape is recorded in
`schema_meta.version`, and `rbc-db` moves it forward one step at a time
(`migrate_v1`, `migrate_v2` and so on, up to `SCHEMA_VERSION` in `crates/rbc-db/src/migrate.rs`). Opening a database runs
every step it is missing, in order; there is no separate "migrate" command.

While the app has it open, SQLite keeps a write-ahead log beside the file
(`<name>.db-wal` and `<name>.db-shm`) and folds it back in when the app closes
it. Copy a database with the app closed, or copy all three files together.

## The v4 reset

Schema v4 introduced workspaces, boards, studies and the AI tables. The old
single-tab session did not map onto them, so the migration moved the previous
`sessions` rows into `legacy_sessions` and started the new shape empty.

The old rows are **kept for one release**:

```sql
SELECT client, updated FROM legacy_sessions;
```

They are what the reset notice counts, and what a person can recover their old
tabs from by hand. Nothing reads them automatically.

## What a person sees

On load the app calls `GET /api/session/notice`, which answers

```json
{ "reset": true, "legacy_sessions": 1 }
```

when the reset left anything behind. It is shown once, as a banner, guarded by
the localStorage key `rbc.resetNotice.seen`. A fresh database answers
`{"reset": false, "legacy_sessions": 0}` and shows nothing.

## Where the session lives

Two places, on purpose:

- **localStorage** (`rbc.session.v1`) — what the tab restores from first;
- **the `sessions` table** (`GET`/`PUT /api/session?client=…`) — the server copy.

The client id that names that server row is kept in localStorage *and* in an
`rbc_client` cookie. Clearing site data wipes one of them; holding both means
"clear localStorage and reload" still finds the session the server is holding.

## Personal exercises in schema v17

Opening an older library builds exercises from its saved game reports once.
The migration replays reviewed games locally and needs no engine or provider.
It leaves unreviewed games alone. Allow extra time on first open if the file
contains many reports.

Reviewing a game replaces its generated positions in the same transaction as
the new report. Train → Puzzles → From your games shows mistakes and blunders
for You, the selected profile and linked accounts. Games between two of your
names are excluded. Only legal recommendations that differ from the played move
qualify. The opening label uses the latest recognised position up to ply 30.
For filtering, positions with at most twelve pieces are endgames. Otherwise
moves one through ten are opening positions and later moves are middlegames.

The library shares practice history for the same player, variant, position and
answer. Changing the recommended answer creates a fresh exercise. Removing a
source game hides its exercises unless another game still supplies them.
Restoring the game restores its exercises. Browser-only solve receipts from
older versions lack a library or position identifier and are left untouched.
Previously solved positions may therefore appear again after upgrading.

## Shared review schedule in schema v18

Train displays due counts and the earliest future review in UTC. It opens the
oldest due exercise of the selected type. Review dates belong to the current
database. Mistakes also follow player identity, position, variant and best move.
A study review follows its reader and board revision. Editing the board retires
the old review until you complete practice on the new revision.

Existing opening cards retain their due dates, intervals, ease and lapse counts.
Previously attempted puzzles start one day after their last attempt. Completed
study practice with a recorded score starts one day after the last recorded
visit. Previously solved mistakes have no timestamp in v17 and start one day
after migration. Unattempted library puzzles are excluded. Unsolved personal
positions remain available for immediate practice.

A successful review schedules one day, then three, then the previous interval
times the updated ease, rounded to the nearest hour. Ease starts at 2.5, rises
by 0.1 on success and falls by 0.2 on a miss, within 1.3–3.0. Intervals cap at
36,500 days. A miss schedules one day. Revealing a personal solution or using
a hint during a completed study run counts as a miss. Puzzle library scheduling
uses the scored result. Early retries retain normal activity history and rating
effects without advancing the schedule a second time.

## Checking a database

```bash
rusty-brick-chess --help          # the commands
curl -s 127.0.0.1:8090/api/health # {"schema":20,...}
```

`/api/health` reports the version the running binary sees. A number lower than
`SCHEMA_VERSION` in the health output usually means the binary is older than the
checkout — the installer warns about that rather than shipping it.

## Daily training in schemas 19 and 20

Schema 19 adds daily_sessions, training_log and local_lessons. Session cursors and trainer writes share a transaction. Schema 20 records lesson_packs installation receipts for removal. Both migrations are additive. Back up the library before trying a development build. [Training](training.md) describes the saved state and portable pack format.

Schema 21 adds elapsed seconds to training_log and creates training_retention and lesson_history. Existing attempts have unknown elapsed time. Existing session JSON defaults to an empty checkpoint. Older lessons without course or branches retain their canonical pack encoding.
