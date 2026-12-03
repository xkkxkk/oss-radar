use std::time::Duration;

use base64::{engine::general_purpose::STANDARD as B64, Engine};
use serde_json::Value;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Platform {
    GitHub,
    Gitee,
}

impl Platform {
    pub fn label(self) -> &'static str {
        match self {
            Platform::GitHub => "GitHub",
            Platform::Gitee => "Gitee",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SortKey {
    Stars,
    Forks,
    Updated,
}

impl SortKey {
    pub fn label(self) -> &'static str {
        match self {
            SortKey::Stars => "Star 最多",
            SortKey::Forks => "Fork 最多",
            SortKey::Updated => "最近更新",
        }
    }
    pub fn github_value(self) -> &'static str {
        match self {
            SortKey::Stars => "stars",
            SortKey::Forks => "forks",
            SortKey::Updated => "updated",
        }
    }
}

#[derive(Clone)]
pub struct Filters {
    pub lang: String,
    pub topic: String,
    pub min_stars: u64,
    pub days: u32,
    pub sort: SortKey,
    pub per_page: u32,
    pub hide_archived: bool,
    pub hide_fork: bool,
}

impl Default for Filters {
    fn default() -> Self {
        Self {
            lang: String::new(),
            topic: String::new(),
            min_stars: 10_000,
            days: 30,
            sort: SortKey::Stars,
            per_page: 30,
            hide_archived: true,
            hide_fork: false,
        }
    }
}

#[derive(Clone)]
pub struct Repo {
    pub platform: Platform,
    pub owner: String,
    pub name: String,
    pub full_name: String,
    pub desc: String,
    pub stars: u64,
    pub forks: u64,
    pub issues: u64,
    pub lang: String,
    pub pushed: String,
    pub created: String,
    pub url: String,
    pub avatar: String,
    pub topics: Vec<String>,
    pub archived: bool,
    pub gvp: bool,
    pub fork: bool,
}

#[derive(Clone)]
pub struct Preview {
    pub platform: Platform,
    pub full_name: String,
    pub desc: String,
    pub stars: u64,
    pub forks: u64,
    pub issues: u64,
    pub watchers: u64,
    pub lang: String,
    pub pushed: String,
    pub created: String,
    pub url: String,
    pub homepage: String,
    pub license: String,
    pub branch: String,
    pub size: String,
    pub readme: String,
    pub readme_note: String,
}

// ---------------- 基础工具 ----------------

fn enc(s: &str) -> String {
    let mut o = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                o.push(b as char)
            }
            _ => o.push_str(&format!("%{:02X}", b)),
        }
    }
    o
}

fn http_get(url: &str, headers: &[(String, String)]) -> Result<(u16, String), String> {
    let mut req = ureq::get(url).timeout(Duration::from_secs(25));
    for (k, v) in headers {
        req = req.set(k, v);
    }
    match req.call() {
        Ok(r) => Ok((r.status(), r.into_string().unwrap_or_default())),
        Err(ureq::Error::Status(code, r)) => Ok((code, r.into_string().unwrap_or_default())),
        Err(e) => Err(format!("网络请求失败：{e}")),
    }
}

fn jstr(v: &Value, k: &str) -> String {
    v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string()
}

fn jnum(v: &Value, k: &str) -> u64 {
    v.get(k).and_then(|x| x.as_u64()).unwrap_or(0)
}

fn jbool(v: &Value, k: &str) -> bool {
    v.get(k).and_then(|x| x.as_bool()).unwrap_or(false)
}

fn fmt_size(v: &Value) -> String {
    match v.get("size").and_then(|x| x.as_u64()) {
        Some(kb) if kb > 0 => {
            if kb >= 1024 {
                format!("{:.1} MB", kb as f64 / 1024.0)
            } else {
                format!("{kb} KB")
            }
        }
        _ => String::new(),
    }
}

fn day_only(s: &str) -> String {
    if s.len() >= 10 {
        s[..10].to_string()
    } else {
        s.to_string()
    }
}

pub fn date_to_days(s: &str) -> Option<i64> {
    let d = day_only(s);
    let p: Vec<i64> = d.split('-').filter_map(|x| x.parse().ok()).collect();
    if p.len() != 3 {
        return None;
    }
    let (mut y, m, dd) = (p[0], p[1], p[2]);
    if m <= 2 {
        y -= 1;
    }
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = if m > 2 { m - 3 } else { m + 9 };
    let doy = (153 * mp + 2) / 5 + dd - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some(era * 146097 + doe - 719468)
}

pub fn today_days() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64 / 86400)
        .unwrap_or(0)
}

pub fn time_ago(date: &str) -> String {
    let Some(d) = date_to_days(date) else {
        return date.to_string();
    };
    let diff = today_days() - d;
    match diff {
        i if i <= 0 => "今天".to_string(),
        1 => "昨天".to_string(),
        2..=6 => format!("{} 天前", diff),
        7..=29 => format!("{} 周前", diff / 7),
        30..=364 => format!("{} 个月前", diff / 30),
        _ => format!("{} 年前", diff / 365),
    }
}

fn days_ago_date(days: u32) -> String {
    let z = today_days() - days as i64 + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{:04}-{:02}-{:02}", y, m, d)
}

pub fn fmt_num(n: u64) -> String {
    if n >= 1_000_000 {
        format!("{:.1}M", n as f64 / 1_000_000.0)
    } else if n >= 1_000 {
        format!("{:.1}k", n as f64 / 1_000.0)
    } else {
        n.to_string()
    }
}

// ---------------- GitHub ----------------

pub fn gh_search(
    kw: &str,
    f: &Filters,
    token: &str,
    page: u32,
) -> Result<Vec<Repo>, String> {
    let mut q = kw.trim().to_string();
    if !f.lang.trim().is_empty() {
        q.push_str(&format!(" language:{}", f.lang.trim()));
    }
    if !f.topic.trim().is_empty() {
        q.push_str(&format!(" topic:{}", f.topic.trim()));
    }
    if f.min_stars > 0 {
        q.push_str(&format!(" stars:>={}", f.min_stars));
    }
    if f.days > 0 {
        q.push_str(&format!(" pushed:>{}", days_ago_date(f.days)));
    }
    if f.hide_archived {
        q.push_str(" archived:false");
    }
    if f.hide_fork {
        q.push_str(" fork:false");
    }
    let url = format!(
        "https://api.github.com/search/repositories?q={}&sort={}&order=desc&per_page={}&page={}",
        enc(&q),
        f.sort.github_value(),
        f.per_page,
        page
    );
    let mut h = vec![
        ("User-Agent".to_string(), "oss-radar-desktop".to_string()),
        (
            "Accept".to_string(),
            "application/vnd.github+json".to_string(),
        ),
    ];
    if !token.is_empty() {
        h.push(("Authorization".to_string(), format!("Bearer {}", token.trim())));
    }
    let (code, body) = http_get(&url, &h)?;
    let v: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
    if code != 200 {
        let msg = jstr(&v, "message");
        let tip = if code == 403 || code == 429 {
            if msg.to_lowercase().contains("rate limit") {
                "GitHub 调用额度已用尽：匿名每小时 60 次，填了令牌每小时 5000 次。"
            } else {
                "GitHub 拒绝了请求，检查令牌是否有效。"
            }
        } else if code == 401 {
            "GitHub 令牌无效或已过期。"
        } else {
            "GitHub 返回异常。"
        };
        return Err(format!("{}（HTTP {}）{}", tip, code, msg));
    }
    let items = v.get("items").and_then(|x| x.as_array()).cloned().unwrap_or_default();
    let mut out = Vec::new();
    for it in items {
        let full = jstr(&it, "full_name");
        if full.is_empty() {
            continue;
        }
        let (owner, name) = match full.split_once('/') {
            Some((a, b)) => (a.to_string(), b.to_string()),
            None => (String::new(), full.clone()),
        };
        let topics = it
            .get("topics")
            .and_then(|x| x.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|t| t.as_str().map(|s| s.to_string()))
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        out.push(Repo {
            platform: Platform::GitHub,
            owner,
            name,
            full_name: full,
            desc: jstr(&it, "description"),
            stars: jnum(&it, "stargazers_count"),
            forks: jnum(&it, "forks_count"),
            issues: jnum(&it, "open_issues_count"),
            lang: jstr(&it, "language"),
            pushed: day_only(&jstr(&it, "pushed_at")),
            created: day_only(&jstr(&it, "created_at")),
            url: jstr(&it, "html_url"),
            avatar: it
                .get("owner")
                .and_then(|o| o.get("avatar_url"))
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_string(),
            topics,
            archived: jbool(&it, "archived"),
            gvp: false,
            fork: jbool(&it, "fork"),
        });
    }
    Ok(out)
}

// ---------------- Gitee ----------------

pub fn gt_search(
    kw: &str,
    f: &Filters,
    token: &str,
    page: u32,
) -> Result<Vec<Repo>, String> {
    if token.trim().is_empty() {
        return Err("Gitee 搜索接口必须带令牌（匿名调用只会返回空结果），请先在设置里填写 Gitee 令牌。".to_string());
    }
    let sort = match f.sort {
        SortKey::Forks => "forks_count",
        _ => "stars_count",
    };
    let url = format!(
        "https://gitee.com/api/v5/search/repositories?q={}&sort={}&order=desc&page={}&per_page={}&access_token={}",
        enc(kw.trim()),
        sort,
        page,
        f.per_page,
        enc(token.trim())
    );
    let h = vec![("User-Agent".to_string(), "oss-radar-desktop".to_string())];
    let (code, body) = http_get(&url, &h)?;
    if code != 200 {
        let v: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
        let msg = jstr(&v, "message");
        let tip = if code == 401 {
            "Gitee 令牌无效或已过期。"
        } else if code == 403 {
            "Gitee 拒绝了请求，可能是额度或权限问题。"
        } else {
            "Gitee 返回异常。"
        };
        return Err(format!("{}（HTTP {}）{}", tip, code, msg));
    }
    let arr = serde_json::from_str::<Value>(&body)
        .ok()
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default();
    let mut out = Vec::new();
    for it in arr {
        let full = jstr(&it, "full_name");
        if full.is_empty() {
            continue;
        }
        let lang = jstr(&it, "language");
        let stars = jnum(&it, "stargazers_count");
        let pushed = day_only(&jstr(&it, "pushed_at"));
        // Gitee 搜索不支持限定符，条件在本地二次过滤
        if !f.lang.trim().is_empty() && lang.to_lowercase() != f.lang.trim().to_lowercase() {
            continue;
        }
        if stars < f.min_stars {
            continue;
        }
        if f.days > 0 && !pushed.is_empty() && pushed < days_ago_date(f.days) {
            continue;
        }
        let fork = jbool(&it, "fork") || jbool(&it, "outsourced");
        if f.hide_fork && fork {
            continue;
        }
        let (owner, name) = match full.split_once('/') {
            Some((a, b)) => (a.to_string(), b.to_string()),
            None => (String::new(), full.clone()),
        };
        out.push(Repo {
            platform: Platform::Gitee,
            owner,
            name,
            full_name: full,
            desc: jstr(&it, "description"),
            stars,
            forks: jnum(&it, "forks_count"),
            issues: jnum(&it, "open_issues_count"),
            lang,
            pushed,
            created: day_only(&jstr(&it, "created_at")),
            url: jstr(&it, "html_url"),
            avatar: it
                .get("owner")
                .and_then(|o| o.get("avatar_url"))
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_string(),
            topics: Vec::new(),
            archived: jbool(&it, "archived") || jbool(&it, "outsourced"),
            gvp: jbool(&it, "gvp"),
            fork,
        });
    }
    if f.sort == SortKey::Updated {
        out.sort_by(|a, b| b.pushed.cmp(&a.pushed));
    }
    Ok(out)
}

// ---------------- 详情 + README ----------------

pub fn fetch_preview(platform: Platform, full_name: &str, token: &str) -> Result<Preview, String> {
    match platform {
        Platform::GitHub => gh_preview(full_name, token),
        Platform::Gitee => gt_preview(full_name, token),
    }
}

fn gh_preview(full: &str, token: &str) -> Result<Preview, String> {
    let mut h = vec![
        ("User-Agent".to_string(), "oss-radar-desktop".to_string()),
        ("Accept".to_string(), "application/vnd.github+json".to_string()),
    ];
    if !token.is_empty() {
        h.push(("Authorization".to_string(), format!("Bearer {}", token.trim())));
    }
    let (code, body) = http_get(&format!("https://api.github.com/repos/{}", full), &h)?;
    if code == 404 {
        return Err("仓库不存在，或者它是私有库（需要令牌且有权限）。".to_string());
    }
    if code != 200 {
        return Err(format!("获取仓库详情失败（HTTP {code}）"));
    }
    let v: Value = serde_json::from_str(&body).map_err(|e| e.to_string())?;
    let mut p = Preview {
        platform: Platform::GitHub,
        full_name: jstr(&v, "full_name"),
        desc: jstr(&v, "description"),
        stars: jnum(&v, "stargazers_count"),
        forks: jnum(&v, "forks_count"),
        issues: jnum(&v, "open_issues_count"),
        watchers: jnum(&v, "subscribers_count"),
        lang: jstr(&v, "language"),
        pushed: day_only(&jstr(&v, "pushed_at")),
        created: day_only(&jstr(&v, "created_at")),
        url: jstr(&v, "html_url"),
        homepage: jstr(&v, "homepage"),
        license: v
            .get("license")
            .and_then(|l| l.get("spdx_id"))
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string(),
        branch: jstr(&v, "default_branch"),
        size: fmt_size(&v),
        readme: String::new(),
        readme_note: String::new(),
    };
    h.pop();
    h.push(("Accept".to_string(), "application/vnd.github.raw".to_string()));
    let (rc, rb) = http_get(&format!("https://api.github.com/repos/{}/readme", full), &h)?;
    if rc == 200 {
        p.readme = rb.chars().take(200_000).collect();
    } else if rc == 404 {
        p.readme_note = "这个仓库没有 README。".to_string();
    } else {
        p.readme_note = format!("README 拉取失败（HTTP {rc}）");
    }
    Ok(p)
}

fn gt_preview(full: &str, token: &str) -> Result<Preview, String> {
    let mut u = format!("https://gitee.com/api/v5/repos/{}", full);
    if !token.trim().is_empty() {
        u.push_str(&format!("?access_token={}", enc(token.trim())));
    }
    let h = vec![("User-Agent".to_string(), "oss-radar-desktop".to_string())];
    let (code, body) = http_get(&u, &h)?;
    if code == 404 {
        return Err("仓库不存在，或者它是私有库（Gitee 详情接口对私有库需要令牌）。".to_string());
    }
    if code != 200 {
        return Err(format!("获取仓库详情失败（HTTP {code}）"));
    }
    let v: Value = serde_json::from_str(&body).map_err(|e| e.to_string())?;
    let mut p = Preview {
        platform: Platform::Gitee,
        full_name: jstr(&v, "full_name"),
        desc: jstr(&v, "description"),
        stars: jnum(&v, "stargazers_count"),
        forks: jnum(&v, "forks_count"),
        issues: jnum(&v, "open_issues_count"),
        watchers: jnum(&v, "watchers_count"),
        lang: jstr(&v, "language"),
        pushed: day_only(&jstr(&v, "pushed_at")),
        created: day_only(&jstr(&v, "created_at")),
        url: jstr(&v, "html_url"),
        homepage: jstr(&v, "homepage"),
        license: jstr(&v, "license"),
        branch: jstr(&v, "default_branch"),
        size: fmt_size(&v),
        readme: String::new(),
        readme_note: String::new(),
    };
    let mut ru = format!("https://gitee.com/api/v5/repos/{}/readme", full);
    if !token.trim().is_empty() {
        ru.push_str(&format!("?access_token={}", enc(token.trim())));
    }
    let (rc, rb) = http_get(&ru, &h)?;
    if rc == 200 {
        let rv: Value = serde_json::from_str(&rb).unwrap_or(Value::Null);
        let content = jstr(&rv, "content");
        match B64.decode(content.split_whitespace().collect::<String>()) {
            Ok(bytes) => {
                p.readme = String::from_utf8_lossy(&bytes).chars().take(200_000).collect();
            }
            Err(_) => p.readme_note = "README 解码失败。".to_string(),
        }
    } else if rc == 404 {
        p.readme_note = "这个仓库没有 README。".to_string();
    } else {
        p.readme_note = format!("README 拉取失败（HTTP {rc}）");
    }
    Ok(p)
}

// ---------------- 令牌校验 ----------------

pub fn verify_token(platform: Platform, token: &str) -> Result<String, String> {
    if token.trim().is_empty() {
        return Err("✗ 还没填写".to_string());
    }
    match platform {
        Platform::GitHub => {
            let h = vec![
                ("User-Agent".to_string(), "oss-radar-desktop".to_string()),
                ("Accept".to_string(), "application/vnd.github+json".to_string()),
                (
                    "Authorization".to_string(),
                    format!("Bearer {}", token.trim()),
                ),
            ];
            let (code, body) = http_get("https://api.github.com/user", &h)?;
            if code != 200 {
                return Err(format!("✗ 无效（HTTP {code}）"));
            }
            let v: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
            let login = jstr(&v, "login");
            let (rc, rbody) = http_get("https://api.github.com/rate_limit", &h)?;
            let remaining = if rc == 200 {
                serde_json::from_str::<Value>(&rbody)
                    .ok()
                    .and_then(|x| {
                        x.pointer("/resources/core/remaining")
                            .and_then(|n| n.as_u64())
                    })
                    .unwrap_or(0)
            } else {
                0
            };
            Ok(format!("✓ {} · 额度剩余 {}/5000", login, remaining))
        }
        Platform::Gitee => {
            let (code, body) = http_get(
                &format!(
                    "https://gitee.com/api/v5/user?access_token={}",
                    enc(token.trim())
                ),
                &[("User-Agent".to_string(), "oss-radar-desktop".to_string())],
            )?;
            if code != 200 {
                return Err(format!("✗ 无效（HTTP {code}）"));
            }
            let v: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
            Ok(format!("✓ {} · 令牌可用", jstr(&v, "login")))
        }
    }
}