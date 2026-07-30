// commands.rs: the command handler — shared by the TCP node and the in-app FFI
use crate::agreement::{Agreement, Track, Provenance, SplitShare, Signature, validate_splits};
use crate::session::Session;
use crate::chain::{Chain, ChainSnapshot};
use crate::keys::{KeyPair, save_wallet};
use crate::cas::CasStore;
use crate::crypto;
use std::collections::HashMap;
use std::net::TcpStream;
use std::io::Write;
use serde::{Deserialize, Serialize};

#[derive(Deserialize)]
pub struct Request {
    pub cmd: String,
    pub title: Option<String>,
    pub master_hash: Option<String>,
    pub place: Option<String>,
    pub collaborators: Option<Vec<Collab>>,
    pub name: Option<String>,
    pub distributor: Option<String>,
    pub target: Option<String>,
    pub peer: Option<String>,
    pub plaintext: Option<String>,
    pub file_key: Option<String>,
    pub wrapper: Option<String>,
    pub recipients: Option<Vec<String>>,
    pub cid: Option<String>,
    pub wrapped_key: Option<String>,
    pub sender_enc_pub: Option<String>,
}

#[derive(Deserialize)]
pub struct Collab {
    pub name: String,
    pub pct: f64,
    pub rights: String,
}

#[derive(Serialize)]
pub struct Response {
    pub ok: bool,
    pub msg: String,
    pub data: Option<serde_json::Value>,
}

pub fn respond(ok: bool, msg: &str, data: Option<serde_json::Value>) -> String {
    let r = Response { ok, msg: msg.into(), data };
    serde_json::to_string(&r).unwrap()
}

pub fn now(counter: &mut u64) -> u64 {
    *counter += 60;
    1_700_000_000 + *counter
}

// the device-identity file sits next to the wallet (same private dir)
fn identity_path(wallet_path: &str) -> String {
    use std::path::Path;
    let p = Path::new(wallet_path);
    let dir = p.parent().unwrap_or(Path::new("."));
    dir.join(".signedoff_identity").to_string_lossy().to_string()
}

pub fn handle_command(
    eco: &mut Chain,
    clock: &mut u64,
    pending: &mut Option<Session>,
    wallet: &mut HashMap<String, KeyPair>,
    store: &mut CasStore,
    wallet_path: &str,
    line: &str,
) -> String {
    let Ok(req) = serde_json::from_str::<Request>(line) else {
        return respond(false, "bad json", None);
    };
    match req.cmd.as_str() {
        "create_identity" => {
            let name = req.name.clone().unwrap_or_default().trim().to_string();
            if name.is_empty() {
                respond(false, "identity needs a name", None)
            } else {
                // one human, one key, forever: if this name already has a key, that IS the identity
                let (pubkey, fresh) = match wallet.values().find(|k| k.name == name) {
                    Some(existing) => (existing.pubkey_hex(), None),
                    None => {
                        let kp = KeyPair::generate(&name);
                        let pk = kp.pubkey_hex();
                        (pk, Some(kp))
                    }
                };
                if let Some(kp) = fresh {
                    wallet.insert(pubkey.clone(), kp);
                    let _ = save_wallet(wallet, wallet_path);
                }
                // pin this name+key as THE identity of this device
                let _ = std::fs::write(identity_path(wallet_path), format!("{}\t{}", name, pubkey));
                respond(true, "identity ready", Some(serde_json::json!({ "name": name, "pubkey": pubkey })))
            }
        }
        "get_identity" => {
            match std::fs::read_to_string(identity_path(wallet_path)) {
                Ok(contents) => {
                    let parts: Vec<&str> = contents.trim().splitn(2, '\t').collect();
                    if parts.len() == 2 {
                        respond(true, "identity", Some(serde_json::json!({ "name": parts[0], "pubkey": parts[1] })))
                    } else {
                        respond(true, "no identity", None)
                    }
                }
                Err(_) => respond(true, "no identity", None),
            }
        }
        "create_session" => {
            let title = req.title.unwrap_or_default();
            let master = req.master_hash.unwrap_or_default();
            let place = req.place.unwrap_or_default();
            let collabs = req.collaborators.unwrap_or_default();
            if title.is_empty() || collabs.is_empty() {
                respond(false, "title and at least one collaborator required", None)
            } else {
                let (mut splits, mut required, mut creators, mut new_keys) = (vec![], vec![], vec![], vec![]);
                let mut session_keys: HashMap<String, String> = HashMap::new(); // name -> pubkey minted THIS session
                for c in &collabs {
                    // one human, one key: reuse the wallet's key for this name if it exists
                    // (the KYC stand-in — a verified identity maps to one keypair forever);
                    // generate only if the name is new to the wallet AND new to this session,
                    // so a person holding several rights slices still gets exactly ONE key
                    let pubkey = if let Some(existing) = wallet.values().find(|k| k.name == c.name) {
                        existing.pubkey_hex()
                    } else if let Some(pk) = session_keys.get(&c.name) {
                        pk.clone()
                    } else {
                        let kp = KeyPair::generate(&c.name);
                        let pk = kp.pubkey_hex();
                        session_keys.insert(c.name.clone(), pk.clone());
                        new_keys.push((pk.clone(), kp));
                        pk
                    };
                    splits.push(SplitShare {
                        owner: pubkey.clone(),
                        name: c.name.clone(),
                        percentage: c.pct,
                        rights_type: c.rights.clone(),
                    });
                    if !required.contains(&pubkey) {
                        required.push(pubkey.clone());
                    }
                    if !creators.contains(&c.name) {
                        creators.push(c.name.clone());
                    }
                }
                match validate_splits(&splits) {
                    Err(e) => respond(false, &e, None),
                    Ok(()) => {
                        for (pubkey, kp) in new_keys {
                            wallet.insert(pubkey, kp);
                        }
                        let _ = save_wallet(wallet, wallet_path);
                        let ts = now(clock);
                        let agreement = Agreement {
                            track: Track {
                                track_id: format!("trk_{ts}"),
                                title, master_file_hash: master, uploaded_at: ts,
                            },
                            provenance: Provenance { created_by: creators, place, created_at: ts },
                            splits, required_signers: required, signatures: vec![],
                        };
                        *pending = Some(Session::open(agreement));
                        let names: Vec<String> = collabs.iter().map(|c| c.name.clone()).collect();
                        respond(true, "session opened, escrow active",
                            Some(serde_json::json!({ "signers": names })))
                    }
                }
            }
        }
        "sign" => {
            let name = req.name.clone().unwrap_or_default();
            let taken = pending.take();
            match taken {
                None => respond(false, "no open session", None),
                Some(mut sess) => {
                    let kp = wallet.values().find(|k| k.name == name);
                    match kp {
                        None => {
                            *pending = Some(sess);
                            respond(false, &format!("no key for '{name}'"), None)
                        }
                        Some(kp) => {
                            let ts = now(clock);
                            let message = sess.agreement.canonical();
                            let sig_hex = kp.sign(message.as_bytes());
                            let signature = Signature {
                                signer: kp.pubkey_hex(),
                                sig_hex,
                                signed_at: ts,
                            };
                            match sess.try_sign(signature) {
                                Ok(true) => {
                                    let ts2 = now(clock);
                                    match eco.seal(&sess, ts2) {
                                        Ok(_) => {
                                            let hash = eco.latest().hash.clone();
                                            let entry_id = eco.latest().entry_id.clone();
                                            respond(true, "sealed", Some(serde_json::json!({
                                                "block_hash": hash,
                                                "entry_id": entry_id,
                                            })))
                                        }
                                        Err(e) => {
                                            *pending = Some(sess);
                                            respond(false, &e, None)
                                        }
                                    }
                                }
                                Ok(false) => {
                                    *pending = Some(sess);
                                    respond(true, "signed, waiting on others", None)
                                }
                                Err(reason) => {
                                    eco.record_rejected_signature(&name, &reason, ts);
                                    *pending = Some(sess);
                                    respond(false, &format!("rejected: {reason}"), None)
                                }
                            }
                        }
                    }
                }
            }
        }
        "distribute" => {
            let distributor = req.distributor.unwrap_or_default();
            if distributor.is_empty() {
                respond(false, "distributor name required", None)
            } else {
                let ts = now(clock);
                match eco.distribute(&distributor, ts) {
                    Ok(_) => respond(true, &format!("handed to {distributor}"), None),
                    Err(e) => respond(false, &e, None),
                }
            }
        }
        "state" => {
            let reports = eco.audit();
            let tamper: Vec<serde_json::Value> = reports.iter().map(|r| {
                serde_json::json!({
                    "layer": r.layer, "index": r.index,
                    "entry_id": r.entry_id, "reason": r.reason,
                })
            }).collect();
            let d1: Vec<serde_json::Value> = eco.blocks.iter().skip(1).map(|b| {
                serde_json::json!({
                    "title": b.agreement.track.title,
                    "hash": b.hash,
                    "entry_id": b.entry_id,
                    "splits": b.agreement.splits.iter().map(|s| {
                        serde_json::json!({ "name": s.name, "pct": s.percentage, "rights": s.rights_type })
                    }).collect::<Vec<_>>(),
                })
            }).collect();
            let d2: Vec<serde_json::Value> = eco.distribution.blocks.iter().map(|d| {
                serde_json::json!({ "distributor": d.distributor, "hash": d.hash })
            }).collect();
            let d4: Vec<serde_json::Value> = eco.pedal_chain.blocks.iter().skip(1).map(|pb| {
                serde_json::json!({
                    "index": pb.index, "kind": format!("{:?}", pb.kind),
                    "detail": pb.detail, "hash": pb.hash,
                })
            }).collect();
            respond(true, "state", Some(serde_json::json!({
                "d1": d1,
                "d2": d2,
                "d3_root": eco.root_layer.root,
                "d3_notches": eco.root_layer.notches,
                "d4": d4,
                "audit": tamper,
                "clean": tamper.is_empty(),
            })))
        }
        "tamper" => {
            if eco.blocks.len() < 2 {
                respond(false, "nothing sealed to tamper with", None)
            } else {
                match req.target.as_deref() {
                    Some("a") => { eco.blocks[1].agreement.splits[0].percentage = 99.9; }
                    Some("b") => { eco.blocks[1].pedal_ref = "forged".into(); }
                    Some("c") => { eco.root_layer.root = "forged_root".into(); }
                    _ => return respond(false, "target must be a, b, or c", None),
                }
                let reports = eco.audit();
                let tamper: Vec<serde_json::Value> = reports.iter().map(|r| {
                    serde_json::json!({ "layer": r.layer, "index": r.index, "reason": r.reason })
                }).collect();
                respond(true, &format!("{} problem(s) found", reports.len()),
                    Some(serde_json::json!({ "reports": tamper })))
            }
        }
        "keys" => {
            let keys: Vec<serde_json::Value> = wallet.values().map(|kp| {
                serde_json::json!({ "name": kp.name, "pubkey": kp.pubkey_hex() })
            }).collect();
            respond(true, "wallet", Some(serde_json::json!({ "keys": keys })))
        }
        "give_blocks" => {
            let snap = eco.snapshot();
            match serde_json::to_value(&snap) {
                Ok(v) => respond(true, "snapshot", Some(v)),
                Err(e) => respond(false, &format!("serialize error: {e}"), None),
            }
        }
        "sync" => 'sync: {
            let peer = req.peer.clone().unwrap_or_default();
            if peer.is_empty() {
                break 'sync respond(false, "peer address required (host:port)", None);
            }
            let mut stream = match TcpStream::connect(&peer) {
                Ok(s) => s,
                Err(e) => break 'sync respond(false, &format!("could not reach peer {peer}: {e}"), None),
            };
            if let Err(e) = stream.write_all(b"{\"cmd\":\"give_blocks\"}\n") {
                break 'sync respond(false, &format!("write to peer failed: {e}"), None);
            }
            let mut buf = String::new();
            let n = match std::io::BufRead::read_line(
                &mut std::io::BufReader::new(&stream), &mut buf) {
                Ok(n) => n,
                Err(e) => break 'sync respond(false, &format!("read from peer failed: {e}"), None),
            };
            if n == 0 { break 'sync respond(false, "peer closed without responding", None); }
            let envelope: serde_json::Value = match serde_json::from_str(buf.trim()) {
                Ok(v) => v,
                Err(e) => break 'sync respond(false, &format!("peer sent bad json: {e}"), None),
            };
            if envelope.get("ok").and_then(|v| v.as_bool()) != Some(true) {
                break 'sync respond(false, "peer refused snapshot", None);
            }
            let data = match envelope.get("data").cloned() {
                Some(d) if !d.is_null() => d,
                _ => break 'sync respond(false, "peer snapshot had no data", None),
            };
            let snap: ChainSnapshot = match serde_json::from_value(data) {
                Ok(s) => s,
                Err(e) => break 'sync respond(false, &format!("malformed snapshot: {e}"), None),
            };
            let blocks_before = eco.blocks.len();
            match eco.verify_and_adopt(snap) {
                Ok(()) => respond(true,
                    &format!("adopted {} D1 block(s) from {peer}", eco.blocks.len().saturating_sub(1)),
                    Some(serde_json::json!({
                        "d1_blocks": eco.blocks.len().saturating_sub(1),
                        "d3_root": eco.root_layer.root,
                        "d3_notches": eco.root_layer.notches,
                        "clean": eco.audit().is_empty(),
                    }))),
                Err(e) => respond(false, &format!("REJECTED peer chain: {e}"),
                    Some(serde_json::json!({
                        "d3_root": eco.root_layer.root,
                        "blocks_before": blocks_before.saturating_sub(1),
                    }))),
            }
        }
        "store_master" => {
            let plain = req.plaintext.clone().unwrap_or_default();
            if plain.is_empty() {
                respond(false, "plaintext required", None)
            } else {
                let fk = crypto::random_file_key();
                let blob = crypto::aes_encrypt(&fk, plain.as_bytes());
                let cid = store.store(&blob);
                respond(true, "encrypted + pinned", Some(serde_json::json!({
                    "cid": cid,
                    "file_key": crypto::to_hex(&fk),
                })))
            }
        }
        "wrap_key" => {
            let wrapper = req.wrapper.clone().unwrap_or_default();
            let fk_hex = req.file_key.clone().unwrap_or_default();
            let recips = req.recipients.clone().unwrap_or_default();
            let fk_bytes = crypto::from_hex(&fk_hex).unwrap_or_default();
            if fk_bytes.len() != 32 {
                respond(false, "file_key must be 32 bytes of hex", None)
            } else {
                let mut fk = [0u8; 32];
                fk.copy_from_slice(&fk_bytes);
                match wallet.values().find(|k| k.name == wrapper) {
                    None => respond(false, &format!("no wrapper key for '{wrapper}'"), None),
                    Some(kp) => {
                        let seed = kp.seed_bytes();
                        let mut wrapped = serde_json::Map::new();
                        let mut sender_pub_hex = String::new();
                        let mut err: Option<String> = None;
                        for r in &recips {
                            match wallet.get(r) {
                                None => { err = Some(format!("recipient {r} not in wallet")); break; }
                                Some(rkp) => {
                                    let (_, r_enc_pub) = crypto::enc_keys_from_seed(&rkp.seed_bytes());
                                    let (opub, wblob) = crypto::wrap_file_key(&seed, &r_enc_pub, &fk);
                                    sender_pub_hex = crypto::enc_pub_bytes_hex(&opub);
                                    wrapped.insert(r.clone(),
                                        serde_json::Value::String(crypto::to_hex(&wblob)));
                                }
                            }
                        }
                        match err {
                            Some(e) => respond(false, &e, None),
                            None => respond(true, &format!("wrapped for {} recipient(s)", recips.len()),
                                Some(serde_json::json!({
                                    "sender_enc_pub": sender_pub_hex,
                                    "wrapped": wrapped,
                                }))),
                        }
                    }
                }
            }
        }
        "fetch_master" => {
            let myname = req.name.clone().unwrap_or_default();
            let cid = req.cid.clone().unwrap_or_default();
            let w_hex = req.wrapped_key.clone().unwrap_or_default();
            let sp_hex = req.sender_enc_pub.clone().unwrap_or_default();
            match wallet.values().find(|k| k.name == myname) {
                None => respond(false, &format!("no key for '{myname}'"), None),
                Some(kp) => {
                    let wblob = crypto::from_hex(&w_hex).unwrap_or_default();
                    let spub = crypto::pub_from_hex(&sp_hex);
                    let seed = kp.seed_bytes();
                    let res = (|| -> Result<String, String> {
                        let spub = spub?;
                        let fk = crypto::unwrap_file_key(&seed, &spub, &wblob)?;
                        let blob = store.fetch(&cid)?;
                        let plain = crypto::aes_decrypt(&fk, &blob)?;
                        String::from_utf8(plain).map_err(|e| e.to_string())
                    })();
                    match res {
                        Ok(p) => respond(true, "decrypted + verified",
                            Some(serde_json::json!({ "plaintext": p }))),
                        Err(e) => respond(false, &format!("fetch failed: {e}"), None),
                    }
                }
            }
        }
        _ => respond(false, &format!("unknown command: {}", req.cmd), None),
    }
}