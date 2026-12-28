//! Bound each scan and count a game only once, even after repetition.
use crate::{
    Db, Refusal,
    positions::{board_squares, normalize_key},
};
use anyhow::{Result, ensure};
use rbc_wire::research::*;
use rusqlite::params;
use std::collections::BTreeMap;

fn count(score: &mut Score, result: &str, white: bool) {
    match result {
        "1-0" | "0-1" if (result == "1-0") == white => score.wins += 1,
        "1-0" | "0-1" => score.losses += 1,
        "1/2-1/2" => score.draws += 1,
        _ => score.unfinished += 1,
    }
}
fn matches(scope: Scope, key: &str, target: &str, pieces: &[Option<char>; 64]) -> bool {
    match scope {
        Scope::Exact => key == target,
        Scope::Pawns => board_squares(key).iter().zip(pieces).all(|(a, b)| {
            a.filter(|p| p.eq_ignore_ascii_case(&'p')) == b.filter(|p| p.eq_ignore_ascii_case(&'p'))
        }),
        Scope::Contains => board_squares(key)
            .iter()
            .zip(pieces)
            .all(|(a, b)| b.is_none() || a == b),
        Scope::Material => {
            let material = |v: &[Option<char>]| {
                let mut m = v.iter().flatten().copied().collect::<Vec<_>>();
                m.sort_unstable();
                m
            };
            material(&board_squares(key)) == material(pieces)
        }
        _ => false,
    }
}
impl Db {
    pub fn research(&self, q: &Query) -> Result<Report> {
        let player = q.player.trim();
        let player_filter = !player.is_empty() && q.scope != Scope::Novelty;
        let max = if q.max_ply == 0 { 256 } else { q.max_ply };
        let invalid = || Refusal::Invalid("Check the player, game, ply range or position.".into());
        ensure!(
            max <= 512 && q.min_ply <= max && player.len() <= 200 && q.fen.len() <= 256,
            invalid()
        );
        let target = match q.scope {
            Scope::Opponent => {
                ensure!(player_filter, invalid());
                String::new()
            }
            Scope::Novelty => {
                ensure!(q.game.is_some_and(|i| i > 0), invalid());
                String::new()
            }
            Scope::Contains => {
                let board = q.fen.split_whitespace().next().unwrap_or_default();
                ensure!(
                    board.split('/').count() == 8
                        && board.split('/').all(|row| row
                            .chars()
                            .map(|c| if "pnbrqkPNBRQK".contains(c) {
                                1
                            } else if ('1'..='8').contains(&c) {
                                c.to_digit(10).unwrap_or(0)
                            } else {
                                99
                            })
                            .sum::<u32>()
                            == 8)
                        && board.chars().any(|c| c.is_ascii_alphabetic()),
                    invalid()
                );
                board.to_owned()
            }
            _ => normalize_key(&q.fen)?,
        };
        let pieces = board_squares(&target);
        let mut out = Report::default();
        let mut groups = BTreeMap::<String, Group>::new();
        let c = self.read();
        let mut games=c.prepare("SELECT id,white,black,result,coalesce(date,''),moves FROM games g WHERE coalesce(nullif(lower(variant),''),'standard')='standard'
AND (?1 IS NULL OR id=?1)
AND (?2 IS NULL OR ((?3 IS NOT 0 AND white=?2 COLLATE NOCASE) OR (?3 IS NOT 1 AND black=?2 COLLATE NOCASE)))
AND (?4 IS NULL OR CAST(substr(date,1,4) AS INTEGER)>=?4)
AND (?5 IS NULL OR EXISTS(SELECT 1 FROM collection_games WHERE game_id=g.id AND collection_id=?5))
AND (?6 IS NULL OR EXISTS(SELECT 1 FROM positions WHERE game_id=g.id AND key=?6 AND ply BETWEEN ?7 AND ?8))
ORDER BY id DESC LIMIT 501 OFFSET ?9")?;
        let novelty = q.scope == Scope::Novelty;
        let mut rows = games.query(params![
            q.game.filter(|_| novelty),
            player_filter.then_some(player),
            q.white,
            q.since.filter(|_| !novelty),
            q.collection.filter(|_| !novelty),
            (q.scope == Scope::Exact).then_some(&target),
            q.min_ply as i64,
            max as i64,
            q.offset
        ])?;
        let mut positions =
            c.prepare("SELECT ply,key,uci FROM positions WHERE game_id=? AND ply<=? ORDER BY ply")?;
        let mut reference=c.prepare("SELECT b.uci,count(DISTINCT a.game_id) AS n FROM positions a JOIN positions b ON b.game_id=a.game_id AND b.ply=a.ply+1 JOIN games g ON g.id=a.game_id WHERE a.key=?1 AND a.game_id<>?2 AND (?3 IS NULL OR EXISTS(SELECT 1 FROM collection_games WHERE collection_id=?3 AND game_id=a.game_id)) AND coalesce(nullif(lower(g.variant),''),'standard')='standard' GROUP BY b.uci ORDER BY n DESC,b.uci")?;
        while let Some(row) = rows.next()? {
            if out.sampled == 500 {
                out.limited = true;
                break;
            }
            out.sampled += 1;
            let game: i64 = row.get(0)?;
            let w: String = row.get(1)?;
            let b: String = row.get(2)?;
            let result: String = row.get(3)?;
            let date: String = row.get(4)?;
            let moves: String = row.get(5)?;
            let white =
                !player_filter || (q.white != Some(false) && w.eq_ignore_ascii_case(player));
            let mut plies = positions.query(params![
                game,
                max.min(if q.scope == Scope::Opponent {
                    24
                } else if novelty {
                    60
                } else {
                    512
                }) as i64
            ])?;
            let mut previous = String::new();
            let mut opening = String::new();
            let mut chosen = None;
            while let Some(r) = plies.next()? {
                let ply = r.get::<_, u32>(0)? as usize;
                let key: String = r.get(1)?;
                if q.scope == Scope::Opponent {
                    if ply > 0
                        && let Some(book) = crate::classify_opening(&format!("{key} 0 1"))
                    {
                        opening = format!("{} {}", book.eco, book.name);
                        chosen = Some((ply, key, vec![]));
                    } else if chosen.is_none() {
                        chosen = Some((ply, key, vec![]));
                    }
                    continue;
                }
                if novelty && ply > 0 {
                    let played: String = r.get(2)?;
                    let alternatives = reference
                        .query_map(params![previous, game, q.collection], |r| {
                            Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))
                        })?
                        .collect::<rusqlite::Result<Vec<_>>>()?;
                    let new_move = !alternatives.iter().any(|(m, _)| m == &played);
                    if new_move && !alternatives.is_empty() {
                        chosen = Some((ply, key, alternatives));
                        break;
                    }
                } else if ply >= q.min_ply && matches(q.scope, &key, &target, &pieces) {
                    chosen = Some((ply, key, vec![]));
                    break;
                }
                previous = key;
            }
            let Some((ply, key, replies)) = chosen else {
                continue;
            };
            let tokens = moves.split_whitespace().collect::<Vec<_>>();
            let label = if q.scope == Scope::Opponent {
                let side = if white { "W" } else { "B" };
                format!(
                    "{} · {} · {}",
                    side,
                    tokens.iter().take(4).copied().collect::<Vec<_>>().join(" "),
                    opening
                )
            } else {
                tokens.get(ply).copied().unwrap_or("—").to_string()
            };
            let group = groups.entry(label.clone()).or_insert_with(|| Group {
                label,
                game,
                ply,
                ..Default::default()
            });
            count(&mut group.score, &result, white);
            count(&mut out.total, &result, white);
            out.examples.push(Example {
                game,
                ply,
                fen: format!("{key} 0 1"),
                players: format!("{w} – {b}"),
                date,
                result,
                line: tokens
                    .into_iter()
                    .take(ply.min(60))
                    .collect::<Vec<_>>()
                    .join(" "),
                replies,
            });
        }
        out.groups = groups.into_values().collect();
        out.groups
            .sort_by_key(|g| std::cmp::Reverse(g.score.games()));
        Ok(out)
    }
}
