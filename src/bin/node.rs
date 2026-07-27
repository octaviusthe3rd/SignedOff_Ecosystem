// node.rs: local socket server the app talks to, instead of a remote server

use signedoff_chain::agreement::{Agreement, Track, Provenance, SplitShare, Signature, validate_splits};
use signedoff_chain::session::Session;
use signedoff_chain::chain::Chain;
use signedoff_chain::keys::{KeyPair, load_wallet, save_wallet, WALLET_PATH};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use serde::{Deserialize, Serialize};
use signedoff_chain::chain::ChainSnapshot;
use std::net::TcpStream;


#[derive(Deserialize)]
struct Request {
    cmd: String,
    // create_session
    title: Option<String>,
    master_hash: Option<String>,
    place: Option<String>,
    collaborators: Option<Vec<Collab>>,
    // sign
    name: Option<String>,
    // distribute
    distributor: Option<String>,
    // tamper
    target: Option<String>,
        // sync
    peer: Option<String>,
}

#[derive(Deserialize)]
struct Collab {
    name: String,
    pct: f64,
    rights: String,
}

#[derive(Serialize)]
struct Response {
    ok: bool,
    msg: String,
    data: Option<serde_json::Value>,
}

fn respond(ok: bool, msg: &str, data: Option<serde_json::Value>) -> String {
    let r = Response { ok, msg: msg.into(), data };
    serde_json::to_string(&r).unwrap()
}

fn main() {
    let port = std::env::var("SIGNEDOFF_PORT").unwrap_or_else(|_| "9876".into());
    let addr = format!("127.0.0.1:{port}");
    let listener = TcpListener::bind(&addr).expect("failed to bind");
    println!("SignedOff node listening on {addr}");

    let mut eco = Chain::new();
    let mut clock: u64 = 0;
    let mut pending: Option<Session> = None;
    let wallet_path = std::env::var("SIGNEDOFF_WALLET").unwrap_or_else(|_| WALLET_PATH.into());
    let mut wallet: HashMap<String, KeyPair> = load_wallet(&wallet_path);
    println!("Loaded {} key(s) from disk.", wallet.len());

    fn now(counter: &mut u64) -> u64 {
        *counter += 60;
        1_700_000_000 + *counter
    }

    for stream in listener.incoming() {
        let Ok(stream) = stream else { continue };
        let reader = BufReader::new(&stream);
        let mut writer = &stream;

        for line in reader.lines() {
            let Ok(line) = line else { break };
            if line.trim().is_empty() { continue }

            let Ok(req) = serde_json::from_str::<Request>(&line) else {
                let _ = writer.write_all(b"{\"ok\":false,\"msg\":\"bad json\",\"data\":null}\n");
                continue;
            };

            let out = match req.cmd.as_str() {
                "create_session" => {
                    let title = req.title.unwrap_or_default();
                    let master = req.master_hash.unwrap_or_default();
                    let place = req.place.unwrap_or_default();
                    let collabs = req.collaborators.unwrap_or_default();

                    if title.is_empty() || collabs.is_empty() {
                        respond(false, "title and at least one collaborator required", None)
                                    } else {
                    let (mut splits, mut required, mut creators, mut new_keys) = (vec![], vec![], vec![], vec![]);
                    for c in &collabs {
                        let kp = KeyPair::generate(&c.name);
                        let pubkey = kp.pubkey_hex();
                        splits.push(SplitShare {
                            owner: pubkey.clone(),
                            name: c.name.clone(),
                            percentage: c.pct,
                            rights_type: c.rights.clone(),
                        });
                        required.push(pubkey.clone());
                        creators.push(c.name.clone());
                        new_keys.push((pubkey, kp));
                    }
                    match validate_splits(&splits) {
                        Err(e) => respond(false, &e, None),
                        Ok(()) => {
                            for (pubkey, kp) in new_keys {
                                wallet.insert(pubkey, kp);
                            }
                            let _ = save_wallet(&wallet, &wallet_path);
                            let ts = now(&mut clock);
                            let agreement = Agreement {
                                track: Track {
                                    track_id: format!("trk_{ts}"),
                                    title, master_file_hash: master, uploaded_at: ts,
                                },
                                provenance: Provenance { created_by: creators, place, created_at: ts },
                                splits, required_signers: required, signatures: vec![],
                            };
                            pending = Some(Session::open(agreement));
                            let names: Vec<String> = collabs.iter().map(|c| c.name.clone()).collect();
                            respond(true, "session opened, escrow active",
                                Some(serde_json::json!({ "signers": names })))
                        }
                    }
                }
            }
                "sign" => {
    let name = req.name.clone().unwrap_or_default();
    // take the session out to avoid borrow conflicts
    let taken = pending.take();
    match taken {
        None => respond(false, "no open session", None),
        Some(mut sess) => {
            let kp = wallet.values().find(|k| k.name == name);
            match kp {
                None => {
                    pending = Some(sess); // put it back
                    respond(false, &format!("no key for '{name}'"), None)
                }
                Some(kp) => {
                    let ts = now(&mut clock);
                    let message = sess.agreement.canonical();
                    let sig_hex = kp.sign(message.as_bytes());
                    let signature = Signature {
                        signer: kp.pubkey_hex(),
                        sig_hex,
                        signed_at: ts,
                    };
                    match sess.try_sign(signature) {
                        Ok(true) => {
                            let ts2 = now(&mut clock);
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
                                    pending = Some(sess);
                                    respond(false, &e, None)
                                }
                            }
                        }
                        Ok(false) => {
                            pending = Some(sess);
                            respond(true, "signed, waiting on others", None)
                        }
                        Err(reason) => {
                            eco.record_rejected_signature(&name, &reason, ts);
                            pending = Some(sess);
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
                        let ts = now(&mut clock);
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
                            _ => { respond(false, "target must be a, b, or c", None); continue; }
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
                _ => respond(false, &format!("unknown command: {}", req.cmd), None),
            };

            let _ = writer.write_all(out.as_bytes());
            let _ = writer.write_all(b"\n");
        }
    }
}