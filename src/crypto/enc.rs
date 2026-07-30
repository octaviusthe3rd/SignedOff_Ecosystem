// crypto.rs: AES-GCM for the file, x25519 ECDH to wrap the file key per recipient
use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Key, Nonce};
use rand::RngCore;
use sha2::{Digest, Sha256};
use x25519_dalek::{PublicKey, StaticSecret};

fn kdf(shared: &[u8], label: &[u8]) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(shared);
    h.update(label);
    let out = h.finalize();
    let mut k = [0u8; 32];
    k.copy_from_slice(&out);
    k
}

// one seed -> one encryption identity (deterministic, no wallet migration)
pub fn enc_keys_from_seed(seed: &[u8; 32]) -> (StaticSecret, PublicKey) {
    let mut h = Sha256::new();
    h.update(seed);
    h.update(b"signedoff-enc-v1");
    let d = h.finalize();
    let mut s = [0u8; 32];
    s.copy_from_slice(&d);
    let sec = StaticSecret::from(s);
    let pub_ = PublicKey::from(&sec);
    (sec, pub_)
}

pub fn random_file_key() -> [u8; 32] {
    let mut k = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut k);
    k
}

// blob layout = nonce (12) || ciphertext+tag
pub fn aes_encrypt(key: &[u8; 32], plain: &[u8]) -> Vec<u8> {
    let cipher = Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(key));
    let mut nb = [0u8; 12];
    rand::thread_rng().fill_bytes(&mut nb);
    let nonce = Nonce::from_slice(&nb);
    let ct = cipher.encrypt(nonce, plain).expect("aes-gcm encrypt");
    let mut out = nb.to_vec();
    out.extend_from_slice(&ct);
    out
}

pub fn aes_decrypt(key: &[u8; 32], blob: &[u8]) -> Result<Vec<u8>, String> {
    if blob.len() < 12 {
        return Err("ciphertext too short".into());
    }
    let cipher = Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(key));
    let nonce = Nonce::from_slice(&blob[..12]);
    cipher
        .decrypt(nonce, &blob[12..])
        .map_err(|_| "AES-GCM auth failed (wrong key or tampered ciphertext)".into())
}

// wrap so ONLY recipient_pub can open it; returns (wrapper's enc pubkey, wrapped blob)
pub fn wrap_file_key(
    wrapper_seed: &[u8; 32],
    recipient_pub: &PublicKey,
    file_key: &[u8; 32],
) -> (PublicKey, Vec<u8>) {
    let (o_sec, o_pub) = enc_keys_from_seed(wrapper_seed);
    let shared = o_sec.diffie_hellman(recipient_pub);
    let wk = kdf(shared.as_bytes(), b"signedoff-wrap-v1");
    (o_pub, aes_encrypt(&wk, file_key))
}

// recipient opens it with their own seed + the wrapper's enc pubkey
pub fn unwrap_file_key(
    my_seed: &[u8; 32],
    sender_pub: &PublicKey,
    wrapped: &[u8],
) -> Result<[u8; 32], String> {
    let (my_sec, _) = enc_keys_from_seed(my_seed);
    let shared = my_sec.diffie_hellman(sender_pub);
    let wk = kdf(shared.as_bytes(), b"signedoff-wrap-v1");
    let fk = aes_decrypt(&wk, wrapped)?;
    if fk.len() != 32 {
        return Err("unwrapped key wrong length".into());
    }
    let mut out = [0u8; 32];
    out.copy_from_slice(&fk);
    Ok(out)
}

// ---- hex helpers ----
pub fn to_hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{:02x}", x)).collect()
}
pub fn from_hex(h: &str) -> Result<Vec<u8>, String> {
    if h.len() % 2 != 0 {
        return Err("odd-length hex".into());
    }
    (0..h.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&h[i..i + 2], 16).map_err(|e| e.to_string()))
        .collect()
}
pub fn pub_from_hex(h: &str) -> Result<PublicKey, String> {
    let b = from_hex(h)?;
    if b.len() != 32 {
        return Err("x25519 pubkey must be 32 bytes".into());
    }
    let mut a = [0u8; 32];
    a.copy_from_slice(&b);
    Ok(PublicKey::from(a))
}
pub fn enc_pub_bytes_hex(p: &PublicKey) -> String {
    to_hex(p.as_bytes())
}