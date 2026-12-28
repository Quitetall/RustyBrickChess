//! Generated from saved reports only. No engine launch on startup or deck reads.
//! Occurrences follow their games through Trash. Practice belongs to the
//! player, position and answer, so a new engine recommendation is due again.
use crate::{Db, Refusal, games::get_game, positions::normalize_variant, tree::variant_start};
use anyhow::Result;
use rbc_wire::{
    Exercise, ExerciseAttempt, ExerciseResult, Game, GameReport, MoveLabel, YourMistake,
};
use rusqlite::{Connection, params, params_from_iter};
use shakmaty::{EnPassantMode, Position, fen::Fen, san::SanPlus, uci::UciMove};
use std::collections::HashMap;

pub(crate) fn migrate_v17(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS review_exercises(
        game_id INTEGER NOT NULL,ply INTEGER NOT NULL,white INTEGER NOT NULL,
        fen TEXT NOT NULL,variant TEXT NOT NULL,played TEXT NOT NULL,best TEXT NOT NULL,
        position TEXT NOT NULL,detail TEXT NOT NULL,PRIMARY KEY(game_id,ply));
        CREATE TABLE IF NOT EXISTS exercise_progress(
        player TEXT COLLATE NOCASE NOT NULL,position TEXT NOT NULL,best TEXT NOT NULL,
        attempts INTEGER NOT NULL,solved INTEGER NOT NULL,PRIMARY KEY(player,position,best));",
    )?;
    // Only walk reviewed games, one report in memory at a time.
    let mut stmt = conn.prepare("SELECT game_id,depth,report_json FROM game_reviews")?;
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        if let Some(game) = get_game(conn, row.get(0)?)? {
            extract(conn, &game, row.get(1)?, &row.get::<_, String>(2)?)?;
        }
    }
    Ok(())
}

pub(crate) fn extract(conn: &Connection, game: &Game, depth: u32, json: &str) -> Result<()> {
    conn.execute("DELETE FROM review_exercises WHERE game_id=?", [game.id])?;
    let Ok(report) = serde_json::from_str::<GameReport>(json) else {
        return Ok(());
    };
    let variant = normalize_variant(game.variant.as_deref());
    let Ok((mut pos, mode)) = variant_start(&game.fen, Some(&variant)) else {
        return Ok(());
    };
    if !report
        .moves
        .iter()
        .map(|m| m.san.as_str())
        .eq(game.moves.split_whitespace())
    {
        return Ok(());
    }
    let mut candidates = Vec::new();
    let mut opening = None;
    for (ply, m) in report.moves.iter().enumerate() {
        let Some(actual) = SanPlus::from_ascii(m.san.as_bytes())
            .ok()
            .and_then(|s| s.san.to_move(&pos).ok())
        else {
            return Ok(());
        };
        let legal = |uci: &str| {
            UciMove::from_ascii(uci.as_bytes())
                .ok()
                .and_then(|u| u.to_move(&pos).ok())
        };
        if m.ply != ply || legal(&m.uci) != Some(actual) {
            return Ok(());
        }
        let fen = Fen::from_position(&pos, EnPassantMode::Legal).to_string();
        if variant == "standard"
            && ply <= 30
            && let Some(found) = crate::classify_opening(&fen)
        {
            opening = Some(found.name);
        }
        if m.lichess.is_serious()
            && let Some(best) = m.best_move.as_deref().and_then(legal)
            && best != actual
            && !pos.is_game_over()
        {
            let mut next = pos.clone();
            next.play_unchecked(best);
            let motif = if next.is_checkmate() {
                "mate"
            } else if best.is_promotion() {
                "promotion"
            } else if next.checkers().count() > 1 {
                "double check"
            } else if next.is_check() && !next.checkers().contains(best.to()) {
                "discovered check"
            } else if (next.board().attacks_from(best.to())
                & next.board().by_color(next.turn())
                & !next.board().pawns())
            .count()
                >= 2
            {
                "fork"
            } else if best.is_capture() {
                "capture"
            } else if next.is_check() {
                "check"
            } else if m.win_before >= 70. && m.win_after <= 50. {
                "advantage"
            } else {
                "quiet"
            };
            let phase = if pos.board().occupied().count() <= 12 {
                "endgame"
            } else if pos.fullmoves().get() <= 10 {
                "opening"
            } else {
                "middle"
            };
            let detail = Exercise {
                variant: variant.clone(),
                phase: phase.into(),
                motif: motif.into(),
                opening: opening.clone(),
                blunder: m.lichess == MoveLabel::Blunder,
                before: m.win_before,
                after: m.win_after,
                depth,
                occurrences: 1,
                ..Default::default()
            };
            // Keep castling, legal en passant and any variant counters.
            let key = format!("{}|{}", variant, fen.rsplitn(3, ' ').last().unwrap_or(&fen));
            candidates.push((
                ply,
                pos.turn().is_white(),
                fen,
                UciMove::from_move(best, mode).to_string(),
                key,
                detail,
            ));
        }
        pos.play_unchecked(actual);
    }
    let mut insert = conn.prepare(
        "INSERT INTO review_exercises(game_id,ply,white,fen,variant,played,best,position,detail)
        VALUES (?,?,?,?,?,?,?,?,?)",
    )?;
    for (ply, white, fen, best, key, detail) in candidates {
        insert.execute(params![
            game.id,
            ply as i64,
            white,
            fen,
            variant,
            report.moves[ply].san,
            best,
            key,
            serde_json::to_string(&detail)?
        ])?;
    }
    Ok(())
}

impl Db {
    /// Merge transpositions with the same answer. Follow current player tags,
    /// including names linked after the review and excluding self-play.
    pub fn exercises(&self, names: &[String]) -> Result<Vec<YourMistake>> {
        self.exercise_rows(names, None)
    }

    /// Pick one eligible exercise without materializing the entire deck.
    /// The due queue identifies the newest source of a transposition.
    pub fn suggested_exercise(
        &self,
        names: &[String],
        preferred: Option<(i64, usize)>,
    ) -> Result<Option<YourMistake>> {
        Ok(self
            .exercise_rows(names, Some(preferred.unwrap_or((-1, 0))))?
            .pop())
    }
    fn exercise_rows(
        &self,
        names: &[String],
        pick: Option<(i64, usize)>,
    ) -> Result<Vec<YourMistake>> {
        let conn = self.read();
        if names.is_empty() {
            return Ok(vec![]);
        }

        let sources = eligible_sources(names);
        let mut args = names
            .iter()
            .cloned()
            .map(rusqlite::types::Value::Text)
            .collect::<Vec<_>>();
        let (count, order) = if let Some((game, ply)) = pick {
            args.extend([
                rusqlite::types::Value::Integer(game),
                rusqlite::types::Value::Integer(ply as i64),
            ]);
            (
                "count(*) OVER (PARTITION BY CASE WHEN x.white THEN g.white ELSE g.black END COLLATE NOCASE,x.position,x.best)",
                "AND (coalesce(p.solved,0)=0 OR r.due_at<=datetime('now'))
             ORDER BY (x.game_id=? AND x.ply=?) DESC,x.game_id DESC,x.ply LIMIT 1",
            )
        } else {
            ("1", "ORDER BY x.game_id DESC,x.ply")
        };
        let mut stmt=conn.prepare(&format!(
            "SELECT x.game_id,x.ply,x.fen,x.white,g.white,g.black,x.played,x.best,x.position,x.detail,
             coalesce(p.attempts,0),coalesce(p.solved,0),r.due_at,coalesce(r.due_at<=datetime('now'),0),{count}
             {sources} {order}"))?;
        let mut rows = stmt.query(params_from_iter(args))?;
        let mut deck: Vec<YourMistake> = Vec::new();
        let mut index = HashMap::<(String, String, String), usize>::new();
        while let Some(row) = rows.next()? {
            let white: bool = row.get(3)?;
            let best: String = row.get(7)?;
            let player: String = row.get(if white { 4 } else { 5 })?;
            let key = (player.to_ascii_lowercase(), row.get(8)?, best.clone());
            if let Some(i) = index.get(&key) {
                if let Some(info) = &mut deck[*i].exercise {
                    info.occurrences += 1;
                }
                continue;
            }
            let mut info: Exercise = serde_json::from_str(&row.get::<_, String>(9)?)?;
            info.occurrences = usize::try_from(row.get::<_, i64>(14)?)?;
            info.attempts = row.get(10)?;
            info.solved = row.get(11)?;
            info.due_at = row.get(12)?;
            info.due = row.get(13)?;
            index.insert(key, deck.len());
            deck.push(YourMistake {
                game_id: row.get(0)?,
                ply: row.get::<_, i64>(1)? as usize,
                fen: row.get(2)?,
                as_white: white,
                opponent: row.get(if white { 5 } else { 4 })?,
                played: row.get(6)?,
                best,
                exercise: Some(info),
            });
        }
        Ok(deck)
    }

    pub fn record_exercise(&self, a: &ExerciseAttempt) -> Result<()> {
        self.write(|tx| record_in(tx, a))
    }
}

/// Both the deck and schedule exclude self-play and use the same player aliases.
pub(crate) fn eligible_sources(names: &[String]) -> String {
    let bind = (1..=names.len())
        .map(|i| format!("?{i}"))
        .collect::<Vec<_>>()
        .join(",");
    format!("             FROM review_exercises x JOIN games g ON x.game_id=g.id
             LEFT JOIN exercise_progress p ON p.position=x.position AND p.best=x.best
              AND p.player=CASE WHEN x.white THEN g.white ELSE g.black END
             LEFT JOIN repetition r ON r.kind='mistake' AND r.owner=p.player AND r.item=p.position AND r.answer=p.best
             WHERE CASE WHEN x.white THEN g.white ELSE g.black END COLLATE NOCASE IN ({bind})
              AND CASE WHEN x.white THEN g.black ELSE g.white END COLLATE NOCASE NOT IN ({bind})
")
}

pub(crate) fn record_in(tx: &Connection, a: &ExerciseAttempt) -> Result<()> {
    let solved = matches!(a.result, ExerciseResult::Solved | ExerciseResult::Close);
    let updated=tx.execute(
                "INSERT INTO exercise_progress(player,position,best,attempts,solved)
                 SELECT CASE WHEN x.white THEN g.white ELSE g.black END,x.position,x.best,1,?1
                 FROM review_exercises x JOIN games g ON g.id=x.game_id
                 WHERE x.game_id=?2 AND x.ply=?3 AND x.fen=?4 AND x.best=?5 AND x.variant=?6 AND x.played=?7
                 ON CONFLICT(player,position,best) DO UPDATE SET attempts=attempts+1, solved=max(solved,excluded.solved)",
                 params![solved,a.game_id,a.ply as i64,a.fen,a.best,a.variant,a.played])?;
    if updated == 0 {
        return Err(Refusal::Invalid("Review changed. Reopen the exercise.".into()).into());
    }
    let (player,key):(String,String)=tx.query_row("SELECT CASE WHEN x.white THEN g.white ELSE g.black END,x.position FROM review_exercises x JOIN games g ON x.game_id=g.id WHERE x.game_id=? AND x.ply=?",params![a.game_id,a.ply as i64],|r|Ok((r.get(0)?,r.get(1)?)))?;
    crate::repetition::record(
        tx,
        crate::repetition::ExerciseRef::Mistake {
            player: &player,
            position: &key,
            best: &a.best,
        },
        if matches!(a.result, ExerciseResult::Revealed) {
            crate::repetition::AttemptOutcome::Revealed
        } else {
            solved.into()
        },
    )
}
