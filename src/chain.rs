// chain.rs: the ecosystem — D1, D2, D3, D4 wired together

use crate::block::Block;
use crate::session::Session;
use crate::root_layer::RootLayer;
use crate::pedal_chain::{PedalChain, EventKind};
use crate::distribution::DistributionLedger;
use crate::keys;
use serde::{Serialize, Deserialize};

#[derive(Clone, Debug)]
pub struct TamperReport {
    pub layer: String,    // D1 / D3 / D4 / INTERLOCK
    pub index: usize,
    pub entry_id: String,
    pub reason: String,
}

// the chain viewed as bytes — only PUBLIC data travels (no keys, no wallet)
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ChainSnapshot {
    pub d1: Vec<Block>,
    pub d2: Vec<crate::distribution::DistributionBlock>,
    pub d4: Vec<crate::pedal_chain::PedalBlock>,
    pub d3_root: String,
    pub d3_notches: u64,
    pub d3_inputs: Vec<String>,
}

pub struct Chain {
    pub blocks: Vec<Block>,
    pub distribution: DistributionLedger,
    pub root_layer: RootLayer,
    pub pedal_chain: PedalChain,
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
        let mut genesis = Block::draft(genesis_agreement, "0".into(), 0);
        genesis.seal_with_pedal("0".into());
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

    // draft → D4 witnesses entry_id → seal with pedal_ref → auto-snapshot
    pub fn seal(&mut self, session: &Session, timestamp: u64) -> Result<(), String> {
        if !session.ready_to_seal() {
            return Err("Cannot seal: session still in Escrow. Not all parties have signed.".into());
        }
        let previous_hash = self.latest().hash.clone();
        let mut block = Block::draft(session.agreement.clone(), previous_hash, timestamp);
        let pedal_hash = self.pedal_chain.record(
            EventKind::Seal, &block.entry_id, &block.agreement.track.title, timestamp);
        block.seal_with_pedal(pedal_hash);
        self.blocks.push(block);
        self.auto_snapshot(timestamp);
        Ok(())
    }

    pub fn record_rejected_signature(&mut self, who: &str, reason: &str, timestamp: u64) {
        self.pedal_chain.record(
            EventKind::RejectedSignature, "n/a", &format!("{who}: {reason}"), timestamp);
    }

    // D3 folds (d1|d2|d4 tips), then D4 records D3's new root
    fn auto_snapshot(&mut self, timestamp: u64) {
        let d4_tip = self.pedal_chain.tip_hash();
        let d1_tip = self.latest().hash.clone();
        let d2_tip = self.distribution.blocks.last()
            .map(|b| b.hash.clone()).unwrap_or_else(|| "none".into());
        let snapshot = format!("{}|{}|{}", d1_tip, d2_tip, d4_tip);
        self.root_layer.push(&snapshot);
        let d3_root = self.root_layer.root.clone();
        self.pedal_chain.record(EventKind::Snapshot, &d3_root, "d3-snapshot", timestamp);
    }

    pub fn distribute(&mut self, distributor: &str, timestamp: u64) -> Result<(), String> {
        if self.blocks.len() < 2 {
            return Err("Nothing sealed to distribute.".into());
        }
        let d1_block = self.latest().clone();
        // guard: don't hand off the same sealed block twice with nothing new sealed between
        if let Some(last) = self.distribution.blocks.last() {
            if last.d1_session_hash == d1_block.hash {
                return Err(format!(
                    "'{}' was already handed to {} — seal something new before distributing again.",
                    d1_block.agreement.track.title, last.distributor));
            }
        }
        let d2_hash = self.distribution.handoff(&d1_block, distributor, timestamp);
        self.pedal_chain.record(EventKind::Handoff, &d2_hash, distributor, timestamp);
        self.auto_snapshot(timestamp);
        Ok(())
    }

    pub fn audit_d1(&self) -> Vec<TamperReport> {
        let mut reports = vec![];
        for i in 1..self.blocks.len() {
            let c = &self.blocks[i];
            let p = &self.blocks[i - 1];
            let recomputed = Block::calculate_hash(
                &c.entry_id, c.timestamp, &c.agreement, &c.previous_hash, &c.pedal_ref);
            if c.hash != recomputed {
                reports.push(TamperReport {
                    layer: "D1".into(), index: i, entry_id: c.entry_id.clone(),
                    reason: format!("contents altered after sealing (expected {}..., found {}...)",
                        &recomputed[..12], &c.hash[..12]),
                });
            }
            if c.previous_hash != p.hash {
                reports.push(TamperReport {
                    layer: "D1".into(), index: i, entry_id: c.entry_id.clone(),
                    reason: "broken link to the previous block".into(),
                });
            }
        }
        reports
    }

    // interlock: D1→D4 witness, D3 replay, D3↔D4 both directions, notch count
    pub fn audit_interlock(&self) -> Vec<TamperReport> {
        let mut reports = vec![];

        for (i, d1) in self.blocks.iter().enumerate().skip(1) {
            let witnessed = self.pedal_chain.blocks.iter().any(|pb| {
                pb.hash == d1.pedal_ref
                    && pb.kind == EventKind::Seal
                    && pb.ref_hash == d1.entry_id
            });
            if !witnessed {
                reports.push(TamperReport {
                    layer: "INTERLOCK".into(), index: i, entry_id: d1.entry_id.clone(),
                    reason: "no D4 pedal event witnesses this seal".into(),
                });
            }
        }

        if !self.root_layer.verify_history() {
            reports.push(TamperReport {
                layer: "D3".into(), index: 0, entry_id: "-".into(),
                reason: "root does not replay from its recorded history".into(),
            });
        }

        let roots = self.root_layer.replay_roots();
        let mut k = 0usize;
        for i in 1..self.pedal_chain.blocks.len() {
            let pb = &self.pedal_chain.blocks[i];
            if pb.kind != EventKind::Snapshot { continue; }
            let (Some(input), Some(root)) = (self.root_layer.inputs.get(k), roots.get(k)) else {
                reports.push(TamperReport {
                    layer: "INTERLOCK".into(), index: i, entry_id: "-".into(),
                    reason: "D4 records a snapshot D3 has no record of".into(),
                });
                k += 1;
                continue;
            };
            if &pb.ref_hash != root {
                reports.push(TamperReport {
                    layer: "INTERLOCK".into(), index: i, entry_id: "-".into(),
                    reason: "D4's snapshot event does not match D3's root at that moment".into(),
                });
            }
            let d4_tip_at_snapshot = input.split('|').nth(2).unwrap_or("");
            if d4_tip_at_snapshot != self.pedal_chain.blocks[i - 1].hash {
                reports.push(TamperReport {
                    layer: "INTERLOCK".into(), index: i, entry_id: "-".into(),
                    reason: "D3's snapshot does not contain D4's true tip at that moment".into(),
                });
            }
            k += 1;
        }

        if k != self.root_layer.inputs.len() {
            reports.push(TamperReport {
                layer: "INTERLOCK".into(), index: 0, entry_id: "-".into(),
                reason: format!("D3 folded {} snapshots but D4 witnessed {}",
                    self.root_layer.inputs.len(), k),
            });
        }
        reports
    }

    pub fn audit(&self) -> Vec<TamperReport> {
        let mut reports = self.audit_d1();
        reports.extend(self.pedal_chain.audit());
        reports.extend(self.audit_interlock());
        reports
    }

    pub fn is_valid(&self) -> bool { self.audit_d1().is_empty() }
    pub fn interlock_valid(&self) -> bool { self.audit_interlock().is_empty() }

        // pack the four ledgers into a snapshot that can cross the wire
    pub fn snapshot(&self) -> ChainSnapshot {
        ChainSnapshot {
            d1: self.blocks.clone(),
            d2: self.distribution.blocks.clone(),
            d4: self.pedal_chain.blocks.clone(),
            d3_root: self.root_layer.root.clone(),
            d3_notches: self.root_layer.notches,
            d3_inputs: self.root_layer.inputs.clone(),
        }
    }

    // rebuild a chain from received bytes; adopt ONLY if the math signs off
    pub fn verify_and_adopt(&mut self, snap: ChainSnapshot) -> Result<(), String> {
        if snap.d1.is_empty() {
            return Err("snapshot has no D1 blocks (missing genesis)".into());
        }
        // 1. structural self-consistency — hash chains + D3↔D4 interlock
        let tmp = Chain {
            blocks: snap.d1.clone(),
            distribution: DistributionLedger { blocks: snap.d2.clone() },
            root_layer: RootLayer {
                root: snap.d3_root.clone(),
                notches: snap.d3_notches,
                inputs: snap.d3_inputs.clone(),
                checkpoints: vec![],
            },
            pedal_chain: PedalChain { blocks: snap.d4.clone() },
        };
        let reports = tmp.audit();
        if !reports.is_empty() {
            return Err(format!("rejecting snapshot: {} structural problem(s) — {}",
                reports.len(), reports[0].reason));
        }
        // 2. cryptographic consent — replay-verify every signature on every sealed block
        for b in tmp.blocks.iter().skip(1) {
            if !b.agreement.all_signatures_present() {
                return Err(format!("rejecting snapshot: block {} fails the seal rule", b.entry_id));
            }
            let sigs = &b.agreement.signatures;
            for (k, sig) in sigs.iter().enumerate() {
                if !b.agreement.required_signers.contains(&sig.signer) {
                    return Err(format!("rejecting snapshot: non-required signer in block {}", b.entry_id));
                }
                let mut probe = b.agreement.clone();
                probe.signatures = sigs[..k].to_vec(); // canonical exactly as it was when sig[k] was made
                let msg = probe.canonical();
                if !keys::verify(&sig.signer, msg.as_bytes(), &sig.sig_hex) {
                    return Err(format!("rejecting snapshot: bad signature in block {}", b.entry_id));
                }
            }
        }
        // 3. every check passed — the math signed off; adopt wholesale
        *self = tmp;
        Ok(())
    }
}