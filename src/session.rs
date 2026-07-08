// ============================================================================
// session.rs: The ESCROW LIFECYCLE.
// A session is a LIVE agreement being built up. 
// Signatures arrive over time.
// It goes: Open -> Escrow -> Signed. 
// Only a Signed session may be sealed onto the chain. 
// This is where escrow lives.
// ============================================================================

use crate::agreement::{Agreement, Signature};

#[derive(Clone, Debug, PartialEq)]
pub enum SessionStatus {
    Open,   // created, collecting details
    Escrow, // saved, waiting for signatures
    Signed, // each required party has signed
}

pub struct Session {
    pub agreement: Agreement,
    pub status: SessionStatus,
}

impl Session {
    // A new session starts in Escrow the moment it's saved with its terms.
    pub fn open(agreement: Agreement) -> Session {
        Session {
            agreement,
            status: SessionStatus::Escrow,
        }
    }

    // A party attempts to sign.
    // Returns Ok(true)  = accepted, session now fully signed
    //         Ok(false) = accepted, waiting on everyone
    //         Err(..)   = REJECTED (not a required signer, or already signed)
    pub fn try_sign(&mut self, signature: Signature) -> Result<bool, String> {
        // must be a required signer
        if !self.agreement.required_signers.contains(&signature.signer) {
            return Err(format!("'{}' is not a required signer on this session.", signature.signer));
        }
        // can't sign twice
        if self.agreement.signatures.iter().any(|s| s.signer == signature.signer) {
            return Err(format!("'{}' has already signed.", signature.signer));
        }
        // to be implemented: verify the cryptographic signature against the signer's public key
        self.agreement.signatures.push(signature);
        if self.agreement.all_signatures_present() {
            self.status = SessionStatus::Signed;
            return Ok(true); // escrow complete
        }
        Ok(false)
    }

    // Only a fully Signed session is allowed to leave escrow for the chain.
    pub fn ready_to_seal(&self) -> bool {
        self.status == SessionStatus::Signed
    }
}
