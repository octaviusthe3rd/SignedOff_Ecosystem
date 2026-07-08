// ============================================================================
// pedal_chain.rs:  D4, the ANCHOR.
//
// D4 records EVERY move in the whole ecosystem, in order, each block chaining to the last. 
// It acts as the chain of a bicycle. A notch clicks on every move in the ecosystem:
//
//      - D1 seal
//      - D2 handoff
//      - D3 snapshot 
//      - D4 a full chronological witness of the entire system's motion.
//
// THE INTERLOCK:
//   1. D1 seals            -> D4 records it            (block A)
//   2. D2 handoff          -> D4 records it
//   3. A snapshot of D3 is taken, and it INCLUDES D4's current tip hash
//   4. D4 records the D3 snapshot                      (block B)
//   They point to each other across time. Rewriting one breaks the cascade both ways. 
//   The machine watches itself.
// ============================================================================

use sha2::{Digest, Sha256};

// The type of move this block is witnessing.
#[derive(Clone, Debug, PartialEq)]
pub enum EventKind {
    Seal,              // a session sealed on D1
    Handoff,           // an agreement handed to a distributor on D2
    Snapshot,          // a snapshot of D3
    RejectedSignature, // an unauthorized / invalid signature attempt
}

#[derive(Clone, Debug)]
pub struct PedalBlock {
    pub index: u64,
    pub kind: EventKind,
    pub ref_hash: String,   // hash of the event being witnessed (D1/D2/D3 block)
    pub detail: String,     // label (entry id, distributor name, etc.)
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

    // Record any move as the next linked block.
    // Returns the new block's hash.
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

    pub fn is_valid(&self) -> bool {
        for i in 1..self.blocks.len() {
            let c = &self.blocks[i];
            let p = &self.blocks[i - 1];
            let recomputed = PedalBlock::calculate_hash(
                c.index, &c.kind, &c.ref_hash, &c.detail, c.timestamp, &c.previous_hash);
            if c.hash != recomputed { return false; }
            if c.previous_hash != p.hash { return false; }
        }
        true
    }
}
