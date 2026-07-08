// ============================================================================
// root_layer.rs: D3, the ROOT
//
// CHAIN OF THE BICYCLE:
//   Each time D1 seals a new block, it PUSHES that block's hash onto D3.
//   D3 folds it into a single rolling root:  
//      - root = SHA256(old_root + hash)
//   The root is a fingerprint of the ENTIRE history of D1.
//      - One pedal block = one notch on the gear (root advances).
//
// AUTONOMY: D3 advances on the event of a seal.
//
// EXTERNAL CHECKPOINT: We can freeze the current root as a "published"checkpoint. 
// Once published, D3 can not rewind past it as a copy is already distibuted.
// Verifying against the ledger is BINARY. 
// The history will either still fold to the published root, or it does not.
// ============================================================================

use sha2::{Digest, Sha256};

pub struct RootLayer {
    pub root: String,                 // the current rolling root
    pub notches: u64,                 // how many pushes folded in
    pub checkpoints: Vec<Checkpoint>, // externally "published" roots
}

#[derive(Clone, Debug)]
pub struct Checkpoint {
    pub root: String,   // the root at the moment it was published
    pub notches: u64,   // history length at that moment
    pub published_at: u64,
}

impl RootLayer {
    pub fn new() -> RootLayer {
        RootLayer {
            root: "D3_ORIGIN".into(), // the root's genesis block
            notches: 0,
            checkpoints: vec![],
        }
    }

    // THE PUSH. Called automatically every time D1 seals a block.
    // Folds the incoming block hash into the rolling root.
    pub fn push(&mut self, block_hash: &str) {
        let mut hasher = Sha256::new();
        hasher.update(format!("{}{}", self.root, block_hash).as_bytes());
        self.root = hasher.finalize().iter().map(|b| format!("{:02x}", b)).collect();
        self.notches += 1;
    }

    // Freeze the current root as a published checkpoint.
    pub fn publish_checkpoint(&mut self, at: u64) {
        self.checkpoints.push(Checkpoint {
            root: self.root.clone(),
            notches: self.notches,
            published_at: at,
        });
    }

    // BINARY verification: A list of hashs from D1 block are folded with the origin.
    // If the result matches D3's current root. No tampering detected.
    pub fn verify_history(&self, block_hashes: &[String]) -> bool {
        let mut root = String::from("D3_ORIGIN");
        for h in block_hashes {
            let mut hasher = Sha256::new();
            hasher.update(format!("{}{}", root, h).as_bytes());
            root = hasher.finalize().iter().map(|b| format!("{:02x}", b)).collect();
        }
        root == self.root
    }

    // Verify if the same history still folds to a PUBLISHED checkpoint
    // D3 itself didn't rewind past what the outside world already saw.
    pub fn verify_against_checkpoint(&self, cp: &Checkpoint, block_hashes: &[String]) -> bool {
        let mut root = String::from("D3_ORIGIN");
        for h in block_hashes.iter().take(cp.notches as usize) {
            let mut hasher = Sha256::new();
            hasher.update(format!("{}{}", root, h).as_bytes());
            root = hasher.finalize().iter().map(|b| format!("{:02x}", b)).collect();
        }
        root == cp.root
    }
}
