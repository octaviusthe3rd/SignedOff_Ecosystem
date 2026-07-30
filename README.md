# SignedOff
### Own your sound. On the record.

A mobile app where music collaborators can define splits, provenance, sign an agreement and seal it onto a tamper-evident blockchain, that no one who can rewrite.

---

## How it works

**D1** (Agreement ledger) - Sealed sessions: track + splits + ed25519 signatures.
**D2** (Distribution ledger) - Handoffs to distributors / PROs / Labels, each pinned to its D1 block.
**D3** (Rolling root) - Folds snapshots of the other three layers into one replayable root.
**D4** (Anchor) - Append-only audit trail; witnesses every move in the ecosystem chronologically.

The layers **interlock:** D1's seal references a D4 witness;
D3 folds D4's tip (current hash); D4 records D3's root. The audit cross-checks all of it in every
direction, so tampering with any layer is detected.


## Current Features

- Forge an on-device key-pair (ed25519).
- Create a session with **two-pie splits:** master & publishing, each with its own 100% pool.
- **Hold-to-sign** sealed by real Android biometrics.
- **Watch the chain audit** in realtime.
- **Query a block by hash** verifying if its on the record or not.
- A trace of under every agreement, hash by hash under the tab, **You**.
- Encrypted master recording storage with per-recipient key wrapping (AES-GCM + x25519).

## Tech stack

- **Rust** - the chain, crypto, and command handler.
- **Expo / React Native (TypeScript)** — the mobile app.
- **JNI** — Rust to Android bridge (`cargo-ndk` builds the `.so` file).
- **ed25519-dalek, x25519-dalek, aes-gcm, sha2** — the cryptography.
- **expo-local-authentication** — Android BiometricPrompt.

## Build & run

```bash
                        # 1. Build the Rust chain for Android
                        cargo ndk -t arm64-v8a -o . build --release

                        # 2. Drop the .so into the Expo module
                        cp libsignedoff_chain.so \
                        SignedOffApp/modules/signedoff-chain/android/src/main/jniLibs/arm64-v8a/

                        # 3. Build the app
                        cd SignedOffApp
                        npx expo install
                        npx expo run:android