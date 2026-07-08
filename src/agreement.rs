// ============================================================================
// agreement.rs: what a track, a split, a signature, and a full agreement are made of.
// ============================================================================

// master_file_hash is the SHA256 of the master upload
// The chain does not store the file, it stores the fingerprint of it.

#[derive(Clone, Debug)]
pub struct Track {
    pub track_id: String,  
    pub title: String,           // "Wow, what a good song"
    pub master_file_hash: String, // SHA256 of the actual master upload
    pub uploaded_at: u64,
}

// Provenance meaning Who made it, when, where
#[derive(Clone, Debug)]
pub struct Provenance {
    pub created_by: Vec<String>, 
    pub place: String,
    pub created_at: u64,
}

// One collaborator's share of the track.
#[derive(Clone, Debug)]
pub struct SplitShare {
    pub owner: String,
    pub percentage: f64,
    pub rights_type: String, // "master", "publishing", "mechanical"
}

// One collaborator's signature. 
// `confirmed` is a placeholder for a real cryptographic signature (ed25519)
#[derive(Clone, Debug)]
pub struct Signature {
    pub signer: String,
    pub confirmed: bool,
    pub signed_at: u64,
}

// The full agreement
#[derive(Clone, Debug)]
pub struct Agreement {
    pub track: Track,
    pub provenance: Provenance,
    pub splits: Vec<SplitShare>,
    pub required_signers: Vec<String>,
    pub signatures: Vec<Signature>,
}

impl Agreement {
    // PROOF OF SIGNATURE
    // true only if every required signer is confirmed
    pub fn all_signatures_present(&self) -> bool {
        for required in &self.required_signers {
            let signed = self
                .signatures
                .iter()
                .any(|s| &s.signer == required && s.confirmed);
            if !signed {
                return false;
            }
        }
        for sig in &self.signatures {
            if !self.required_signers.contains(&sig.signer) {
                return false;
            }
        }
        true
    }

    // Canonical string for a stable hash 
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
                "split:{}={}%[{}]|",
                split.owner, split.percentage, split.rights_type
            ));
        }
        for signer in &self.required_signers {
            out.push_str(&format!("required:{}|", signer));
        }
        for sig in &self.signatures {
            out.push_str(&format!(
                "sig:{}@{}={}|",
                sig.signer, sig.signed_at, sig.confirmed
            ));
        }
        out
    }
}
