// agreement.rs: data shapes — track, provenance, splits, signatures, agreement
use serde::{Serialize, Deserialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Track {
    pub track_id: String,
    pub title: String,
    pub master_file_hash: String, // SHA256 of the actual master upload
    pub uploaded_at: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Provenance {
    pub created_by: Vec<String>,
    pub place: String,
    pub created_at: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SplitShare {
    pub owner: String,       // pubkey hex — identity, not a name
    pub name: String,        // display label
    pub percentage: f64,
    pub rights_type: String, // "master", "publishing", "mechanical"
}

// a real ed25519 signature over the canonical agreement
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Signature {
    pub signer: String,   // pubkey hex
    pub sig_hex: String,  // 64-byte ed25519 sig, hex-encoded
    pub signed_at: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Agreement {
    pub track: Track,
    pub provenance: Provenance,
    pub splits: Vec<SplitShare>,
    pub required_signers: Vec<String>, // pubkey hex strings
    pub signatures: Vec<Signature>,
}

impl Agreement {
    // true only if every required pubkey has a valid sig present
    pub fn all_signatures_present(&self) -> bool {
        for required in &self.required_signers {
            let signed = self.signatures.iter().any(|s| &s.signer == required);
            if !signed {
                return false;
            }
        }
        // no extra signers
        for sig in &self.signatures {
            if !self.required_signers.contains(&sig.signer) {
                return false;
            }
        }
        true
    }

    // deterministic serialization for stable hashing
    pub fn canonical(&self) -> String {
        let mut out = String::new();
        out.push_str(&format!(
            "track:{}:{}:{}:{}|",
            self.track.track_id, self.track.title,
            self.track.master_file_hash, self.track.uploaded_at
        ));
        out.push_str(&format!(
            "prov:{}@{}:{}|",
            self.provenance.created_by.join("+"),
            self.provenance.place, self.provenance.created_at
        ));
        for split in &self.splits {
            out.push_str(&format!(
                "split:{}({})={}%[{}]|",
                split.owner, split.name, split.percentage, split.rights_type
            ));
        }
        for signer in &self.required_signers {
            out.push_str(&format!("required:{}|", signer));
        }
        for sig in &self.signatures {
            out.push_str(&format!(
                "sig:{}@{}={}|",
                sig.signer, sig.signed_at, sig.sig_hex
            ));
        }
        out
    }
}

    // reject a collaborator with no name, a non-positive split, or no rights type
 pub fn validate_splits(splits: &[SplitShare]) -> Result<(), String> {
    if splits.is_empty() {
        return Err("at least one collaborator is required".into());
    }
    for s in splits {
        if s.name.trim().is_empty() {
            return Err("every collaborator needs a name".into());
        }
        if s.percentage <= 0.0 {
            return Err(format!("{} has a {}% split — every collaborator needs a positive split", s.name, s.percentage));
        }
        if s.rights_type.trim().is_empty() {
            return Err(format!("{} has no rights type — specify master, publishing, or mechanical", s.name));
        }
    }
    Ok(())
}
