// pedal_chain.rs: D4 — the anchor. Records every move in order, chains to the last.

use sha2::{Digest, Sha256};
use serde::{Serialize, Deserialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum EventKind {
    Seal,
    Handoff,
    Snapshot,
    RejectedSignature,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PedalBlock {
    pub index: u64,
    pub kind: EventKind,
    pub ref_hash: String,   // what's being witnessed (entry_id, d2 hash, d3 root)
    pub detail: String,
    pub timestamp: u64,
    pub previous_hash: String,
    pub hash: String,
}

impl PedalBlock {
    pub fn new(index: u64, kind: EventKind, ref_hash: String, detail: String,
               timestamp: u64, previous_hash: String) -> PedalBlock {
        let hash = PedalBlock::calculate_hash(
            index, &kind, &ref_hash, &detail, timestamp, &previous_hash);
        PedalBlock { index, kind, ref_hash, detail, timestamp, previous_hash, hash }
    }

    pub fn calculate_hash(index: u64, kind: &EventKind, ref_hash: &str, detail: &str,
                          timestamp: u64, previous_hash: &str) -> String {
        let payload = format!("{}|{:?}|{}|{}|{}|{}",
            index, kind, ref_hash, detail, timestamp, previous_hash);
        let mut hasher = Sha256::new();
        hasher.update(payload.as_bytes());
        hasher.finalize().iter().map(|b| format!("{:02x}", b)).collect()
    }
}

pub struct PedalChain {
    pub blocks: Vec<PedalBlock>,
}

impl PedalChain {
    pub fn new() -> PedalChain {
        let genesis = PedalBlock::new(
            0, EventKind::Seal, "0".into(), "PEDAL_ORIGIN".into(), 0, "0".into());
        PedalChain { blocks: vec![genesis] }
    }

    pub fn latest(&self) -> &PedalBlock {
        self.blocks.last().unwrap()
    }

    pub fn tip_hash(&self) -> String {
        self.latest().hash.clone()
    }

    pub fn record(&mut self, kind: EventKind, ref_hash: &str, detail: &str,
                  timestamp: u64) -> String {
        let index = self.blocks.len() as u64;
        let previous_hash = self.tip_hash();
        let block = PedalBlock::new(
            index, kind, ref_hash.into(), detail.into(), timestamp, previous_hash);
        let h = block.hash.clone();
        self.blocks.push(block);
        h
    }

    pub fn audit(&self) -> Vec<crate::chain::TamperReport> {
        let mut reports = vec![];
        for i in 1..self.blocks.len() {
            let c = &self.blocks[i];
            let p = &self.blocks[i - 1];
            let recomputed = PedalBlock::calculate_hash(
                c.index, &c.kind, &c.ref_hash, &c.detail, c.timestamp, &c.previous_hash);
            if c.hash != recomputed {
                reports.push(crate::chain::TamperReport {
                    layer: "D4".into(), index: i, entry_id: c.detail.clone(),
                    reason: format!("pedal event altered ({:?} at notch {})", c.kind, c.index),
                });
            }
            if c.previous_hash != p.hash {
                reports.push(crate::chain::TamperReport {
                    layer: "D4".into(), index: i, entry_id: c.detail.clone(),
                    reason: "broken link to the previous pedal block".into(),
                });
            }
        }
        reports
    }

    pub fn is_valid(&self) -> bool { self.audit().is_empty() }
}