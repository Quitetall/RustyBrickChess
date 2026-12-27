use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Limits {
    pub jobs: u32,
    pub threads: u32,
    pub hash_mb: u32,
}
impl Limits {
    pub fn valid(self) -> bool {
        (1..=16).contains(&self.jobs)
            && (1..=256).contains(&self.threads)
            && (16..=65536).contains(&self.hash_mb)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Job {
    pub id: u64,
    pub kind: String,
    pub threads: u32,
    pub hash_mb: u32,
    pub running: bool,
    pub cancelling: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Snapshot {
    pub limits: Limits,
    pub jobs: Vec<Job>,
}
