// root_layer.rs: D3 — rolling root, replayable from stored inputs

use sha2::{Digest, Sha256};

pub const D3_ORIGIN: &str = "D3_ORIGIN";

pub struct RootLayer {
    pub root: String,
    pub notches: u64,
    pub inputs: Vec<String>,          // kept so history replays from origin
    pub checkpoints: Vec<Checkpoint>,
}

#[derive(Clone, Debug)]
pub struct Checkpoint {
    pub root: String,
    pub notches: u64,
    pub published_at: u64,
}

fn fold(root: &str, input: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(format!("{}{}", root, input).as_bytes());
    hasher.finalize().iter().map(|b| format!("{:02x}", b)).collect()
}

impl RootLayer {
    pub fn new() -> RootLayer {
        RootLayer {
            root: D3_ORIGIN.into(),
            notches: 0,
            inputs: vec![],
            checkpoints: vec![],
        }
    }

    pub fn push(&mut self, snapshot: &str) {
        self.root = fold(&self.root, snapshot);
        self.inputs.push(snapshot.to_string());
        self.notches += 1;
    }

    // intermediate roots in order — used to verify D4's Snapshot events
    pub fn replay_roots(&self) -> Vec<String> {
        let mut root = String::from(D3_ORIGIN);
        let mut out = Vec::with_capacity(self.inputs.len());
        for input in &self.inputs {
            root = fold(&root, input);
            out.push(root.clone());
        }
        out
    }

    pub fn publish_checkpoint(&mut self, at: u64) {
        self.checkpoints.push(Checkpoint {
            root: self.root.clone(),
            notches: self.notches,
            published_at: at,
        });
    }

    // re-fold from origin; if it doesn't land on current root, history was rewritten
    pub fn verify_history(&self) -> bool {
        self.replay_roots().last().map(|r| r == &self.root)
            .unwrap_or(self.root == D3_ORIGIN)
    }

    pub fn verify_against_checkpoint(&self, cp: &Checkpoint) -> bool {
        let roots = self.replay_roots();
        match roots.get(cp.notches.saturating_sub(1) as usize) {
            Some(r) => r == &cp.root,
            None => cp.notches == 0 && cp.root == D3_ORIGIN,
        }
    }
}