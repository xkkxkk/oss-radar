use std::net::IpAddr;
use url::Url;

#[derive(Clone)]
pub struct DownloadPolicy { hosts: &'static [&'static str] }
impl DownloadPolicy {
    pub fn github() -> Self { Self { hosts: &["github.com", "objects.githubusercontent.com", "github-releases.githubusercontent.com", "release-assets.githubusercontent.com"] } }
    pub fn gitee() -> Self { Self { hosts: &["gitee.com"] } }
}

pub fn safe_filename(name: &str) -> Result<&str, String> {
    if name.chars().any(|c| c.is_control() || r#"<>:"|?*"#.contains(c)) || name.is_empty() || name.len() > 255 || name.contains(['/', '\0', '\\']) || name == "." || name == ".." || name.ends_with(['.', ' ']) {
        return Err("附件文件名不安全".into());
    }
    let base = name.split('.').next().unwrap_or("").trim_end_matches(['.', ' ']).to_ascii_uppercase();
    if matches!(base.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "COM1" | "COM2" | "COM3" | "COM4" | "COM5" | "COM6" | "COM7" | "COM8" | "COM9" | "LPT1" | "LPT2" | "LPT3" | "LPT4" | "LPT5" | "LPT6" | "LPT7" | "LPT8" | "LPT9") {
        return Err("附件文件名是 Windows 保留名称".into());
    }
    Ok(name)
}

fn private_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v) => v.is_private() || v.is_loopback() || v.is_link_local() || v.is_unspecified() || v.is_broadcast() || v.is_multicast(),
        IpAddr::V6(v) => v.is_loopback() || v.is_unspecified() || v.is_multicast() || v.is_unique_local() || v.is_unicast_link_local(),
    }
}

/// Must be called on the original URL and every redirect target.
pub fn validate_download_url(value: &str, policy: &DownloadPolicy) -> Result<Url, String> {
    if value.len() > 8192 || value.chars().any(char::is_control) { return Err("下载地址不合法".into()); }
    let url = Url::parse(value).map_err(|_| "下载地址不合法".to_string())?;
    if url.scheme() != "https" || !url.username().is_empty() || url.password().is_some() || url.port().is_some() {
        return Err("下载仅允许无凭据的 HTTPS 地址".into());
    }
    let host = url.host_str().ok_or("下载地址缺少主机")?.trim_end_matches('.').to_ascii_lowercase();
    if host.parse::<IpAddr>().map(private_ip).unwrap_or(false) || !policy.hosts.iter().any(|allowed| host == *allowed) {
        return Err("下载主机不在平台发行资源允许列表".into());
    }
    Ok(url)
}

use serde_json::{json, Value};
use std::{collections::HashMap, path::{Path,PathBuf}, sync::{Arc,Mutex,atomic::{AtomicBool,Ordering}}, io::{Read,Write}, time::{Duration,Instant}};
use sha2::{Digest,Sha256};
pub const MAX_SIZE:u64=4*1024*1024*1024;
fn nonce()->String { use rand::RngCore; let mut b=[0u8;16];rand::thread_rng().fill_bytes(&mut b);b.iter().map(|x|format!("{x:02x}")).collect() }
pub fn native_arch()->String {
    // PROCESSOR_ARCHITEW6432 reports native architecture under WOW64.
    let a=std::env::var("PROCESSOR_ARCHITEW6432").or_else(|_|std::env::var("PROCESSOR_ARCHITECTURE")).unwrap_or_default().to_ascii_lowercase();
    match a.as_str(){"amd64"=>"x64","arm64"=>"arm64","x86"=>"x86",_=>"unknown"}.into()
}
pub fn validate_directory(path:&Path)->Result<(),String>{
    if !path.is_absolute(){return Err("请选择绝对目录".into());}
    for ancestor in path.ancestors(){let m=std::fs::symlink_metadata(ancestor).map_err(|_|"保存目录不可访问")?;
        if m.file_type().is_symlink(){return Err("保存目录不能经过符号链接".into());}
        #[cfg(windows)] {use std::os::windows::fs::MetadataExt;if m.file_attributes()&0x400!=0{return Err("保存目录不能经过重解析点".into());}}
    }
    if !path.is_dir(){return Err("保存路径不是目录".into());}Ok(())
}
/// Resolve the saved version, never silently substitute the newest release.
pub fn preview(library:&Value,tokens:&crate::store::Tokens,ids:&Value,directory:&Path)->Result<Value,String>{
    validate_directory(directory)?;
    let ids=ids.as_array().ok_or("消息 ID 必须为列表")?;if ids.is_empty()||ids.len()>20{return Err("每次选择 1–20 条消息".into());}
    let arch=native_arch();let mut items=vec![];let mut errors=vec![];
    for id in ids {let result=(||->Result<Value,String>{
        let id=id.as_str().ok_or("消息 ID 无效")?;
        let n=library["notifications"].as_array().and_then(|a|a.iter().find(|n|n["id"]==id)).ok_or("消息已删除")?;
        let link=library["links"].as_array().and_then(|a|a.iter().find(|l|l["appId"]==n["appId"]&&l["repo"]==n["repo"])).ok_or("消息对应关联已解除")?;
        let (pf,full)=crate::library::repo_parts(&link["repo"])?;
        let p=if pf=="github"{crate::bridge::Platform::Github}else{crate::bridge::Platform::Gitee};
        let token=if pf=="github"{&tokens.github}else{&tokens.gitee};
        let tag=n["releaseTag"].as_str().or_else(||n["tag"].as_str()).ok_or("消息没有发行标签")?;
        let mut url=crate::bridge::api_url(p,&format!("/repos/{full}/releases"))?;
        {let mut seg=url.path_segments_mut().map_err(|_|"发行路径异常")?;if let Some(rid)=n["releaseId"].as_u64(){seg.push(&rid.to_string());}else if let Some(rid)=n["releaseId"].as_str().filter(|s|!s.is_empty()&&s.bytes().all(|b|b.is_ascii_digit())){seg.push(rid);}else{seg.push("tags").push(tag);}}
        let res=crate::bridge::request(url,p,token,"application/json")?;
        match res["status"].as_u64(){Some(200)=>{},Some(404)=>return Err("此发行版已删除或不可访问".into()),Some(403|429)=>return Err("平台限流或无访问权限".into()),_=>return Err("平台不支持此发行信息或请求失败".into())}
        let raw:Value=serde_json::from_str(res["body"].as_str().unwrap_or("")).map_err(|_|"发行响应无效")?;
        let normalized=crate::releases::normalize(pf,&raw)?;
        if normalized["tag"]!=tag{return Err("发行标签已变化，请重新检查消息".into());}
        let policy=if pf=="github"{DownloadPolicy::github()}else{DownloadPolicy::gitee()};
        let mut assets=crate::releases::rank_assets(normalized["assets"].as_array().ok_or("附件格式异常")?,"windows",&arch);
        for a in &mut assets{let valid=safe_filename(a["name"].as_str().unwrap_or("")).is_ok()&&validate_download_url(a["downloadUrl"].as_str().unwrap_or(""),&policy).is_ok()&&a["size"].as_u64().map_or(true,|s|s<=MAX_SIZE);a["downloadable"]=json!(valid&&(a["compatible"]==true||a["needsConfirmation"]==true));}
        if assets.is_empty(){return Err("此发行版没有受支持的附件".into());}
        Ok(json!({"notificationId":id,"name":n["name"],"version":tag,"repo":link["repo"],"revision":link["revision"],"appId":link["appId"],"assets":assets}))
    })();match result{Ok(v)=>items.push(v),Err(e)=>errors.push(json!({"notificationId":id,"error":e}))}}
    Ok(json!({"previewId":nonce(),"items":items,"errors":errors,"target":{"os":"windows","arch":arch},"directory":directory.to_string_lossy()}))
}
struct Cached{value:Value,directory:PathBuf,created:Instant}
#[derive(Clone)]
struct Job{id:String,notification:String,asset:Value,policy:DownloadPolicy,directory:PathBuf,cancel:Arc<AtomicBool>}
pub struct DownloadManager{previews:HashMap<String,Cached>,jobs:HashMap<String,Arc<AtomicBool>>,sender:std::sync::mpsc::Sender<Job>}
impl DownloadManager{
    pub fn new(emit:Arc<dyn Fn(Value)+Send+Sync>)->Self{
        let(tx,rx)=std::sync::mpsc::channel::<Job>();let rx=Arc::new(Mutex::new(rx));
        for _ in 0..2{let rx=rx.clone();let emit=emit.clone();std::thread::spawn(move||loop{let job=match rx.lock().unwrap().recv(){Ok(j)=>j,Err(_)=>break};let result=download(&job,|received|emit(json!({"jobId":job.id,"notificationId":job.notification,"state":"downloading","received":received,"total":job.asset["size"]})));let state=if job.cancel.load(Ordering::SeqCst){"cancelled"}else if result.is_ok(){"completed"}else{"failed"};emit(json!({"jobId":job.id,"notificationId":job.notification,"state":state,"error":result.err()}));});}
        Self{previews:HashMap::new(),jobs:HashMap::new(),sender:tx}
    }
    pub fn cache(&mut self,value:Value,directory:PathBuf){self.previews.retain(|_,v|v.created.elapsed()<Duration::from_secs(600));if self.previews.len()>=20{self.previews.clear();}self.previews.insert(value["previewId"].as_str().unwrap().into(),Cached{value,directory,created:Instant::now()});}
    pub fn cancel(&self,id:&str)->Result<(),String>{self.jobs.get(id).ok_or("任务不存在")?.store(true,Ordering::SeqCst);Ok(())}
    pub fn start(&mut self,id:&str,selections:&Value,library:&Value)->Result<Value,String>{
        let c=self.previews.get(id).ok_or("请重新获取下载预览")?;if c.created.elapsed()>Duration::from_secs(600){return Err("预览已过期，请刷新".into());}
        validate_directory(&c.directory)?;
        let selected=selections.as_array().ok_or("附件选择格式错误")?;if selected.is_empty()||selected.len()>20||self.jobs.len()+selected.len()>1000{return Err("任务数量超限，请重启客户端".into());}
        let mut jobs=vec![];let mut seen=std::collections::HashSet::new();
        for s in selected{if s.as_object().map_or(true,|m|m.len()!=2){return Err("只接受消息和附件 ID".into());}let nid=s["notificationId"].as_str().ok_or("消息 ID 无效")?;if !seen.insert(nid){return Err("消息重复选择".into());}
            let item=c.value["items"].as_array().unwrap().iter().find(|i|i["notificationId"]==nid).ok_or("附件不在预览中")?;
            if !library["notifications"].as_array().map_or(false,|a|a.iter().any(|n|n["id"]==nid))||!library["links"].as_array().map_or(false,|a|a.iter().any(|l|l["appId"]==item["appId"]&&l["repo"]==item["repo"]&&l["revision"]==item["revision"])){return Err("消息或关联已变化，请刷新预览".into());}
            let a=item["assets"].as_array().unwrap().iter().find(|a|a["id"]==s["assetId"]&&a["downloadable"]==true).ok_or("附件不允许下载")?;
            let name=safe_filename(a["name"].as_str().ok_or("附件名称无效")?)?;if c.directory.join(name).symlink_metadata().is_ok(){return Err("目标文件已存在，请选择其他目录".into());}
            jobs.push(Job{id:nonce(),notification:nid.into(),asset:a.clone(),policy:if item["repo"]["platform"]=="github"{DownloadPolicy::github()}else{DownloadPolicy::gitee()},directory:c.directory.clone(),cancel:Arc::new(AtomicBool::new(false))});
        }
        let response=json!(jobs.iter().map(|j|json!({"jobId":j.id,"notificationId":j.notification,"state":"queued","total":j.asset["size"]})).collect::<Vec<_>>());
        for j in jobs{self.jobs.insert(j.id.clone(),j.cancel.clone());self.sender.send(j).map_err(|_|"队列不可用")?;}Ok(response)
    }
}
impl Drop for DownloadManager{fn drop(&mut self){for c in self.jobs.values(){c.store(true,Ordering::SeqCst);}}}
pub fn copy_verified(reader:&mut dyn Read,writer:&mut dyn Write,size:Option<u64>,digest:Option<&str>,cancel:&AtomicBool,mut progress:impl FnMut(u64))->Result<(),String>{
    let mut hash=Sha256::new();let mut received=0u64;let mut buffer=[0u8;65536];
    loop{if cancel.load(Ordering::SeqCst){return Err("已取消".into());}let n=reader.read(&mut buffer).map_err(|_|"读取附件失败或超时")?;if n==0{break;}received+=n as u64;if received>MAX_SIZE||size.map_or(false,|s|received>s){return Err("附件超过声明大小或 4 GiB 限制".into());}writer.write_all(&buffer[..n]).map_err(|_|"写入失败，请检查磁盘空间")?;hash.update(&buffer[..n]);progress(received);}
    if size.map_or(false,|s|s!=received){return Err("附件大小不符".into());}
    if let Some(expected)=digest{let expected=expected.strip_prefix("sha256:").ok_or("不支持的摘要算法")?;let actual=format!("{:x}",hash.finalize());if !actual.eq_ignore_ascii_case(expected){return Err("SHA-256 摘要不符".into());}}
    if cancel.load(Ordering::SeqCst){return Err("已取消".into());}Ok(())
}
fn download(job:&Job,mut progress:impl FnMut(u64))->Result<(),String>{
    if job.cancel.load(Ordering::SeqCst){return Err("已取消".into());}
    let mut url=validate_download_url(job.asset["downloadUrl"].as_str().ok_or("缺少下载地址")?,&job.policy)?;
    let agent=ureq::AgentBuilder::new().redirects(0).timeout_connect(Duration::from_secs(15)).timeout_read(Duration::from_secs(15)).build();
    let mut response=None;
    for hop in 0..=5{if job.cancel.load(Ordering::SeqCst){return Err("已取消".into());}let r=match agent.get(url.as_str()).set("User-Agent","oss-radar-download").set("Accept-Encoding","identity").call(){Ok(r)=>r,Err(ureq::Error::Status(_,r))=>r,Err(_)=>return Err("附件连接失败或超时".into())};
        if matches!(r.status(),301|302|303|307|308){if hop==5{return Err("重定向超过五次".into());}let next=url.join(r.header("Location").ok_or("重定向缺少地址")?).map_err(|_|"重定向地址无效")?;url=validate_download_url(next.as_str(),&job.policy)?;}else if r.status()==200{response=Some(r);break;}else{return Err(format!("附件请求失败 HTTP {}",r.status()));}}
    let response=response.ok_or("没有附件响应")?;validate_directory(&job.directory)?;
    let target=job.directory.join(safe_filename(job.asset["name"].as_str().ok_or("文件名无效")?)?);
    let part=job.directory.join(format!(".oss-radar-{}.part",job.id));
    let mut file=std::fs::OpenOptions::new().write(true).create_new(true).open(&part).map_err(|_|"无法创建独占临时文件")?;
    let mut last_progress=Instant::now()-Duration::from_secs(1);
    let result=(||{copy_verified(&mut response.into_reader(),&mut file,job.asset["size"].as_u64(),job.asset["digest"].as_str(),&job.cancel,|n|{if last_progress.elapsed()>=Duration::from_millis(200){progress(n);last_progress=Instant::now();}})?;file.sync_all().map_err(|_|"刷新文件失败")?;validate_directory(&job.directory)?;
        // Hard-link publication is atomic and fails if the destination exists (including symlinks).
        std::fs::hard_link(&part,&target).map_err(|_|"无法发布文件：目标已存在或文件系统不支持安全发布")?;Ok(())})();
    drop(file);let _=std::fs::remove_file(&part);result
}
