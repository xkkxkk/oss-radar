use oss_radar::store::{Store, Tokens};
use serde_json::json;
use std::fs;
use std::path::PathBuf;

struct Temp(PathBuf);
impl Temp { fn new() -> Self { let p = std::env::temp_dir().join(format!("oss-store-test-{}-{}", std::process::id(), rand::random::<u64>())); fs::create_dir_all(&p).unwrap(); Self(p) } fn store(&self) -> Store { Store::at(self.0.clone(), b"test-machine".to_vec()) } }
impl Drop for Temp { fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); } }

#[test]
fn stored_tokens_are_encrypted_and_preferences_are_separate() {
    let tmp = Temp::new(); let store = tmp.store();
    assert!(store.bootstrap().unwrap().first_run);
    store.save_tokens(&Tokens { github: "never-plaintext-secret".into(), gitee: "gitee-secret".into() }).unwrap();
    store.save_prefs(&json!({"sort":"stars"})).unwrap();
    let state = store.bootstrap().unwrap();
    assert!(state.tokens.github && state.tokens.gitee);
    assert!(!state.first_run);
    assert_eq!(store.load_tokens().unwrap().github, "never-plaintext-secret");
    assert!(!fs::read_to_string(tmp.0.join("tokens.bin")).unwrap().contains("never-plaintext-secret"));
    assert!(!serde_json::to_string(&state).unwrap().contains("secret"));
    assert_eq!(fs::read(tmp.0.join("salt.bin")).unwrap().len(), 32);
}

#[test]
fn legacy_v1_ciphertext_remains_readable() {
    use aes_gcm::{Aes256Gcm, Nonce, aead::{Aead, KeyInit}};
    use sha2::{Digest, Sha256};
    use base64::{Engine, engine::general_purpose::STANDARD};
    let tmp = Temp::new(); let salt = [11u8; 32]; fs::write(tmp.0.join("salt.bin"), salt).unwrap();
    let mut h = Sha256::new(); h.update(b"oss-radar/token/v1"); h.update(b"test-machine"); h.update(salt);
    let key = h.finalize(); let cipher = Aes256Gcm::new_from_slice(&key).unwrap();
    let nonce = [7u8; 12]; let ct = cipher.encrypt(Nonce::from_slice(&nonce), br#"{"github":"legacy-gh","gitee":"legacy-gt"}"#.as_slice()).unwrap();
    let mut raw = nonce.to_vec(); raw.extend(ct); fs::write(tmp.0.join("tokens.bin"), STANDARD.encode(raw)).unwrap();
    assert_eq!(tmp.store().load_tokens().unwrap().github, "legacy-gh");
}

#[test]
fn corrupt_token_file_is_never_silently_replaced() {
    let tmp = Temp::new(); let store = tmp.store();
    fs::write(tmp.0.join("tokens.bin"), "corrupt-original").unwrap();
    assert!(store.bootstrap().is_err());
    assert!(store.save_tokens(&Tokens::default()).is_err());
    assert_eq!(fs::read_to_string(tmp.0.join("tokens.bin")).unwrap(), "corrupt-original");
    assert!(!tmp.0.join("salt.bin").exists());
}

#[test]
fn corrupt_salt_and_preferences_are_preserved() {
    let tmp = Temp::new(); let store = tmp.store();
    fs::write(tmp.0.join("salt.bin"), "bad-salt").unwrap();
    assert!(store.save_tokens(&Tokens::default()).is_err());
    assert_eq!(fs::read_to_string(tmp.0.join("salt.bin")).unwrap(), "bad-salt");
    fs::write(tmp.0.join("prefs.json"), "{broken").unwrap();
    assert!(store.save_prefs(&json!({"sort":"stars"})).is_err());
    assert_eq!(fs::read_to_string(tmp.0.join("prefs.json")).unwrap(), "{broken");
}

#[test]
fn missing_salt_with_existing_ciphertext_does_not_generate_a_new_salt() {
    let tmp = Temp::new(); let store = tmp.store();
    store.save_tokens(&Tokens { github:"secret".into(), gitee:String::new() }).unwrap();
    let original = fs::read(tmp.0.join("tokens.bin")).unwrap(); fs::remove_file(tmp.0.join("salt.bin")).unwrap();
    assert!(store.load_tokens().is_err()); assert!(store.save_tokens(&Tokens::default()).is_err());
    assert!(!tmp.0.join("salt.bin").exists()); assert_eq!(fs::read(tmp.0.join("tokens.bin")).unwrap(), original);
}
