use super::*;
use shakmaty::{
    CastlingMode, EnPassantMode, Position,
    fen::Fen,
    san::SanPlus,
    uci::UciMove,
    variant::{Variant, VariantPosition},
};
pub(super) struct Game {
    pub pos: VariantPosition,
    start: String,
    variant: Variant,
    moves: Vec<String>,
    uci: Vec<String>,
    seen: Vec<String>,
    result: String,
    draw: Option<usize>,
    pub revision: u64,
    pub last: String,
}
fn key(pos: &VariantPosition) -> String {
    let s = Fen::from_position(pos, EnPassantMode::Legal).to_string();
    s.rsplitn(3, ' ').last().unwrap_or(&s).to_string()
}
impl Game {
    pub fn new(variant: &str, start: &str) -> Result<Self, ApiError> {
        let variant = Variant::from_uci(variant).map_err(|_| bad("Unknown variant"))?;
        let pos = if start.trim().is_empty() {
            VariantPosition::new(variant)
        } else {
            let fen = start.parse::<Fen>().map_err(|_| bad("Invalid FEN"))?;
            VariantPosition::from_setup(variant, fen.into_setup(), CastlingMode::Standard)
                .map_err(|_| bad("Illegal position for this variant"))?
        };
        if pos.is_game_over() || pos.halfmoves() >= 100 {
            return Err(bad("Choose a playable position"));
        }
        Ok(Self {
            variant,
            start: Fen::from_position(&pos, EnPassantMode::Legal).to_string(),
            seen: vec![key(&pos)],
            pos,
            moves: vec![],
            uci: vec![],
            result: "*".into(),
            revision: 0,
            last: String::new(),
            draw: None,
        })
    }
    pub fn follows(&self, old: &Self) -> bool {
        self.start == old.start
            && self.variant == old.variant
            && self.uci.starts_with(&old.uci)
            && (old.result == "*" || self.result == old.result && self.uci == old.uci)
    }
    pub fn snapshot(&self) -> Value {
        json!({"version":1,"start":self.start,"variant":self.variant.uci(),"moves":self.uci,"result":self.result})
    }
    pub fn restore(v: &Value) -> Result<Self, ApiError> {
        let invalid = || bad("Invalid device snapshot");
        if v["version"] != 1 {
            return Err(invalid());
        }
        let mut game = Self::new(
            v["variant"].as_str().ok_or_else(invalid)?,
            v["start"].as_str().ok_or_else(invalid)?,
        )?;
        for mv in v["moves"]
            .as_array()
            .filter(|m| m.len() <= 1024)
            .ok_or_else(invalid)?
        {
            game.act(
                game.turn(),
                &Input {
                    action: "move".into(),
                    revision: Some(game.revision),
                    text: mv.as_str().ok_or_else(invalid)?.to_string(),
                    ..Default::default()
                },
            )?;
        }
        let result = v["result"].as_str().ok_or_else(invalid)?;
        if !matches!(result, "*" | "1-0" | "0-1" | "1/2-1/2")
            || (game.result != "*" && game.result != result)
        {
            return Err(invalid());
        }
        game.result = result.to_owned();
        Ok(game)
    }

    pub fn turn(&self) -> usize {
        usize::from(self.pos.turn().is_black())
    }
    fn pgn(&self) -> String {
        let fields = self.start.split_whitespace().collect::<Vec<_>>();
        let offset = usize::from(fields.get(1) == Some(&"b"));
        let first = fields
            .last()
            .and_then(|n| n.parse::<u64>().ok())
            .unwrap_or(1);
        let mut text = format!(
            "[Event \"RBC Table\"]\n[White \"White\"]\n[Black \"Black\"]\n[Variant \"{}\"]\n[SetUp \"1\"]\n[FEN \"{}\"]\n[Result \"{}\"]\n\n",
            self.variant.uci(),
            self.start,
            self.result
        );
        for (i, m) in self.moves.iter().enumerate() {
            if (offset + i).is_multiple_of(2) {
                text.push_str(&format!("{}. ", first + (offset + i) as u64 / 2));
            } else if i == 0 {
                text.push_str(&format!("{first}... "));
            }
            text.push_str(m);
            text.push(' ');
        }
        text + &self.result
    }
    pub fn view(&self) -> Value {
        let legal = if self.result == "*" {
            self.pos
                .legal_moves()
                .iter()
                .map(|m| UciMove::from_move(*m, CastlingMode::Standard).to_string())
                .collect::<Vec<_>>()
        } else {
            vec![]
        };
        json!({"variant":self.variant.uci(),"start":self.start,"fen":Fen::from_position(&self.pos,EnPassantMode::Legal).to_string(),"moves":self.moves,"legal":legal,"turn":self.turn(),"last":self.last,"revision":self.revision,"result":self.result,"draw":self.draw,"pgn":self.pgn()})
    }
    pub fn act(&mut self, seat: usize, input: &Input) -> Result<(), ApiError> {
        if seat > 1 || self.result != "*" || input.revision != Some(self.revision) {
            return Err(ApiError::Conflict(
                "Position changed or seat unavailable".into(),
            ));
        }
        match input.action.as_str() {
            "resign" => self.result = if seat == 0 { "0-1" } else { "1-0" }.into(),
            "draw" => {
                if self.draw == Some(1 - seat) {
                    self.result = "1/2-1/2".into()
                } else {
                    self.draw = Some(seat)
                }
            }
            "withdraw" if self.draw == Some(seat) => self.draw = None,
            "move" | "sensor" if seat == self.turn() => {
                let mv = if input.action == "sensor" {
                    let placement = input.text.split_whitespace().next().unwrap_or("");
                    let mut candidates = self.pos.legal_moves().into_iter().filter(|&m| {
                        let mut next = self.pos.clone();
                        next.play_unchecked(m);
                        Fen::from_position(&next, EnPassantMode::Legal)
                            .to_string()
                            .split_whitespace()
                            .next()
                            == Some(placement)
                    });
                    let one = candidates
                        .next()
                        .ok_or_else(|| bad("Board does not match a legal move"))?;
                    if candidates.next().is_some() {
                        return Err(bad("Ambiguous board. Send the move in UCI."));
                    }
                    one
                } else {
                    input
                        .text
                        .trim()
                        .parse::<UciMove>()
                        .ok()
                        .and_then(|u| u.to_move(&self.pos).ok())
                        .ok_or_else(|| bad("Illegal move"))?
                };
                self.last = UciMove::from_move(mv, CastlingMode::Standard).to_string();
                self.moves
                    .push(SanPlus::from_move(self.pos.clone(), mv).to_string());
                self.uci.push(self.last.clone());
                self.pos.play_unchecked(mv);
                self.seen.push(key(&self.pos));
                self.result = self.pos.outcome().as_str().into();
                if self.result == "*"
                    && (self.pos.halfmoves() >= 100
                        || self.moves.len() >= 1024
                        || self
                            .seen
                            .iter()
                            .filter(|v| Some(*v) == self.seen.last())
                            .count()
                            >= 3)
                {
                    self.result = "1/2-1/2".into();
                }
                if self.draw != Some(seat) {
                    self.draw = None
                }
            }
            _ => return Err(bad("Not your turn or unsupported action")),
        }
        self.revision += 1;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn apply(g: &mut Game, seat: usize, text: &str) -> bool {
        g.act(
            seat,
            &Input {
                action: "move".into(),
                revision: Some(g.revision),
                text: text.into(),
                ..Default::default()
            },
        )
        .is_ok()
    }
    #[test]
    fn variants_and_stale_positions() {
        for v in [
            "chess",
            "atomic",
            "antichess",
            "kingofthehill",
            "3check",
            "racingkings",
            "horde",
            "crazyhouse",
        ] {
            let mut g = Game::new(v, "").unwrap();
            let u = g.view()["legal"][0].as_str().unwrap().to_string();
            assert!(!apply(&mut g, 2, &u));
            assert!(!apply(&mut g, 1, &u));
            assert!(apply(&mut g, 0, &u));
            assert!(
                g.act(
                    1,
                    &Input {
                        revision: Some(0),
                        action: "resign".into(),
                        ..Default::default()
                    }
                )
                .is_err()
            );
            assert!(g.pgn().contains(&g.moves[0]));
        }
    }
    #[test]
    fn sync_does_not_replace_divergent_lines() {
        let mut a = Game::new("chess", "").unwrap();
        let mut b = Game::restore(&a.snapshot()).unwrap();
        assert!(apply(&mut a, 0, "e2e4"));
        assert!(a.follows(&b));
        assert!(!b.follows(&a));
        assert!(apply(&mut b, 0, "d2d4"));
        assert!(!a.follows(&b));
        let mut corrupt = b.snapshot();
        corrupt["moves"] = json!(["a2a6"]);
        assert!(Game::restore(&corrupt).is_err());
    }
    #[test]
    fn board_input_is_checked_and_mate_ends_play() {
        let mut g = Game::new("chess", "").unwrap();
        for placement in ["bad", "rnbqkbnr/pppppppp/8/8/8/5P2/PPPPP1PP/RNBQKBNR"] {
            let r = g.act(
                0,
                &Input {
                    action: "sensor".into(),
                    text: placement.into(),
                    revision: Some(0),
                    ..Default::default()
                },
            );
            assert_eq!(r.is_ok(), placement != "bad");
        }
        for (s, m) in [(1, "e7e5"), (0, "g2g4"), (1, "d8h4")] {
            assert!(apply(&mut g, s, m))
        }
        assert_eq!(g.result, "0-1");
        assert!(!apply(&mut g, 0, "a2a3"));
    }
}
