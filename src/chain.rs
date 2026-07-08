// ============================================================================
// chain.rs: the ECOSYSTEM wiring the four layers together.
//   D1 Agreement Ledger  (seals sessions by Proof-of-Signature)
//   D2 Distribution Ledger (handoffs to distributors/PROs)
//   D3 Root Layer        (snapshot of the whole ecosyetm. Includes D4's tip: the interlock)
//   D4 Pedal Chain        (the anchor. records EVERY move, in order)
//
// D4 clicks a notch on every movement of any layer, and the D3 snapshot folds in 
// D4's current tip, then D4 records the snapshot back
// ============================================================================

use crate::block::Block;
use crate::session::Session;
use crate::root_layer::RootLayer;
use crate::pedal_chain::{PedalChain, EventKind};
use crate::distribution::DistributionLedger;

pub struct Chain {
    pub blocks: Vec<Block>,           // D1
    pub distribution: DistributionLedger, // D2
    pub root_layer: RootLayer,        // D3
    pub pedal_chain: PedalChain,      // D4
}

impl Chain {
    pub fn new() -> Chain {
        use crate::agreement::{Agreement, Track, Provenance};
        let genesis_agreement = Agreement {
            track: Track { track_id: "GENESIS".into(), title: "GENESIS".into(),
                master_file_hash: "0".into(), uploaded_at: 0 },
            provenance: Provenance { created_by: vec![], place: "".into(), created_at: 0 },
            splits: vec![], required_signers: vec![], signatures: vec![],
        };
        let genesis = Block::new(genesis_agreement, "0".into(), 0);
        Chain {
            blocks: vec![genesis],
            distribution: DistributionLedger::new(),
            root_layer: RootLayer::new(),
            pedal_chain: PedalChain::new(),
        }
    }

    pub fn latest(&self) -> &Block {
        self.blocks.last().unwrap()
    }

    // Seal a session on D1, then D4 records the seal event.
    pub fn seal(&mut self, session: &Session, timestamp: u64) -> Result<(), String> {
        if !session.ready_to_seal() {
            return Err("Cannot seal: session still in Escrow. Not all parties have signed.".into());
        }
        let previous_hash = self.latest().hash.clone();
        let mut block = Block::new(session.agreement.clone(), previous_hash, timestamp);

        // D4 records the seal (references the whole D1 block as one unit).
        let pedal_hash = self.pedal_chain.record(
            EventKind::Seal, &block.hash, &block.entry_id, timestamp);

        // interlock the other way: D1 block remembers its pedal event.
        block.pedal_ref = pedal_hash;
        self.blocks.push(block);

        // snapshot as the layers moved, so D3/D4 advance automatically.
        self.auto_snapshot(timestamp);
        Ok(())
    }

    // Anchor a REJECTED signature attempt on D4 for permanent fraud trace.
    pub fn record_rejected_signature(&mut self, who: &str, reason: &str, timestamp: u64) {
        self.pedal_chain.record(
            EventKind::RejectedSignature, "n/a", &format!("{who}: {reason}"), timestamp);
    }

    // Take a D3 snapshot folding in D4's tip, then D4 records it.
    // Called automatically whenever the gears turn (after seal / handoff).
    fn auto_snapshot(&mut self, timestamp: u64) {
        let d4_tip = self.pedal_chain.tip_hash();
        let d1_tip = self.latest().hash.clone();
        let d2_tip = self.distribution.blocks.last()
            .map(|b| b.hash.clone()).unwrap_or_else(|| "none".into());
        let combined = format!("{}|{}|{}", d1_tip, d2_tip, d4_tip);
        self.root_layer.push(&combined);
        let d3_root = self.root_layer.root.clone();
        self.pedal_chain.record(EventKind::Snapshot, &d3_root, "d3-snapshot", timestamp);
    }

    // Hand the latest sealed agreement to a distributor on D2,
    // then D4 records the handoff event.
    pub fn distribute(&mut self, distributor: &str, timestamp: u64) -> Result<(), String> {
        if self.blocks.len() < 2 {
            return Err("Nothing sealed to distribute.".into());
        }
        let d1_block = self.latest().clone();
        let d2_hash = self.distribution.handoff(&d1_block, distributor, timestamp);
        self.pedal_chain.record(
            EventKind::Handoff, &d2_hash, distributor, timestamp);
        
        self.auto_snapshot(timestamp);
        Ok(())
    }

    pub fn is_valid(&self) -> bool {
        for i in 1..self.blocks.len() {
            let c = &self.blocks[i];
            let p = &self.blocks[i - 1];
            let recomputed = Block::calculate_hash(
                &c.entry_id, c.timestamp, &c.agreement, &c.previous_hash);
            if c.hash != recomputed { return false; }
            if c.previous_hash != p.hash { return false; }
        }
        true
    }

    // The interlock check, every sealed D1 block has a pedal block pointing back.
    pub fn interlock_valid(&self) -> bool {
        for d1 in self.blocks.iter().skip(1) {
            let matched = self.pedal_chain.blocks.iter().any(|pb| pb.hash == d1.pedal_ref);
            if !matched { return false; }
        }
        true
    }
}
