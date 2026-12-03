//! Device-local inventory and explicitly confirmed release subscriptions.
use crate::{bridge::{self, Message, Platform},store::{Store,Tokens}};
use serde_json::{json,Value};
use std::time::{SystemTime,UNIX_EPOCH};
pub fn now()->u64{SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs()}
pub fn repo_parts(repo:&Value)->Result<(&str,&str),String>{
    let pf=repo.get("platform").and_then(Value::as_str).ok_or("缺少平台")?;
    let full=repo.get("full").or_else(||repo.get("full_name")).and_then(Value::as_str).ok_or("缺少仓库名")?;
    let parts:Vec<_>=full.split('/').collect();
    if !matches!(pf,"github"|"gitee")||full.len()>250||parts.len()!=2||parts.iter().any(|p|p.is_empty()||*p=="."||*p==".."||!p.bytes().all(|c|c.is_ascii_alphanumeric()||b"._-".contains(&c))){return Err("无效仓库".into());}
    Ok((pf,full))
}
#[cfg(windows)]
pub fn installed_apps()->Result<Value,String>{
    use std::{process::{Command,Stdio},os::windows::process::CommandExt,io::Read,time::{Instant,Duration}};
    // Fixed, bundled read-only script: registry values never become commands.
    let exe=std::path::PathBuf::from(std::env::var_os("SystemRoot").ok_or("缺少系统目录")?).join("System32/WindowsPowerShell/v1.0/powershell.exe");
    let mut child=Command::new(exe).args(["-NoProfile","-NonInteractive","-Command",include_str!("installed_apps.ps1")]).creation_flags(0x08000000).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|e|format!("无法扫描应用：{e}"))?;
    let stdout=child.stdout.take().ok_or("无法读取扫描输出")?;
    let stderr=child.stderr.take().ok_or("无法读取扫描错误")?;
    let out=std::thread::spawn(move||{let mut b=Vec::new();stdout.take(8*1024*1024+1).read_to_end(&mut b).map(|_|b)});
    let err=std::thread::spawn(move||{let mut b=Vec::new();stderr.take(65537).read_to_end(&mut b).map(|_|b)});
    let start=Instant::now();let status=loop{
        if let Some(s)=child.try_wait().map_err(|e|e.to_string())?{break s;}
        if start.elapsed()>Duration::from_secs(20){let _=child.kill();let _=child.wait();return Err("扫描应用超时，请重试".into());}
        std::thread::sleep(Duration::from_millis(40));
    };
    let bytes=out.join().map_err(|_|"扫描输出线程失败")?.map_err(|e|e.to_string())?;
    let _=err.join();
    if !status.success()||bytes.len()>8*1024*1024{return Err("无法读取安装登记，请检查权限后重试".into());}
    let text=std::str::from_utf8(&bytes).map_err(|_|"扫描输出编码异常")?.trim_start_matches('\u{feff}');
    let apps:Value=serde_json::from_str(text).map_err(|_|"扫描结果格式异常")?;
    if !apps.is_array(){return Err("扫描结果不是应用列表".into());}
    Ok(apps)
}
#[cfg(not(windows))]
pub fn installed_apps()->Result<Value,String>{Err("本地应用扫描仅支持 Windows 桌面版".into())}

pub fn link_save(store:&Store,args:&Value,apps:&Value)->Result<Value,String>{
    let app_id=args.get("appId").and_then(Value::as_str).ok_or("缺少应用")?;
    let app=apps.as_array().ok_or("安装列表异常")?.iter().find(|a|a["id"].as_str()==Some(app_id)).ok_or("应用未安装或已卸载，请重新扫描")?;
    let repo=args.get("repo").ok_or("缺少仓库")?;let (platform,full)=repo_parts(repo)?;
    let version=args.get("installedVersion").and_then(Value::as_str).ok_or("缺少当前版本")?.trim();
    if version.is_empty()||version.len()>100||version.chars().any(char::is_control){return Err("请确认已安装版本（最多100字）".into());}
    let mut library=store.load_library()?;
    let links=library["links"].as_array_mut().ok_or("关联数据异常")?;
    let existing=links.iter().position(|l|l["appId"].as_str()==Some(app_id));
    if existing.is_none()&&links.len()>=20{return Err("当前最多关联20个应用".into());}
    let revision=format!("{:016x}{:016x}",now(),rand::random::<u64>());
    let link=json!({"appId":app_id,"name":app["name"],"repo":{"platform":platform,"full":full},"installedVersion":version,"revision":revision,"confirmedAt":now(),"seenTags":[],"lastError":null});
    if let Some(index)=existing{links[index]=link;}else{links.push(link);}
    // Reconfirming a version clears old notices for this app; unrelated apps remain intact.
    library["notifications"].as_array_mut().ok_or("通知数据异常")?.retain(|n|n["appId"].as_str()!=Some(app_id));
    store.save_library(&library)?;Ok(library)
}
pub fn command(store:&Store,m:&Message)->Result<Value,String>{
    let mut library=store.load_library()?;
    match m.command.as_str(){
        "link_remove"=>{let id=m.args["appId"].as_str().ok_or("缺少应用")?;library["links"].as_array_mut().ok_or("关联数据异常")?.retain(|l|l["appId"].as_str()!=Some(id));library["notifications"].as_array_mut().ok_or("通知数据异常")?.retain(|n|n["appId"].as_str()!=Some(id));},
        "notification_read"=>{let id=m.args["id"].as_str().ok_or("缺少通知")?;for n in library["notifications"].as_array_mut().ok_or("通知数据异常")?{if n["id"].as_str()==Some(id){n["read"]=json!(true);}}},
        "background_set"=>{let enabled=m.args["enabled"].as_bool().ok_or("缺少后台设置")?;if enabled{return Err("必须由桌面托盘确认后台服务可用".into());}library["backgroundEnabled"]=json!(false);},
        _=>return Err("不支持的更新中心请求".into())
    }
    store.save_library(&library)?;Ok(library)
}
fn numeric_version(s:&str)->Option<Vec<u64>>{
    let s=s.trim().strip_prefix('v').unwrap_or(s.trim());
    let mut v:Vec<u64>=s.split('.').map(|x|if x.is_empty()||!x.bytes().all(|c|c.is_ascii_digit()){None}else{x.parse().ok()}).collect::<Option<_>>()?;
    if v.len()<2||v.len()>4{return None;}
    v.resize(4,0);Some(v)
}
pub fn release_kind(installed:&str,tag:&str)->Option<&'static str>{
    if installed.trim().trim_start_matches('v')==tag.trim().trim_start_matches('v'){return None;}
    match(numeric_version(installed),numeric_version(tag)){
        (Some(a),Some(b))=>if b>a{Some("upgrade")}else{None},
        _=>Some("review")
    }
}
/// Network runs off the UI thread, using a token snapshot. No mutation until merge.
pub fn check_releases(snapshot:&Value,tokens:Tokens)->Vec<Value>{
    let mut results=Vec::new();
    if let Some(links)=snapshot["links"].as_array(){for link in links.iter().take(20){
        let checked=(||->Result<Value,String>{
            let (pf,full)=repo_parts(&link["repo"])?;
            let platform=if pf=="github"{Platform::Github}else{Platform::Gitee};
            let url=bridge::api_url(platform,&format!("/repos/{full}/releases?per_page=20&page=1"))?;
            let token=if pf=="github"{&tokens.github}else{&tokens.gitee};
            let response=bridge::request(url,platform,token,"application/json")?;
            let status=response["status"].as_u64().unwrap_or(0);
            if status!=200{return Err(format!("发行版检查失败（HTTP {status}），未判断为无更新"));}
            let releases:Value=serde_json::from_str(response["body"].as_str().ok_or("响应为空")?).map_err(|_|"发行版响应格式异常")?;
            let mut releases:Vec<_>=releases.as_array().ok_or("发行版列表格式异常")?.iter().filter(|r|r["draft"]!=true&&r["prerelease"]!=true&&r["tag_name"].as_str().is_some()).collect();
            releases.sort_by(|a,b|b["published_at"].as_str().unwrap_or("").cmp(a["published_at"].as_str().unwrap_or("")));
            Ok(releases.first().map(|r|json!({"releaseId":r["id"],"tag":r["tag_name"],"publishedAt":r["published_at"]})).unwrap_or(Value::Null))
        })();
        results.push(match checked{Ok(release)=>json!({"link":link,"release":release,"checkedAt":now()}),Err(error)=>json!({"link":link,"error":error,"checkedAt":now()})});
    }}results
}
pub fn merge_results(store:&Store,results:&[Value])->Result<Value,String>{
    let mut library=store.load_library()?;
    let mut notices=Vec::new();
    for result in results{
        let original=&result["link"];
        let links=library["links"].as_array_mut().ok_or("关联数据异常")?;
        let Some(link)=links.iter_mut().find(|l|l["appId"]==original["appId"]&&l["repo"]==original["repo"]&&l["installedVersion"]==original["installedVersion"]&&match original.get("revision").and_then(Value::as_str){Some(revision)=>l["revision"].as_str()==Some(revision),None=>l["confirmedAt"]==original["confirmedAt"]})else{continue;};
        link["lastCheckedAt"]=result["checkedAt"].clone();link["lastError"]=result.get("error").cloned().unwrap_or(Value::Null);
        if result.get("error").is_some(){continue;}
        let release=&result["release"];link["latestRelease"]=release.clone();
        let Some(tag)=release["tag"].as_str().filter(|t|t.len()<=200)else{continue;};
        let Some(kind)=release_kind(link["installedVersion"].as_str().unwrap_or(""),tag)else{continue;};
        if !link["seenTags"].is_array(){link["seenTags"]=json!([]);}
        let seen=link["seenTags"].as_array_mut().unwrap();
        if seen.iter().any(|v|v.as_str()==Some(tag)){continue;}
        seen.push(json!(tag));
        notices.push(json!({"id":format!("{}:{}:{}",link["appId"].as_str().unwrap_or(""),link.get("revision").and_then(Value::as_str).unwrap_or_else(||link["confirmedAt"].as_str().unwrap_or("legacy")),tag),"appId":link["appId"],"name":link["name"],"repo":link["repo"],"installedVersion":link["installedVersion"],"releaseTag":tag,"releaseId":release["releaseId"],"tag":tag,"kind":kind,"createdAt":now(),"read":false}));
    }
    let notifications=library["notifications"].as_array_mut().ok_or("通知数据异常")?;
    if notifications.len().saturating_add(notices.len())>10_000{return Err("消息已达到 10000 条上限，请先删除旧消息后再检查".into());}
    for notice in notices{notifications.insert(0,notice);}
    store.save_library(&library)?;Ok(library)
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn compares_only_unambiguous_numeric_versions(){assert_eq!(release_kind("1.2","v1.3.0"),Some("upgrade"));assert_eq!(release_kind("v2.0.0","1.9.8"),None);assert_eq!(release_kind("1.2.0","v1.2"),None);assert_eq!(release_kind("nightly-7","nightly-8"),Some("review"));assert_eq!(release_kind("v1.0.0","v1.0.0"),None);}
    #[test]fn validates_repository_identifiers(){assert!(repo_parts(&json!({"platform":"github","full":"owner/repo"})).is_ok());assert!(repo_parts(&json!({"platform":"github","full":"../repo"})).is_err());}
}
