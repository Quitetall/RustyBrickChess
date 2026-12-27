/// The marks the study editor shows for PGN's NAGs. Any other NAG is kept as
/// `$n`, which reads back as the same NAG.
pub const MARKS: [(u32, &str); 17] = [
    (1, "!"),
    (2, "?"),
    (3, "!!"),
    (4, "??"),
    (5, "!?"),
    (6, "?!"),
    (7, "□"),
    (10, "="),
    (13, "∞"),
    (14, "+="),
    (15, "=+"),
    (16, "±"),
    (17, "∓"),
    (18, "+-"),
    (19, "-+"),
    (22, "⨀"),
    (146, "N"),
];
