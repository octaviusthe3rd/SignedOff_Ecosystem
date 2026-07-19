// keys.rs: ed25519 keypairs

use ed25519_dalek::{SigningKey, VerifyingKey, Signer, Verifier, Signature as DalekSig};
use rand::rngs::OsRng;

pub struct KeyPair {
    pub name: String,
    pub signing: SigningKey,
    pub verifying: VerifyingKey,
}

impl KeyPair {
    pub fn generate(name: &str) -> KeyPair {
        let signing = SigningKey::generate(&mut OsRng);
        let verifying = signing.verifying_key();
        KeyPair { name: name.into(), signing, verifying }
    }

    pub fn pubkey_hex(&self) -> String {
        self.verifying.to_bytes().iter().map(|b| format!("{:02x}", b)).collect()
    }

    pub fn sign(&self, message: &[u8]) -> String {
        let sig = self.signing.sign(message);
        sig.to_bytes().iter().map(|b| format!("{:02x}", b)).collect()
    }
}

// verify a hex-encoded sig against a hex-encoded pubkey
pub fn verify(pubkey_hex: &str, message: &[u8], sig_hex: &str) -> bool {
    let pk_bytes: Vec<u8> = (0..pubkey_hex.len())
        .step_by(2)
        .filter_map(|i| u8::from_str_radix(&pubkey_hex[i..i+2], 16).ok())
        .collect();
    let sig_bytes: Vec<u8> = (0..sig_hex.len())
        .step_by(2)
        .filter_map(|i| u8::from_str_radix(&sig_hex[i..i+2], 16).ok())
        .collect();
    if pk_bytes.len() != 32 || sig_bytes.len() != 64 {
        return false;
    }
    let Ok(verifying) = VerifyingKey::from_bytes(&pk_bytes.try_into().unwrap()) else {
        return false;
    };
    let sig = DalekSig::from_bytes(&sig_bytes.try_into().unwrap());
    verifying.verify(message, &sig).is_ok()
}