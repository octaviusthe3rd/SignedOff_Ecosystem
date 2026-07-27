// block.rs: one sealed session on D1. Two-step build: draft (UUID, no hash) → seal (fold pedal_ref, hash)

use crate::agreement::Agreement;
use sha2::{Digest, Sha256};
use uuid::Uuid;
use serde::{Serialize, Deserialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Block {
    pub entry_id: String,      // UUID — exists before any hash, D4 witnesses this
    pub timestamp: u64,
    pub agreement: Agreement,
    pub previous_hash: String,
    pub pedal_ref: String,     // D4's witness hash, folded into our hash
    pub hash: String,
}

impl Block {
    pub fn draft(agreement: Agreement, previous_hash: String, timestamp: u64) -> Block {
        Block {
            entry_id: Uuid::new_v4().to_string(),
            timestamp,
            agreement,
            previous_hash,
            pedal_ref: String::new(),
            hash: String::new(),
        }
    }

    // D4 has witnessed by entry_id, now fold pedal_ref and lock it in
    pub fn seal_with_pedal(&mut self, pedal_ref: String) {
        self.pedal_ref = pedal_ref;
        self.hash = Block::calculate_hash(
            &self.entry_id, self.timestamp, &self.agreement,
            &self.previous_hash, &self.pedal_ref,
        );
    }

    pub fn calculate_hash(
        entry_id: &str,
        timestamp: u64,
        agreement: &Agreement,
        previous_hash: &str,
        pedal_ref: &str,
    ) -> String {
        let payload = format!(
            "{}|{}|{}|{}|{}",
            entry_id, timestamp, agreement.canonical(), previous_hash, pedal_ref
        );
        let mut hasher = Sha256::new();
        hasher.update(payload.as_bytes());
        hasher.finalize().iter().map(|b| format!("{:02x}", b)).collect()
    }
}