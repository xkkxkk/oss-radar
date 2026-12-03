use serde_json::{json, Value};

fn text_id(value: &Value) -> Option<String> {
    value.as_str().map(ToOwned::to_owned).or_else(|| value.as_u64().map(|n| n.to_string()))
}

fn is_source(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.contains("source code") || lower.contains("source-code") || lower.contains("source_code")
}

pub fn normalize(platform: &str, release: &Value) -> Result<Value, String> {
    if !matches!(platform, "github" | "gitee") { return Err("不支持的发行平台".into()); }
    let release_id = text_id(&release["id"]).ok_or("发行版缺少 ID")?;
    let tag = release.get("tag_name").or_else(|| release.get("tagName")).and_then(Value::as_str).ok_or("发行版缺少标签")?;
    let source = release.get("assets").and_then(Value::as_array).ok_or("发行附件格式异常")?;
    let mut assets = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for item in source {
        let Some(id) = text_id(&item["id"]) else { continue };
        let Some(name) = item["name"].as_str() else { continue };
        if name.is_empty() || name.len() > 255 || is_source(name) || !seen.insert(id.clone()) { continue; }
        let download_url = item.get("browser_download_url").and_then(Value::as_str).unwrap_or("");
        if download_url.is_empty() { continue; }
        assets.push(json!({
            "id": id,
            "name": name,
            "size": item["size"].as_u64(),
            "downloadUrl": download_url,
            "digest": item.get("digest").cloned().unwrap_or(Value::Null)
        }));
    }
    Ok(json!({"releaseId":release_id,"tag":tag,"assets":assets}))
}

fn tokens(name: &str) -> Vec<String> {
    name.to_ascii_lowercase().replace("x86_64", "x64").replace("amd64", "x64").replace("aarch64", "arm64")
        .split(|c: char| !c.is_ascii_alphanumeric()).filter(|s| !s.is_empty()).map(ToOwned::to_owned).collect()
}

pub fn rank_assets(assets: &[Value], os: &str, arch: &str) -> Vec<Value> {
    assets.iter().map(|asset| {
        let mut ranked = asset.clone();
        let name = asset["name"].as_str().unwrap_or("");
        let parts = tokens(name);
        let lower = name.to_ascii_lowercase();
        let source = is_source(name) || lower.ends_with(".appimage") || lower.ends_with(".tar.gz") || lower.ends_with(".tar.xz");
        let windows = parts.iter().any(|p| matches!(p.as_str(), "win" | "windows")) || lower.ends_with(".exe") || lower.ends_with(".msi") || lower.ends_with(".msix");
        let linux = parts.iter().any(|p| p == "linux") || lower.ends_with(".appimage");
        let mac = parts.iter().any(|p| matches!(p.as_str(), "mac" | "macos" | "darwin" | "osx")) || lower.ends_with(".dmg");
        let detected = if parts.iter().any(|p| p == "arm64") { Some("arm64") }
            else if parts.iter().any(|p| p == "x64") { Some("x64") }
            else if parts.iter().any(|p| matches!(p.as_str(), "x86" | "i386" | "i686" | "win32")) { Some("x86") }
            else { None };
        let platform_ok = match os { "windows" => windows && !linux && !mac, "linux" => linux && !windows && !mac, "macos" => mac && !windows && !linux, _ => false };
        let compatible = !source && platform_ok && detected == Some(arch);
        let needs_confirmation = !source && platform_ok && detected.is_none();
        let reason = if source { "源码或非安装附件" } else if !platform_ok { "操作系统不匹配" } else if detected.is_none() { "架构不明确，需要人工确认" } else if !compatible { "处理器架构不匹配" } else { "与本机系统和架构匹配" };
        ranked["compatible"] = json!(compatible);
        ranked["needsConfirmation"] = json!(needs_confirmation);
        ranked["reason"] = json!(reason);
        ranked["arch"] = json!(detected.unwrap_or("unknown"));
        ranked["format"] = json!(if lower.ends_with(".msi") || lower.ends_with(".msix") || lower.ends_with(".exe") { "installer" } else { "portable" });
        ranked
    }).collect()
}
