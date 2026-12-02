use std::path::PathBuf;

use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce};
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

#[derive(Serialize, Deserialize, Clone, Default, Debug)]
pub struct Tokens {
    #[serde(default)]
    pub github: String,
    #[serde(default)]
    pub gitee: String,
}

/// 程序所在目录下的 data/，绿色版与安装版都把令牌放在这里
pub fn data_dir() -> PathBuf {
    let base = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|p| p.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."));
    let d = base.join("data");
    let _ = std::fs::create_dir_all(&d);
    d
}

fn p(name: &str) -> PathBuf {
    data_dir().join(name)
}

pub fn is_first_run() -> bool {
    !p("salt.bin").exists()
}

/// 首次运行时先把盐落盘，这样 is_first_run 只会在真正第一次为真
pub fn ensure_salt() {
    let _ = salt();
}

/// 机器指纹：优先读注册表 MachineGuid，失败则退化为计算机名
fn machine_seed() -> Vec<u8> {
    let mut out: Vec<u8> = Vec::new();
    if let Ok(o) = std::process::Command::new("reg")
        .args([
            "query",
            r"HKLM\SOFTWARE\Microsoft\Cryptography",
            "/v",
            "MachineGuid",
        ])
        .output()
    {
        let s = String::from_utf8_lossy(&o.stdout).to_string();
        for line in s.lines() {
            if line.contains("MachineGuid") {
                out.extend_from_slice(line.trim().as_bytes());
            }
        }
    }
    if out.is_empty() {
        out.extend_from_slice(std::env::var("COMPUTERNAME").unwrap_or_default().as_bytes());
        out.extend_from_slice(std::env::var("USERNAME").unwrap_or_default().as_bytes());
    }
    out
}

/// 每份安装独立的随机盐，首次运行时生成并落盘
fn salt() -> [u8; 32] {
    let path = p("salt.bin");
    if let Ok(b) = std::fs::read(&path) {
        if b.len() == 32 {
            let mut s = [0u8; 32];
            s.copy_from_slice(&b);
            return s;
        }
    }
    let mut s = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut s);
    let _ = std::fs::write(&path, s);
    s
}

fn key() -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(b"oss-radar/token/v1");
    h.update(machine_seed());
    h.update(salt());
    let d = h.finalize();
    let mut k = [0u8; 32];
    k.copy_from_slice(&d);
    k
}

/// 密文格式：[12 字节 nonce][AES-256-GCM 密文]
pub fn save_tokens(t: &Tokens) -> Result<(), String> {
    let plain = serde_json::to_vec(t).map_err(|e| e.to_string())?;
    let cipher = Aes256Gcm::new_from_slice(&key()).map_err(|e| e.to_string())?;
    let mut nonce = [0u8; 12];
    rand::thread_rng().fill_bytes(&mut nonce);
    let ct = cipher
        .encrypt(Nonce::from_slice(&nonce), plain.as_ref())
        .map_err(|_| "加密失败".to_string())?;
    let mut out = Vec::with_capacity(12 + ct.len());
    out.extend_from_slice(&nonce);
    out.extend_from_slice(&ct);
    std::fs::write(p("tokens.bin"), B64.encode(out)).map_err(|e| format!("写入失败: {e}"))
}

pub fn load_tokens() -> Tokens {
    let raw = match std::fs::read_to_string(p("tokens.bin")) {
        Ok(s) => s,
        Err(_) => return Tokens::default(),
    };
    let buf = match B64.decode(raw.trim()) {
        Ok(b) => b,
        Err(_) => return Tokens::default(),
    };
    if buf.len() < 13 {
        return Tokens::default();
    }
    let (nonce, ct) = buf.split_at(12);
    let cipher = match Aes256Gcm::new_from_slice(&key()) {
        Ok(c) => c,
        Err(_) => return Tokens::default(),
    };
    match cipher.decrypt(Nonce::from_slice(nonce), ct) {
        Ok(plain) => serde_json::from_slice(&plain).unwrap_or_default(),
        // 换机器 / 盐文件被删，解不开就当空令牌，重新设置即可
        Err(_) => Tokens::default(),
    }
}

pub fn clear_tokens() {
    let _ = std::fs::remove_file(p("tokens.bin"));
}

fn prefs_path() -> PathBuf {
    p("prefs.json")
}

pub fn save_prefs(json: &str) {
    let _ = std::fs::write(prefs_path(), json);
}

pub fn load_prefs() -> Option<String> {
    std::fs::read_to_string(prefs_path()).ok()
}