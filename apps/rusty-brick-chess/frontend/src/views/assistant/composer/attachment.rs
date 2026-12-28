/// A reference the model should see in the turn: a board, a study, a game, a
/// player. Nothing is uploaded; each is a label and a value the message
/// carries.
#[derive(Clone)]
pub(super) struct Attachment {
    pub(super) kind: String,
    pub(super) label: String,
    pub(super) value: String,
}

impl Attachment {
    pub(super) fn new(kind: &str, label: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            kind: kind.to_owned(),
            label: label.into(),
            value: value.into(),
        }
    }
}
