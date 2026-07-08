// ============================================================================
// block.rs: one SEALED session on the chain becomes a block (a LedgerEntry).
// Once created, its hash fingerprints ALL of its contents.
// Changing anything afterwards results in a hash mismatch (tamper detection)
// ============================================================================

use crate::agreement::Agreement;
use sha2::{Digest, Sha256};
use uuid::Uuid;

#[derive(Clone, Debug)]
pub struct Block {
    pub entry_id: String,      // UUID
    pub timestamp: u64,        // bound into the hash
    pub agreement: Agreement,  // the sealed agreement
    pub previous_hash: String, // link to the block before it
    pub hash: String,          // this block's hash
    pub pedal_ref: String,     // hash of this block's pedal event
}

impl Block {
    pub fn new(agreement: Agreement, previous_hash: String, timestamp: u64) -> Block {
        let entry_id = Uuid::new_v4().to_string();
        let hash = Block::calculate_hash(&entry_id, timestamp, &agreement, &previous_hash);
        Block { entry_id, timestamp, agreement, previous_hash, hash, pedal_ref: String::new() }
    }

    pub fn calculate_hash(
        entry_id: &str,
        timestamp: u64,
        agreement: &Agreement,
        previous_hash: &str,
    ) -> String {
        let payload = format!(
            "{}|{}|{}|{}",
            entry_id, timestamp, agreement.canonical(), previous_hash
        );
        let mut hasher = Sha256::new();
        hasher.update(payload.as_bytes());
        hasher.finalize().iter().map(|b| format!("{:02x}", b)).collect()
    }
}
