// node.rs: local socket server — thin wrapper over the shared command handler
use signedoff_chain::commands::handle_command;
use signedoff_chain::chain::Chain;
use signedoff_chain::session::Session;
use signedoff_chain::keys::{KeyPair, load_wallet, WALLET_PATH};
use signedoff_chain::cas::CasStore;
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;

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
    let mut store = CasStore::new(".signedoff_cas");

    for stream in listener.incoming() {
        let Ok(stream) = stream else { continue };
        let reader = BufReader::new(&stream);
        let mut writer = &stream;
        for line in reader.lines() {
            let Ok(line) = line else { break };
            if line.trim().is_empty() { continue }
            let out = handle_command(&mut eco, &mut clock, &mut pending, &mut wallet, &mut store, &wallet_path, &line);
            let _ = writer.write_all(out.as_bytes());
            let _ = writer.write_all(b"\n");
        }
    }
}