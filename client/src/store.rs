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
    let mut query = std::process::Command::new("reg");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        query.creation_flags(0x0800_0000); // CREATE_NO_WINDOW; preserve MachineGuid bytes.
    }
    if let Ok(o) = query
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

/// 新宿主使用显式错误接口，旧加密格式保持兼容。
#[derive(Clone)]
pub struct Store { dir: PathBuf, seed: Vec<u8> }
#[derive(Serialize)]
pub struct Configured { pub github: bool, pub gitee: bool }
#[derive(Serialize)]
#[serde(rename_all="camelCase")]
pub struct Bootstrap { pub tokens: Configured, pub prefs: serde_json::Value, pub first_run: bool }
impl Store {
    pub fn at(dir: PathBuf, seed: Vec<u8>) -> Self { Self {dir,seed} }
    pub fn current() -> Self { Self::at(data_dir(),machine_seed()) }
    fn read(&self, name: &str) -> Result<Option<Vec<u8>>,String> {
        match std::fs::read(self.dir.join(name)) {
            Ok(v)=>Ok(Some(v)), Err(e) if e.kind()==std::io::ErrorKind::NotFound=>Ok(None),
            Err(e)=>Err(format!("无法读取 {name}: {e}"))
        }
    }
    fn checked_key(&self) -> Result<[u8;32],String> {
        let salt = match self.read("salt.bin")? {
            Some(s) if s.len()==32=>s,
            Some(_)=>return Err("salt.bin 已损坏，未覆盖原文件".into()),
            None=>{
                if self.dir.join("tokens.bin").exists() { return Err("令牌文件存在但盐文件缺失，未覆盖原文件".into()); }
                std::fs::create_dir_all(&self.dir).map_err(|e|e.to_string())?;
                let mut s=vec![0u8;32]; rand::thread_rng().fill_bytes(&mut s);
                use std::io::Write;
                let mut f=std::fs::OpenOptions::new().write(true).create_new(true).open(self.dir.join("salt.bin")).map_err(|e|e.to_string())?;
                f.write_all(&s).and_then(|_|f.sync_all()).map_err(|e|e.to_string())?; s
            }
        };
        let mut h=Sha256::new(); h.update(b"oss-radar/token/v1"); h.update(&self.seed); h.update(salt);
        Ok(h.finalize().into())
    }
    pub fn load_tokens(&self) -> Result<Tokens,String> {
        let Some(raw)=self.read("tokens.bin")? else {
            if self.read("salt.bin")?.is_some() { self.checked_key()?; }
            return Ok(Tokens::default());
        };
        let raw=std::str::from_utf8(&raw).map_err(|_|"令牌文件格式损坏")?;
        let data=B64.decode(raw.trim()).map_err(|_|"令牌文件格式损坏")?;
        if data.len()<28 { return Err("令牌文件不完整".into()); }
        let cipher=Aes256Gcm::new_from_slice(&self.checked_key()?).map_err(|_|"密钥错误")?;
        let plain=cipher.decrypt(Nonce::from_slice(&data[..12]),&data[12..]).map_err(|_|"令牌解密失败，请检查原机器和盐文件，原数据未覆盖")?;
        serde_json::from_slice(&plain).map_err(|_|"令牌内容损坏".into())
    }
    fn write(&self, name:&str, bytes:&[u8]) -> Result<(),String> {
        use std::io::Write;
        std::fs::create_dir_all(&self.dir).map_err(|e|e.to_string())?;
        let path=self.dir.join(name);
        let temporary=self.dir.join(format!("{name}.{}.tmp",rand::random::<u64>()));
        let mut f=std::fs::OpenOptions::new().create_new(true).write(true).open(&temporary).map_err(|e|e.to_string())?;
        f.write_all(bytes).and_then(|_|f.sync_all()).map_err(|e|e.to_string())?;
        drop(f);
        #[cfg(windows)] {
            use std::os::windows::ffi::OsStrExt;
            use windows_sys::Win32::Storage::FileSystem::{MoveFileExW,MOVEFILE_REPLACE_EXISTING,MOVEFILE_WRITE_THROUGH};
            let a:Vec<u16>=temporary.as_os_str().encode_wide().chain(Some(0)).collect();
            let b:Vec<u16>=path.as_os_str().encode_wide().chain(Some(0)).collect();
            if unsafe{MoveFileExW(a.as_ptr(),b.as_ptr(),MOVEFILE_REPLACE_EXISTING|MOVEFILE_WRITE_THROUGH)}==0 { return Err(std::io::Error::last_os_error().to_string()); }
        }
        #[cfg(not(windows))] std::fs::rename(&temporary,&path).map_err(|e|e.to_string())?;
        Ok(())
    }
    pub fn save_tokens(&self, tokens:&Tokens) -> Result<(),String> {
        self.load_tokens()?;
        let cipher=Aes256Gcm::new_from_slice(&self.checked_key()?).map_err(|_|"密钥错误")?;
        let mut nonce=[0u8;12]; rand::thread_rng().fill_bytes(&mut nonce);
        let plain=serde_json::to_vec(tokens).map_err(|e|e.to_string())?;
        let ct=cipher.encrypt(Nonce::from_slice(&nonce),plain.as_slice()).map_err(|_|"加密失败")?;
        let mut data=nonce.to_vec(); data.extend(ct);
        self.write("tokens.bin",B64.encode(data).as_bytes())
    }
    pub fn load_prefs(&self) -> Result<serde_json::Value,String> {
        match self.read("prefs.json")? { None=>Ok(serde_json::json!({})), Some(b)=>serde_json::from_slice(&b).map_err(|_|"prefs.json 损坏，未覆盖原文件".into()) }
    }
    pub fn save_prefs(&self, prefs:&serde_json::Value) -> Result<(),String> {
        self.load_prefs()?; crate::bridge::validate_prefs(prefs)?;
        self.write("prefs.json",&serde_json::to_vec(prefs).map_err(|e|e.to_string())?)
    }
    pub fn load_library(&self) -> Result<serde_json::Value,String> {
        let v=match self.read("library.json")? {
            None=>serde_json::json!({"favorites":[],"links":[],"notifications":[],"backgroundEnabled":false}),
            Some(b)=>serde_json::from_slice(&b).map_err(|_|"library.json 损坏，未覆盖原文件")?,
        };
        if !v.is_object() || ["favorites","links","notifications"].iter().any(|key|!v.get(*key).map_or(false,|f|f.is_array())) || !v.get("backgroundEnabled").map_or(false,|b|b.is_boolean()) {return Err("更新中心数据格式异常，未覆盖原文件".into());}
        crate::settings::with_defaults(v)
    }
    pub fn save_library(&self, library:&serde_json::Value)->Result<(),String>{
        self.load_library()?;
        let library=crate::settings::with_defaults(library.clone())?;
        let notifications=library["notifications"].as_array().ok_or("通知数据异常")?;
        if notifications.len()>10_000 {return Err("消息已达到 10000 条上限，请先删除旧消息".into());}
        let bytes=serde_json::to_vec(&library).map_err(|e|e.to_string())?;
        if bytes.len()>32*1024*1024 {return Err("更新中心数据超过 32 MiB 上限，请先清理消息".into());}
        self.write("library.json",&bytes)
    }
    pub fn save_favorites(&self, favorites:&serde_json::Value) -> Result<(),String> {
        let list=favorites.as_array().ok_or("收藏必须是列表")?;
        if list.len()>500 {return Err("最多收藏500个仓库".into());}
        let mut clean=Vec::new();let mut seen=std::collections::HashSet::new();
        for r in list {
            let pf=r.get("platform").and_then(|v|v.as_str()).ok_or("缺少平台")?;
            let full=r.get("full").and_then(|v|v.as_str()).ok_or("缺少仓库名称")?;
            let parts:Vec<_>=full.split('/').collect();
            if !matches!(pf,"github"|"gitee") || full.len()>250 || parts.len()!=2 || parts.iter().any(|p|p.is_empty()||*p=="."||*p==".."||!p.bytes().all(|c|c.is_ascii_alphanumeric()||b"._-".contains(&c))) {return Err("无效仓库".into());}
            if !seen.insert(format!("{pf}:{full}")){continue;}
            clean.push(serde_json::json!({"platform":pf,"full":full,"name":parts[1],"owner":parts[0],"desc":r.get("desc").and_then(|v|v.as_str()).unwrap_or("").chars().take(2000).collect::<String>(),"stars":r.get("stars").and_then(|v|v.as_u64()).unwrap_or(0)}));
        }
        let mut library=self.load_library()?;library["favorites"]=serde_json::Value::Array(clean);
        self.write("library.json",&serde_json::to_vec(&library).map_err(|e|e.to_string())?)
    }
    pub fn bootstrap(&self) -> Result<Bootstrap,String> {
        let t=self.load_tokens()?;
        let prefs=self.load_prefs()?; crate::bridge::validate_prefs(&prefs)?;
        Ok(Bootstrap {tokens:Configured {github:!t.github.is_empty(),gitee:!t.gitee.is_empty()},prefs,first_run:!self.dir.join("salt.bin").exists()})
    }
}