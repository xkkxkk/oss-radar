use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{io::Read, time::Duration};
use url::Url;
use crate::store::{Store, Tokens};

pub const INSTALLER_URL: &str = "https://go.microsoft.com/fwlink/p/?LinkId=2124703";
pub const APP_URL: &str = "https://oss.localhost/index.html";
#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Platform { Github, Gitee }
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Message { pub id: u64, pub command: String, pub args: Value }
#[derive(Serialize)]
pub struct Envelope { id: u64, ok: bool, value: Value, error: Option<String> }
impl Envelope {
    pub fn success(id: u64, value: Value) -> Self { Self { id, ok:true, value, error:None } }
    pub fn failure(id: u64, error: String) -> Self { Self { id, ok:false, value:Value::Null, error:Some(error) } }
}
pub fn parse_message(raw: &str) -> Result<Message, String> {
    if raw.len() > 32768 { return Err("请求过大".into()); }
    let m: Message = serde_json::from_str(raw).map_err(|_| "无效请求".to_string())?;
    if m.id > 9_007_199_254_740_991 || !m.args.is_object() || !matches!(m.command.as_str(), "bootstrap"|"request"|"save_tokens"|"verify_token"|"save_prefs"|"library_get"|"library_save"|"installed_apps"|"discovery_start"|"discovery_cancel"|"link_save"|"link_remove"|"updates_check"|"notification_read"|"notifications_apply"|"settings_patch"|"downloads_directory"|"downloads_preview"|"downloads_start"|"downloads_cancel"|"background_set"|"open_external"|"open_browser") { return Err("不允许的请求".into()); }
    if m.command=="discovery_start" && (m.args.as_object().map_or(true,|a|a.len()!=1) || !m.args["allowNameSearch"].is_boolean()) { return Err("必须明确选择是否允许名称联网匹配".into()); }
    if m.command=="discovery_cancel" && (m.args.as_object().map_or(true,|a|a.len()!=1) || m.args["jobId"].as_str().map_or(true,|s|s.is_empty()||s.len()>100||!s.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'-'))) { return Err("无效发现任务".into()); }
    Ok(m)
}
pub fn response_script(r: &Envelope) -> Result<String,String> {
    serde_json::to_string(r).map(|s| format!("window.__ossResolve({s});")).map_err(|_| "响应序列化失败".into())
}
pub fn is_app_url(s: &str) -> bool {
    let Ok(u) = Url::parse(s) else { return false; };
    u.scheme()=="https" && u.host_str()==Some("oss.localhost") && u.path()=="/index.html" && u.query().is_none() && u.username().is_empty() && u.password().is_none() && u.port().is_none()
}
pub fn safe_external_url(s: &str) -> Result<Url,String> {
    let u = Url::parse(s).map_err(|_| "无效链接".to_string())?;
    if s.chars().any(char::is_control) || s.len()>8192 || !matches!(u.scheme(),"http"|"https") || u.host_str().is_none() || u.host_str()==Some("oss.localhost") || !u.username().is_empty() || u.password().is_some() { return Err("仅允许外部 HTTP/HTTPS 链接".into()); }
    Ok(u)
}
pub fn api_url(p: Platform, path: &str) -> Result<Url,String> {
    if path.len()>8192 || path.contains(['\\','#']) || path.chars().any(char::is_control) { return Err("请求地址不合法".into()); }
    let route = path.split('?').next().unwrap_or("");
    let seg: Vec<_> = route.split('/').collect();
    let name = |s: &str| !s.is_empty() && s!="." && s!=".." && s.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b));
    let repo = (seg.len()==4 || (seg.len()==5 && matches!(seg[4],"readme"|"releases"))) && seg[0].is_empty() && seg[1]=="repos" && name(seg[2]) && name(seg[3]);
    let search = matches!((p,route),(Platform::Github,"/search/repositories")|(Platform::Gitee,"/search/repos"));
    if !search && !repo { return Err("API 路径不在允许列表".into()); }
    let base = match p { Platform::Github=>"https://api.github.com", Platform::Gitee=>"https://gitee.com/api/v5" };
    let u = Url::parse(&format!("{base}{path}")).map_err(|_| "无效 API 路径".to_string())?;
    let releases = repo && seg.len()==5 && seg[4]=="releases";
    let readme = repo && seg.len()==5 && seg[4]=="readme";
    let mut seen = std::collections::HashSet::new();
    for (k,v) in u.query_pairs() {
        let allowed = if releases {
            let number = if !v.is_empty() && v.bytes().all(|b|b.is_ascii_digit()) { v.parse::<u32>().ok() } else { None };
            match k.as_ref() {
                "page" => number.map_or(false, |n|n>0),
                "per_page" => number.map_or(false, |n|(1..=100).contains(&n)),
                _ => false,
            }
        } else if readme { k=="ref" }
        else if repo { false }
        else if matches!(p,Platform::Gitee) { matches!(k.as_ref(),"q"|"from"|"size"|"sort_by_f") }
        else { matches!(k.as_ref(),"q"|"page"|"per_page"|"sort"|"order") };
        if !allowed || !seen.insert(k.to_string()) || v.chars().any(char::is_control) { return Err("不允许的 API 参数".into()); }
    }
    Ok(u)
}
pub fn validate_prefs(v: &Value) -> Result<(),String> {
    fn clean(v: &Value) -> bool { match v {
        Value::Object(m)=> m.iter().all(|(k,v)| { let k=k.to_lowercase(); !k.contains("token") && !k.contains("authorization") && !matches!(k.as_str(),"github"|"gitee"|"password"|"secret") && clean(v) }),
        Value::Array(a)=>a.iter().all(clean), _=>true
    }}
    if !v.is_object() || v.to_string().len()>16384 || !clean(v) { Err("偏好设置含不允许的字段或过大".into()) } else { Ok(()) }
}
fn text<'a>(v: &'a Value, key: &str) -> Result<&'a str,String> { v.get(key).and_then(Value::as_str).ok_or_else(|| format!("缺少参数 {key}")) }
fn platform(v: &Value) -> Result<Platform,String> { serde_json::from_value(v.get("platform").cloned().unwrap_or(Value::Null)).map_err(|_| "平台不合法".into()) }
fn valid_token(s: &str) -> bool { s.len()<=4096 && !s.chars().any(char::is_control) }
pub(crate) fn request(mut url: Url, p: Platform, token: &str, accept: &str) -> Result<Value,String> {
    if !matches!(accept,"application/json"|"application/vnd.github+json"|"application/vnd.github.html+json") { return Err("不允许的响应类型".into()); }
    let agent = ureq::AgentBuilder::new().redirects(0).timeout(Duration::from_secs(25)).build();
    if matches!(p,Platform::Gitee) && !token.is_empty() { url.query_pairs_mut().append_pair("access_token", token); }
    let mut req = agent.get(url.as_str()).set("User-Agent","oss-radar-desktop").set("Accept",accept);
    if matches!(p,Platform::Github) && !token.is_empty() { req=req.set("Authorization",&format!("Bearer {token}")); }
    let res = match req.call() { Ok(r)=>r, Err(ureq::Error::Status(_,r))=>r, Err(_)=>return Err("连接失败或超时，请检查网络".into()) };
    let status=res.status();
    let headers=json!({"x-ratelimit-reset":res.header("x-ratelimit-reset"),"x-ratelimit-limit":res.header("x-ratelimit-limit")});
    let mut bytes=Vec::new();
    res.into_reader().take(8*1024*1024+1).read_to_end(&mut bytes).map_err(|_| "读取响应失败".to_string())?;
    if bytes.len()>8*1024*1024 { return Err("响应超过 8 MB 限制".into()); }
    let body=String::from_utf8(bytes).map_err(|_| "响应不是 UTF-8".to_string())?;
    Ok(json!({"status":status,"headers":headers,"body":body}))
}
/// 存储操作由宿主串行执行；网络使用事先获取的 token 快照。
pub fn execute(store: &Store, m: &Message) -> Result<Value,String> {
    match m.command.as_str() {
        "bootstrap"=>serde_json::to_value(store.bootstrap()?).map_err(|_| "读取设置失败".into()),
        "save_prefs"=>{ let prefs=m.args.get("prefs").ok_or("缺少 prefs")?; validate_prefs(prefs)?; store.save_prefs(prefs)?; Ok(Value::Null) },
        "library_get"=>store.load_library(),
        "installed_apps"=>crate::library::installed_apps(),
        "link_save"=>crate::library::link_save(store,&m.args,&crate::library::installed_apps()?),
        "link_remove"|"notification_read"|"background_set"=>crate::library::command(store,m),
        "notifications_apply"=>{
            let args=m.args.as_object().ok_or("消息操作格式异常")?;
            if args.len()!=2{return Err("消息操作只接受 ids 和 action".into());}
            let ids=args.get("ids").and_then(Value::as_array).ok_or("消息 ID 必须是列表")?;
            if ids.len()>10_000{return Err("单次最多操作 10000 条消息".into());}
            let mut clean=Vec::with_capacity(ids.len());
            for id in ids{let id=id.as_str().ok_or("消息 ID 格式异常")?;if id.len()>1024||id.chars().any(char::is_control){return Err("消息 ID 格式异常".into());}clean.push(id.to_string());}
            let action=args.get("action").and_then(Value::as_str).ok_or("缺少消息操作")?;
            let mut library=store.load_library()?;crate::notifications::apply(&mut library,&clean,action)?;store.save_library(&library)?;Ok(library)
        },
        "settings_patch"=>{
            let args=m.args.as_object().ok_or("设置补丁格式异常")?;
            if args.len()!=1{return Err("设置只接受 patch".into());}
            let patch=args.get("patch").ok_or("缺少设置补丁")?;
            let mut library=store.load_library()?;crate::settings::apply_patch(&mut library,patch)?;store.save_library(&library)?;Ok(library)
        },
        "library_save"=>{if m.args.as_object().map_or(true,|a|a.len()!=1){return Err("收藏保存只接受 favorites".into());}let favorites=m.args.get("favorites").ok_or("缺少收藏")?;store.save_favorites(favorites)?;Ok(Value::Null)},
        "save_tokens"=>{
            let mut t=store.load_tokens()?;
            for (key,target) in [("github",&mut t.github),("gitee",&mut t.gitee)] {
                if let Some(value)=m.args.get(key) { let s=value.as_str().ok_or("令牌格式错误")?.trim(); if !valid_token(s) { return Err("令牌格式错误".into()); } *target=s.to_string(); }
            }
            store.save_tokens(&t)?; Ok(json!({"github":!t.github.is_empty(),"gitee":!t.gitee.is_empty()}))
        },
        _=>Err("非存储请求".into())
    }
}
pub fn network(tokens: Tokens, m: &Message) -> Result<Value,String> {
    let p=platform(&m.args)?;
    if m.command=="verify_token" {
        let t=text(&m.args,"token")?; if t.is_empty() || !valid_token(t) { return Err("请输入有效格式的令牌".into()); }
        let u=Url::parse(match p {Platform::Github=>"https://api.github.com/user",Platform::Gitee=>"https://gitee.com/api/v5/user"}).unwrap();
        return request(u,p,t,"application/json");
    }
    let url=api_url(p,text(&m.args,"path")?)?;
    let t=match p { Platform::Github=>tokens.github,Platform::Gitee=>tokens.gitee };
    let accept=m.args.get("accept").and_then(Value::as_str).unwrap_or("application/json");
    request(url,p,&t,accept)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gitee_search_uses_current_route_and_parameters() {
        let url=api_url(Platform::Gitee,"/search/repos?q=HuLa&from=100&size=100&sort_by_f=count.star%3Adesc").unwrap();
        assert_eq!(url.path(),"/api/v5/search/repos");
    }

    #[test]
    fn gitee_search_rejects_legacy_pagination_parameters() {
        assert!(api_url(Platform::Gitee,"/search/repos?q=HuLa&page=1&per_page=100").is_err());
    }

    #[test]
    fn github_search_route_is_unchanged() {
        assert!(api_url(Platform::Github,"/search/repositories?q=rust&page=1&per_page=30").is_ok());
    }
}
