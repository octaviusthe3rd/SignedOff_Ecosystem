// cas.rs: content-addressed store — address = sha256(bytes); fetch re-checks integrity
use sha2::{Digest, Sha256};
use std::fs;
use std::path::PathBuf;

pub struct CasStore { root: PathBuf }

impl CasStore {
    pub fn new(root: &str) -> CasStore {
        let r = PathBuf::from(root);
        let _ = fs::create_dir_all(&r);
        CasStore { root: r }
    }
    pub fn store(&self, bytes: &[u8]) -> String {
        let cid = hex_sha256(bytes);
        fs::write(self.root.join(&cid), bytes).expect("cas write failed");
        cid
    }
    pub fn fetch(&self, cid: &str) -> Result<Vec<u8>, String> {
        let bytes = fs::read(self.root.join(cid))
            .map_err(|e| format!("cid not pinned here: {e}"))?;
        if hex_sha256(&bytes) != cid {
            return Err("CAS integrity fail: stored bytes don't match the cid (tampered)".into());
        }
        Ok(bytes)
    }
}

fn hex_sha256(b: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(b);
    h.finalize().iter().map(|x| format!("{:02x}", x)).collect()
}