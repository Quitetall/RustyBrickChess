//! A single interval rule. All timestamps use the database's UTC clock.
//! Repertoire cards retain their native columns and public API. Other sources
//! use a separate table so reviews never mutate puzzle or study definitions.
use crate::{Db, puzzles::row_to_puzzle};
use anyhow::Result;
use rbc_wire::repetition::{DueStudy, Queue};
use rusqlite::{Connection, OptionalExtension, params};

#[derive(Debug, Clone, Copy)]
pub(crate) struct State {
    pub interval: f64,
    pub ease: f64,
    pub reviews: i64,
    pub lapses: i64,
}

impl Default for State {
    fn default() -> Self {
        Self {
            interval: 0.,
            ease: 2.5,
            reviews: 0,
            lapses: 0,
        }
    }
}

impl State {
    pub fn grade(self, outcome: AttemptOutcome) -> Self {
        let correct = outcome == AttemptOutcome::Correct;
        let ease = (self.ease + if correct { 0.1 } else { -0.2 }).clamp(1.3, 3.);
        let interval = if !correct || self.reviews == 0 {
            1.
        } else if self.interval <= 1. || self.reviews == 1 {
            3.
        } else {
            (self.interval * ease).clamp(1., 36500.)
        };
        Self {
            interval,
            ease,
            reviews: self.reviews + 1,
            lapses: self.lapses + i64::from(!correct),
        }
    }
    pub fn delay(self) -> String {
        format!("+{} hours", (self.interval * 24.).round() as i64)
    }
}

pub(crate) fn migrate_v18(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS repetition(
        kind TEXT NOT NULL, owner TEXT COLLATE NOCASE NOT NULL, item TEXT NOT NULL,
        answer TEXT NOT NULL, due_at TEXT NOT NULL, interval_days REAL NOT NULL,
        ease REAL NOT NULL,reviews INTEGER NOT NULL,lapses INTEGER NOT NULL,
        PRIMARY KEY(kind,owner,item,answer)) WITHOUT ROWID;
        CREATE INDEX IF NOT EXISTS repetition_due ON repetition(kind,due_at);
        CREATE INDEX IF NOT EXISTS cards_due ON repertoire_cards(due_at,id);
        INSERT OR IGNORE INTO repetition
        SELECT 'puzzle','',puzzle_id,'',datetime(at,'+1 day'),1,
            CASE solved WHEN 1 THEN 2.6 ELSE 2.3 END,1,1-solved
        FROM puzzle_attempts WHERE id IN (SELECT max(id) FROM puzzle_attempts GROUP BY puzzle_id);
        INSERT OR IGNORE INTO repetition
        SELECT 'mistake',player,position,best,datetime('now','+1 day'),1,2.5,1,0
        FROM exercise_progress WHERE solved=1;
        INSERT OR IGNORE INTO repetition
        SELECT 'study',p.user,p.board_id,CAST(b.revision AS TEXT),
            datetime(p.last_seen,'unixepoch','+1 day'),1,2.5,1,0
        FROM study_progress p JOIN boards b ON b.id=p.board_id
        WHERE p.attempts>0 AND p.score IS NOT NULL;",
    )?;
    Ok(())
}

/// The first result in a due window determines the next interval. An early
/// retry still updates the exercise's ordinary score, but cannot farm reviews.
pub(crate) fn record(
    conn: &Connection,
    exercise: ExerciseRef<'_>,
    outcome: AttemptOutcome,
) -> Result<()> {
    record_at(conn, exercise, outcome, "now")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AttemptOutcome {
    Correct,
    Incorrect,
    Assisted,
    Revealed,
}
impl From<bool> for AttemptOutcome {
    fn from(ok: bool) -> Self {
        if ok { Self::Correct } else { Self::Incorrect }
    }
}

/// Stable scheduling keys. Multiple source games can share a mistake.
/// Repertoire cards have their own persisted state.
#[derive(Clone, Copy)]
pub(crate) enum ExerciseRef<'a> {
    Repertoire {
        card_id: i64,
        only_due: bool,
    },
    Lesson {
        owner: &'a str,
        title: &'a str,
        line: &'a str,
    },
    Puzzle(&'a str),
    Mistake {
        player: &'a str,
        position: &'a str,
        best: &'a str,
    },
    Study {
        user: &'a str,
        board: &'a str,
        revision: i64,
    },
}
fn record_at(
    conn: &Connection,
    exercise: ExerciseRef<'_>,
    outcome: AttemptOutcome,
    now: &str,
) -> Result<()> {
    let version;
    let (kind, owner, item, answer) = match exercise {
        ExerciseRef::Repertoire { card_id, only_due } => {
            return crate::repertoire::schedule_card(conn, card_id, only_due, outcome, now);
        }
        ExerciseRef::Lesson { owner, title, line } => ("lesson", owner, title, line),
        ExerciseRef::Puzzle(id) => ("puzzle", "", id, ""),
        ExerciseRef::Mistake {
            player,
            position,
            best,
        } => ("mistake", player, position, best),
        ExerciseRef::Study {
            user,
            board,
            revision,
        } => {
            version = revision.to_string();
            ("study", user, board, version.as_str())
        }
    };
    let previous = conn
        .query_row(
            "SELECT interval_days,ease,reviews,lapses,due_at<=datetime(?) FROM repetition
         WHERE kind=? AND owner=? AND item=? AND answer=?",
            params![now, kind, owner, item, answer],
            |r| {
                Ok((
                    State {
                        interval: r.get(0)?,
                        ease: r.get(1)?,
                        reviews: r.get(2)?,
                        lapses: r.get(3)?,
                    },
                    r.get::<_, bool>(4)?,
                ))
            },
        )
        .optional()?;
    let state = match previous {
        Some((_, false)) => return Ok(()),
        Some((s, true)) => s,
        None => State::default(),
    }
    .grade(outcome);
    conn.execute("INSERT OR REPLACE INTO repetition(kind,owner,item,answer,due_at,interval_days,ease,reviews,lapses)
        VALUES (?,?,?,?,datetime(?,?),?,?,?,?)",params![kind,owner,item,answer,now,state.delay(),state.interval,state.ease,state.reviews,state.lapses])?;
    Ok(())
}

impl Db {
    pub fn review_queue(&self, names: &[String], user: &str) -> Result<Queue> {
        let mut reader = self.read();
        let conn = reader.savepoint()?;
        let mut queue = Queue::default();
        // Aggregate in SQLite. Only load the next puzzle's board, even in
        // a large imported library. Unattempted puzzles stay out of this list.
        let (cards, card_due, next_card): (i64, i64, Option<String>) = conn.query_row(
            "SELECT count(*),count(*) FILTER(WHERE due_at<=datetime('now')),
             min(due_at) FILTER(WHERE due_at>datetime('now')) FROM repertoire_cards",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?;
        queue.cards = card_due;
        queue.repertoire = conn
            .query_row(
                "SELECT repertoire_id FROM repertoire_cards
            WHERE due_at<=datetime('now') ORDER BY due_at,id LIMIT 1",
                [],
                |r| r.get(0),
            )
            .optional()?;
        let (puzzles,puzzle_due,next_puzzle):(i64,i64,Option<String>)=conn.query_row(
            "SELECT count(*),count(*) FILTER(WHERE due_at<=datetime('now')),
             min(due_at) FILTER(WHERE due_at>datetime('now')) FROM repetition r JOIN puzzles p ON p.id=r.item WHERE kind='puzzle'",[],
            |r|Ok((r.get(0)?,r.get(1)?,r.get(2)?)))?;
        queue.puzzles = puzzle_due;
        queue.puzzle=conn.query_row("SELECT p.id,p.fen,p.moves,p.rating,p.rating_deviation,p.popularity,p.nb_plays,p.themes,p.game_url,p.opening_tags
            FROM repetition r JOIN puzzles p ON p.id=r.item WHERE r.kind='puzzle' AND r.due_at<=datetime('now')
            ORDER BY r.due_at,r.item LIMIT 1",[],row_to_puzzle).optional()?;
        let mut next = next_card.into_iter().chain(next_puzzle).min();
        let mut scheduled = cards + puzzles;
        let mut count = |due: String, ready: bool| {
            scheduled += 1;
            if !ready && next.as_ref().is_none_or(|n| due < *n) {
                next = Some(due);
            }
            ready
        };
        let mut studies=conn.prepare("SELECT p.study_id,p.chapter_id,b.id,b.revision,c.title,r.due_at,r.due_at<=datetime('now')
            FROM repetition r JOIN study_progress p ON p.board_id=r.item AND p.user=r.owner
            JOIN study_chapters c ON c.id=p.chapter_id AND c.study_id=p.study_id
            JOIN boards b ON b.id=p.board_id AND CAST(b.revision AS TEXT)=r.answer
            WHERE r.kind='study' AND p.user=? AND (c.primary_board_id=b.id OR EXISTS(SELECT 1 FROM json_each(c.board_ids_json) WHERE value=b.id))
            AND CASE WHEN json_valid(b.content_json) THEN json_array_length(b.content_json,'$.moves')>0 ELSE 0 END
            ORDER BY r.due_at,b.id")?;
        let mut rows = studies.query([user])?;
        while let Some(row) = rows.next()? {
            if count(row.get(5)?, row.get(6)?) {
                queue.studies += 1;
                if queue.study.is_none() {
                    queue.study = Some(DueStudy {
                        study: row.get(0)?,
                        chapter: row.get(1)?,
                        board: row.get(2)?,
                        revision: row.get(3)?,
                        title: row.get(4)?,
                    });
                }
            }
        }
        if !names.is_empty() {
            // The same player may have reached this position by several
            // move orders. Select the newest eligible source, as Trainer does.
            let sources = crate::exercises::eligible_sources(names);
            let mut stmt=conn.prepare(&format!(
                "WITH eligible AS (SELECT x.game_id,x.ply,r.due_at,
                 row_number() OVER(PARTITION BY r.owner,r.item,r.answer ORDER BY x.game_id DESC,x.ply) AS n
                 {sources} AND r.due_at IS NOT NULL)
                 SELECT game_id,ply,due_at,due_at<=datetime('now') FROM eligible WHERE n=1 ORDER BY due_at,game_id DESC,ply"))?;
            let mut rows = stmt.query(rusqlite::params_from_iter(names))?;
            while let Some(row) = rows.next()? {
                if count(row.get(2)?, row.get(3)?) {
                    queue.mistakes += 1;
                    queue
                        .mistake
                        .get_or_insert((row.get(0)?, row.get::<_, i64>(1)? as usize));
                }
            }
        }
        queue.next_at = next;
        queue.scheduled = scheduled;
        Ok(queue)
    }
}

#[test]
fn free_practice_does_not_move_the_due_boundary() {
    let db = Db::open_memory().unwrap();
    let mut writer = db.conn();
    let conn = writer.savepoint().unwrap();
    let id = ExerciseRef::Puzzle("example");
    for (at, correct) in [
        ("2026-01-01 00:00:00", true),
        ("2026-01-01 23:59:59", false),
        ("2026-01-02 00:00:00", true),
    ] {
        record_at(&conn, id, correct.into(), at).unwrap();
    }
    let row: (String, i64, i64) = conn
        .query_row("SELECT due_at,reviews,lapses FROM repetition", [], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?))
        })
        .unwrap();
    assert_eq!(row, ("2026-01-05 00:00:00".into(), 2, 0));
}
