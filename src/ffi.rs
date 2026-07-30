// ffi.rs: the in-app entry point — one C function the Expo native module calls
use crate::commands::handle_command;
use crate::chain::Chain;
use crate::session::Session;
use crate::keys::{KeyPair, load_wallet, WALLET_PATH};
use crate::cas::CasStore;
use std::collections::HashMap;
use std::ffi::{CStr, CString};
use std::os::raw::c_char;
use std::sync::Mutex;

struct NodeState {
    eco: Chain,
    clock: u64,
    pending: Option<Session>,
    wallet: HashMap<String, KeyPair>,
    store: CasStore,
}

static STATE: Mutex<Option<NodeState>> = Mutex::new(None);
// set by the Kotlin module on first command → the app's private files dir,
// so the wallet + CAS persist across restarts (inside the Android sandbox)
static BASE_PATH: Mutex<Option<String>> = Mutex::new(None);

fn wallet_path() -> String {
    match BASE_PATH.lock().unwrap().clone() {
        Some(b) => format!("{}/.signedoff_wallet", b),
        None => WALLET_PATH.to_string(),
    }
}
fn cas_root() -> String {
    match BASE_PATH.lock().unwrap().clone() {
        Some(b) => format!("{}/.signedoff_cas", b),
        None => ".signedoff_cas".to_string(),
    }
}

fn with_state<F: FnOnce(&mut NodeState) -> String>(f: F) -> String {
    let mut guard = STATE.lock().unwrap();
    let state = guard.get_or_insert_with(|| NodeState {
        eco: Chain::new(),
        clock: 0,
        pending: None,
        wallet: load_wallet(&wallet_path()),
        store: CasStore::new(&cas_root()),
    });
    f(state)
}

#[no_mangle]
pub extern "C" fn signedoff_handle_command(json: *const c_char) -> *mut c_char {
    let input = if json.is_null() {
        String::new()
    } else {
        unsafe { CStr::from_ptr(json) }.to_string_lossy().into_owned()
    };
    let wp = wallet_path();
    let out = with_state(|s| {
        handle_command(&mut s.eco, &mut s.clock, &mut s.pending, &mut s.wallet, &mut s.store, &wp, &input)
    });
    CString::new(out)
        .unwrap_or_else(|_| CString::new("{\"ok\":false,\"msg\":\"bad utf8\",\"data\":null}").unwrap())
        .into_raw()
}

#[no_mangle]
pub extern "C" fn signedoff_free_string(s: *mut c_char) {
    if !s.is_null() {
        unsafe { drop(CString::from_raw(s)); }
    }
}

// ── Android JNI bridge: called by the Kotlin Expo Module ──────────────
#[cfg(target_os = "android")]
mod android {
    use crate::commands::handle_command;
    use jni::objects::{JClass, JString};
    use jni::sys::jstring;
    use jni::JNIEnv;

    use super::{with_state, wallet_path, BASE_PATH};

    #[no_mangle]
    pub extern "system" fn Java_com_signedoff_app_ChainModule_nativeSetBasePath(
        mut env: JNIEnv,
        _class: JClass,
        path: JString,
    ) {
        let p: String = env
            .get_string(&path)
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        if !p.is_empty() {
            *BASE_PATH.lock().unwrap() = Some(p);
        }
    }

    #[no_mangle]
    pub extern "system" fn Java_com_signedoff_app_ChainModule_nativeHandleCommand(
        mut env: JNIEnv,
        _class: JClass,
        json: JString,
    ) -> jstring {
        let input: String = env
            .get_string(&json)
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let wp = wallet_path();
        let out = with_state(|s| {
            handle_command(
                &mut s.eco,
                &mut s.clock,
                &mut s.pending,
                &mut s.wallet,
                &mut s.store,
                &wp,
                &input,
            )
        });
        env.new_string(out)
            .expect("failed to create java string")
            .into_raw()
    }
}