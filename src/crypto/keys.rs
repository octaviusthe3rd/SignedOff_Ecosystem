// keys.rs: ed25519 keypairs

use ed25519_dalek::{SigningKey, VerifyingKey, Signer, Verifier, Signature as DalekSig};
use rand::rngs::OsRng;
use std::collections::HashMap;
use std::fs;

pub struct KeyPair {
    pub name: String,
    pub signing: SigningKey,
    pub verifying: VerifyingKey,
}

pub const WALLET_PATH: &str = ".signedoff_wallet";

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

        pub fn seed_bytes(&self) -> [u8; 32] {
        self.signing.to_bytes()
    }

        pub fn to_seed_hex(&self) -> String {
        self.signing.to_bytes().iter().map(|b| format!("{:02x}", b)).collect()
    }

    pub fn from_seed_hex(name: &str, seed_hex: &str) -> Option<KeyPair> {
        if seed_hex.len() != 64 { return None; }
        let bytes: Vec<u8> = (0..seed_hex.len())
            .step_by(2)
            .filter_map(|i| u8::from_str_radix(&seed_hex[i..i+2], 16).ok())
            .collect();
        if bytes.len() != 32 { return None; }
        let seed: [u8; 32] = bytes.try_into().ok()?;
        let signing = SigningKey::from_bytes(&seed);
        let verifying = signing.verifying_key();
        Some(KeyPair { name: name.into(), signing, verifying })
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

// wallet persists as one line per key: name<TAB>pubkey<TAB>seedhex
pub fn save_wallet(wallet: &HashMap<String, KeyPair>, path: &str) -> std::io::Result<()> {
    let mut out = String::new();
    for (pubkey, kp) in wallet {
        out.push_str(&format!("{}\t{}\t{}\n", kp.name, pubkey, kp.to_seed_hex()));
    }
    fs::write(path, out)
}

pub fn load_wallet(path: &str) -> HashMap<String, KeyPair> {
    let mut wallet = HashMap::new();
    let Ok(contents) = fs::read_to_string(path) else { return wallet };
    for line in contents.lines() {
        let parts: Vec<&str> = line.splitn(3, '\t').collect();
        if parts.len() != 3 { continue; }
        // re-derive the pubkey from the seed; skip the line if it doesn't match (corrupt file)
        if let Some(kp) = KeyPair::from_seed_hex(parts[0], parts[2]) {
            if kp.pubkey_hex() == parts[1] {
                wallet.insert(parts[1].to_string(), kp);
            }
        }
    }
    wallet
}