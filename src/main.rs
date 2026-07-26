// main.rs: interactive console for the SignedOff ecosystem

use signedoff_chain::agreement::{Agreement, Track, Provenance, SplitShare, Signature, validate_splits};
use signedoff_chain::keys::{KeyPair, load_wallet, save_wallet, WALLET_PATH};
use signedoff_chain::session::Session;
use signedoff_chain::chain::Chain;
use std::io::{self, Write};
use std::collections::HashMap;

fn ask(prompt: &str) -> String {
    print!("{prompt}");
    io::stdout().flush().unwrap();
    let mut s = String::new();
    io::stdin().read_line(&mut s).unwrap();
    s.trim().to_string()
}

fn short(h: &str) -> &str {
    &h[..h.len().min(12)]
}

fn now(counter: &mut u64) -> u64 {
    *counter += 60;
    1_700_000_000 + *counter
}

fn main() {
    let mut eco = Chain::new();
    let mut clock: u64 = 0;
    let mut pending: Option<Session> = None;
    let mut wallet: HashMap<String, KeyPair> = load_wallet(WALLET_PATH);

    println!(" SignedOff Ecosystem Console");
    println!("=========================================");
    println!("D1: agreement ledger · D2: distribution ledger · D3: root · D4: anchor");
    println!("Loaded {} key(s) from disk.", wallet.len());

    loop {
        println!("\n--- menu ---");
        println!(" 1) New track + splits");
        println!(" 2) Sign");
        println!(" 3) Distribute");
        println!(" 4) View state of ecosystem");
        println!(" 5) Tamper test");
        println!(" 6) Show my keys");
        println!(" 0) Quit");
        let choice = ask("> ");

        match choice.as_str() {
                        "1" => {
                let title = ask("Track title: ");
                let master = ask("Master file hash (type anything): ");
                let place  = ask("Location (e.g. Kigali, RW): ");
                let n: usize = ask("How many collaborators? ").parse().unwrap_or(0);
                let (mut splits, mut required, mut creators, mut new_keys) = (vec![], vec![], vec![], vec![]);
                for i in 0..n {
                    let name = ask(&format!("  collaborator {} name: ", i + 1));
                    let kp = KeyPair::generate(&name);
                    let pubkey = kp.pubkey_hex();
                    let pct: f64 = ask("  their split %: ").parse().unwrap_or(0.0);
                    let rights = ask("  rights type (master/publishing/mechanical): ");
                    splits.push(SplitShare {
                        owner: pubkey.clone(),
                        name: name.clone(),
                        percentage: pct,
                        rights_type: rights,
                    });
                    required.push(pubkey.clone());
                    creators.push(name);
                    new_keys.push((pubkey, kp));
                }
                match validate_splits(&splits) {
                    Err(e) => println!("Invalid session: {e}. Nothing created."),
                    Ok(()) => {
                        for (pubkey, kp) in new_keys {
                            println!("    key generated for {}: {}...{}", kp.name, &pubkey[..8], &pubkey[56..]);
                            wallet.insert(pubkey, kp);
                        }
                        let _ = save_wallet(&wallet, WALLET_PATH);
                        let ts = now(&mut clock);
                        let agreement = Agreement {
                            track: Track { track_id: format!("trk_{ts}"), title, master_file_hash: master, uploaded_at: ts },
                            provenance: Provenance { created_by: creators, place, created_at: ts },
                            splits, required_signers: required, signatures: vec![],
                        };
                        pending = Some(Session::open(agreement));
                        println!("Session opened. Status: ESCROW.");
                    }
                }
            }
            "2" => {
                match pending.as_mut() {
                    None => println!("No open session."),
                    Some(sess) => {
                        // show who still needs to sign
                        println!("Required signers:");
                        for pk in &sess.agreement.required_signers {
                            let name = sess.agreement.splits.iter()
                                .find(|s| &s.owner == pk)
                                .map(|s| s.name.as_str()).unwrap_or("?");
                            let done = sess.agreement.signatures.iter().any(|s| &s.signer == pk);
                            println!("  {} ({}) {}", name, short(pk), if done { "✓" } else { "·" });
                        }
                        let name = ask("Sign as (name): ");
                        // find the keypair by name
                        let kp = wallet.values().find(|k| k.name == name);
                        let Some(kp) = kp else {
                            println!("No key found for '{name}'.");
                            continue;
                        };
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
                                let sess_done = pending.take().unwrap();
                                let ts2 = now(&mut clock);
                                match eco.seal(&sess_done, ts2) {
                                    Ok(_) => println!("Signed by {name}. Escrow complete. Block sealed."),
                                    Err(e) => { println!("seal error: {e}"); pending = Some(sess_done); }
                                }
                            }
                            Ok(false) => println!("Signed by {name}. Waiting on others."),
                            Err(reason) => {
                                println!("REJECTED: {reason}");
                                eco.record_rejected_signature(&name, &reason, ts);
                            }
                        }
                    }
                }
            }
            "3" => {
                let pro = ask("Distributor / PRO name: ");
                let ts = now(&mut clock);
                match eco.distribute(&pro, ts) {
                    Ok(_) => println!("Handed to {pro}."),
                    Err(e) => println!("{e}"),
                }
            }
            "4" => {
                println!("\n---- ECOSYSTEM STATE ----");
                println!("D1 sealed agreements: {}", eco.blocks.len() - 1);
                for b in eco.blocks.iter().skip(1) {
                    println!("   - {} | {} | master {} | hash {}...",
                        b.agreement.track.title,
                        b.agreement.splits.iter()
                            .map(|s| format!("{}={}%", s.name, s.percentage))
                            .collect::<Vec<_>>().join(" "),
                        b.agreement.track.master_file_hash, short(&b.hash));
                }
                println!("D2 handoffs: {}", eco.distribution.blocks.len());
                for d in &eco.distribution.blocks {
                    println!("   - -> {} | hash {}...", d.distributor, short(&d.hash));
                }
                println!("D3 root: {}... ({} notches)", short(&eco.root_layer.root), eco.root_layer.notches);
                println!("D4 anchor ({} blocks):", eco.pedal_chain.blocks.len());
                for pb in eco.pedal_chain.blocks.iter().skip(1) {
                    println!("   [{}] {:?}  {}  hash {}...", pb.index, pb.kind, pb.detail, short(&pb.hash));
                }
                let reports = eco.audit();
                if reports.is_empty() {
                    println!("\nAUDIT: clean.");
                } else {
                    println!("\nAUDIT: {} problem(s):", reports.len());
                    for r in &reports {
                        println!("   ! [{}] block {} -> {}", r.layer, r.index, r.reason);
                    }
                }
                println!("=========================");
            }
            "5" => {
                if eco.blocks.len() < 2 { println!("Nothing sealed yet."); }
                else {
                    println!(" a) alter a split %");
                    println!(" b) forge pedal_ref");
                    println!(" c) forge D3 root");
                    match ask("> ").as_str() {
                        "a" => { eco.blocks[1].agreement.splits[0].percentage = 99.9; println!("done."); }
                        "b" => { eco.blocks[1].pedal_ref = "forged".into(); println!("done."); }
                        "c" => { eco.root_layer.root = "forged_root".into(); println!("done."); }
                        _ => { println!("nothing done."); continue; }
                    }
                    let reports = eco.audit();
                    println!("AUDIT: {} problem(s)", reports.len());
                    for r in &reports {
                        println!("   ! [{}] block {} -> {}", r.layer, r.index, r.reason);
                    }
                }
            }
            "6" => {
                if wallet.is_empty() { println!("No keys generated yet."); }
                for (pk, kp) in &wallet {
                    println!("  {} -> {}...{}", kp.name, &pk[..8], &pk[56..]);
                }
            }
            "0" => { println!("Thank you for using SignedOff."); break; }
            _ => println!("pick a number."),
        }
    }
}