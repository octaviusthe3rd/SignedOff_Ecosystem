// session.rs: escrow lifecycle — Open → Escrow → Signed

use crate::agreement::{Agreement, Signature};
use crate::keys;

#[derive(Clone, Debug, PartialEq)]
pub enum SessionStatus {
    Open,
    Escrow,
    Signed,
}

pub struct Session {
    pub agreement: Agreement,
    pub status: SessionStatus,
}

impl Session {
    pub fn open(agreement: Agreement) -> Session {
        Session {
            agreement,
            status: SessionStatus::Escrow,
        }
    }

    // Ok(true) = last sig, escrow complete
    // Ok(false) = accepted, still waiting
    // Err(..) = rejected (not required, duplicate, or sig doesn't verify)
    pub fn try_sign(&mut self, signature: Signature) -> Result<bool, String> {
        if !self.agreement.required_signers.contains(&signature.signer) {
            return Err("not a required signer on this session.".into());
        }
        if self.agreement.signatures.iter().any(|s| s.signer == signature.signer) {
            return Err("this key has already signed.".into());
        }
        // verify the ed25519 sig against the canonical agreement
        let message = self.agreement.canonical();
        if !keys::verify(&signature.signer, message.as_bytes(), &signature.sig_hex) {
            return Err("signature does not verify against this key.".into());
        }
        self.agreement.signatures.push(signature);
        if self.agreement.all_signatures_present() {
            self.status = SessionStatus::Signed;
            return Ok(true);
        }
        Ok(false)
    }

    pub fn ready_to_seal(&self) -> bool {
        self.status == SessionStatus::Signed
    }
}