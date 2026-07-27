// distribution.rs: D2 — handoffs to distributors/PROs

use crate::block::Block as D1Block;
use sha2::{Digest, Sha256};
use serde::{Serialize, Deserialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DistributionBlock {
    pub index: u64,
    pub d1_session_hash: String,
    pub distributor: String,
    pub timestamp: u64,
    pub previous_hash: String,
    pub hash: String,
}

impl DistributionBlock {
    pub fn calculate_hash(index: u64, d1_session_hash: &str, distributor: &str,
                          timestamp: u64, previous_hash: &str) -> String {
        let payload = format!("{}|{}|{}|{}|{}",
            index, d1_session_hash, distributor, timestamp, previous_hash);
        let mut hasher = Sha256::new();
        hasher.update(payload.as_bytes());
        hasher.finalize().iter().map(|b| format!("{:02x}", b)).collect()
    }
}

pub struct DistributionLedger {
    pub blocks: Vec<DistributionBlock>,
}

impl DistributionLedger {
    pub fn new() -> DistributionLedger {
        DistributionLedger { blocks: vec![] }
    }

    fn tip(&self) -> String {
        self.blocks.last().map(|b| b.hash.clone()).unwrap_or_else(|| "D2_ORIGIN".into())
    }

    pub fn handoff(&mut self, d1_block: &D1Block, distributor: &str, timestamp: u64) -> String {
        let index = self.blocks.len() as u64;
        let previous_hash = self.tip();
        let hash = DistributionBlock::calculate_hash(
            index, &d1_block.hash, distributor, timestamp, &previous_hash);
        self.blocks.push(DistributionBlock {
            index,
            d1_session_hash: d1_block.hash.clone(),
            distributor: distributor.into(),
            timestamp,
            previous_hash,
            hash: hash.clone(),
        });
        hash
    }
}