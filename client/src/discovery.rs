//! Read-only candidate discovery. Evidence is constructed here, never accepted over IPC.
//! `verified` describes the source, not a repository's binaries or signatures.
use crate::{bridge::{self, Platform}, library, store::Tokens};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{collections::{BTreeMap, BTreeSet}, sync::atomic::{AtomicBool, Ordering}};

fn text<'a>(v: &'a Value, key: &str) -> &'a str { v[key].as_str().unwrap_or("") }
fn clean(s: &str) -> String { s.split_whitespace().collect::<Vec<_>>().join(" ") }
fn normalized(s: &str) -> String { clean(s).to_lowercase() }
fn repo_key(v: &Value) -> Option<(String, Value)> {
    let repo=json!({"platform":text(v,"platform").to_lowercase(),"full":text(v,"full").to_lowercase()});
    let (pf,full)=library::repo_parts(&repo).ok()?;
    Some((format!("{pf}/{full}"),repo.clone()))
}
pub fn homepage_repo(s: &str) -> Option<Value> {
    let u=url::Url::parse(s.trim()).ok()?;
    if !matches!(u.scheme(),"https"|"http") || !u.username().is_empty() || u.password().is_some() || u.port().is_some() || u.query().is_some() || u.fragment().is_some() { return None; }
    let platform=match u.host_str()? { "github.com"=>"github", "gitee.com"=>"gitee", _=>return None };
    let path=u.path().trim_end_matches('/').strip_prefix('/')?;
    let full=path.strip_suffix(".git").unwrap_or(path);
    repo_key(&json!({"platform":platform,"full":full})).map(|(_,r)|r)
}
/// Stable primary IDs and every original ID retained. Unknown architecture remains
/// separate from known architectures; registry view alone is NOT architecture.
pub fn deduplicate(apps: &[Value]) -> Vec<Value> {
    let mut sorted:Vec<_>=apps.iter().filter(|a|!text(a,"id").is_empty()&&!clean(text(a,"name")).is_empty()).collect();
    sorted.sort_by_key(|a|text(a,"id").to_string());
    let mut groups:BTreeMap<(String,String,String,String),Value>=BTreeMap::new();
    for app in sorted {
        let key=(normalized(text(app,"name")),normalized(text(app,"version")),normalized(text(app,"publisher")),normalized(text(app,"architecture")));
        let entry=groups.entry(key).or_insert_with(||{let mut a=app.clone();for k in ["name","version","publisher","homepage"]{a[k]=json!(clean(text(app,k)));}a["aliases"]=json!([]);a});
        let mut aliases:BTreeSet<String>=entry["aliases"].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect();
        aliases.insert(text(app,"id").to_string());
        for alias in app["aliases"].as_array().into_iter().flatten().filter_map(Value::as_str){aliases.insert(alias.to_string());}
        entry["aliases"]=json!(aliases);
        // Keep all local homepage clues even when duplicate views disagree.
        let mut homes:BTreeSet<String>=entry["homepages"].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect();
        let home=clean(text(app,"homepage"));if !home.is_empty(){homes.insert(home.clone());if text(entry,"homepage").is_empty(){entry["homepage"]=json!(home);}}
        entry["homepages"]=json!(homes);
    }
    let mut out:Vec<_>=groups.into_values().collect();out.sort_by_key(|a|text(a,"id").to_string());out
}
fn home_repos(app: &Value) -> Vec<Value> {
    std::iter::once(text(app,"homepage")).chain(app["homepages"].as_array().into_iter().flatten().filter_map(Value::as_str)).filter_map(homepage_repo).collect()
}
fn tokens(s: &str) -> BTreeSet<String> { s.to_lowercase().split(|c:char|!c.is_alphanumeric()).filter(|s|s.chars().count()>=2).map(str::to_string).collect() }
pub fn rank_candidates(app: &Value, candidates: &[Value]) -> Vec<Value> {
    let homes=home_repos(app);let name=normalized(text(app,"name"));let words=tokens(&name);
    let mut merged:BTreeMap<String,Value>=BTreeMap::new();
    for candidate in candidates {
        let Some((key,repo))=repo_key(&candidate["repo"]) else {continue};
        let sources:Vec<&str>=if let Some(s)=candidate["evidence"].as_str(){vec![s]}else{candidate["evidence"].as_array().into_iter().flatten().filter_map(Value::as_str).collect()};
        for source in sources {
            let repo_name=text(&repo,"full").split('/').last().unwrap_or("").to_string();
            let (score,reason)=match source {
                "homepage" if homes.contains(&repo)=>(100,"安装主页指向此仓库"),
                "verified_mapping"=>(90,"经核验的本地映射"),
                "name_search" if !name.is_empty()&&name==normalized(&repo_name)=>(50,"名称完全相同，仅供核对"),
                "name_search" if !words.is_disjoint(&tokens(&repo_name))=>(20,"名称分词匹配，仅供核对"),
                _=>continue,
            };
            let e=merged.entry(key.clone()).or_insert_with(||json!({"repo":repo,"score":0,"reasons":[],"evidence":[],"verified":false}));
            if score>e["score"].as_u64().unwrap_or(0){e["score"]=json!(score);}
            e["verified"]=json!(e["score"].as_u64().unwrap_or(0)>=90);
            for (field,value) in [("evidence",source),("reasons",reason)]{let a=e[field].as_array_mut().unwrap();if !a.iter().any(|v|v==value){a.push(json!(value));a.sort_by_key(Value::to_string);}}
        }
    }
    let mut ranked:Vec<_>=merged.into_values().collect();ranked.sort_by(|a,b|b["score"].as_u64().cmp(&a["score"].as_u64()).then_with(||a["repo"].to_string().cmp(&b["repo"].to_string())));ranked.truncate(3);ranked
}
pub fn recommendation(candidates: &[Value]) -> Value {
    match candidates.first(){Some(c) if c["score"].as_u64().unwrap_or(0)>=90 && candidates.get(1).map_or(true,|next|next["score"]!=c["score"])=>c["repo"].clone(),_=>Value::Null}
}
#[derive(Default, Serialize, Deserialize)]
pub struct QueryCache { entries: BTreeMap<String,(u64,Value)> }
impl QueryCache {
    pub fn get(&self,key:&str,now:u64)->Option<(u64,Value)>{self.entries.get(key).filter(|(at,_)|now>=*at&&now-*at<86400).cloned()}
    pub fn put(&mut self,key:&str,value:Value,now:u64){self.entries.retain(|_,(at,_)|now>=*at&&now-*at<86400);if self.entries.len()>=1000{if let Some(key)=self.entries.iter().min_by_key(|(_,v)|v.0).map(|(k,_)|k.clone()){self.entries.remove(&key);}}self.entries.insert(key.to_string(),(now,value));}
}
/// Injected single-name query makes offline/consent/cancellation behavior testable.
/// Events contain incremental rows; completed/total are cumulative. One query at
/// a time (below the two-request limit), including across replacement jobs.
pub fn discover_with<Q,E>(job:&str,apps:&[Value],allow:bool,cancel:&AtomicBool,cache:&mut QueryCache,now:u64,mut query:Q,mut emit:E)
where Q:FnMut(&str)->Result<Value,String>, E:FnMut(Value) {
    let apps=deduplicate(apps);let total=apps.len();let mut completed=0;
    emit(json!({"jobId":job,"completed":0,"total":total,"apps":[],"errors":[],"done":false}));
    for app in apps {
        if cancel.load(Ordering::SeqCst){break;}
        let mut candidates:Vec<Value>=home_repos(&app).into_iter().map(|repo|json!({"repo":repo,"evidence":"homepage"})).collect();
        let mut errors=vec![];let mut checked_at=now;let mut cached=false;
        if candidates.is_empty()&&allow {
            let name=text(&app,"name");let key=normalized(name);
            let result=if let Some((at,value))=cache.get(&key,now){checked_at=at;cached=true;Ok(value)}else{query(name)};
            if cancel.load(Ordering::SeqCst){break;}
            match result {
                Ok(value)=>{
                    let list=value.as_array().or_else(||value["candidates"].as_array());
                    if let Some(list)=list {
                        // Ignore all source/score/verified fields returned by remote APIs.
                        candidates.extend(list.iter().map(|v|json!({"repo":v["repo"],"evidence":"name_search"})));
                        if let Some(es)=value["errors"].as_array(){for e in es {errors.push(json!({"appId":app["id"],"error":e}));}}
                        if !cached&&errors.is_empty(){cache.put(&key,json!(candidates),now);}
                    }else{errors.push(json!({"appId":app["id"],"error":"候选响应格式异常"}));}
                },
                Err(error)=>errors.push(json!({"appId":app["id"],"error":error})),
            }
        }
        let mut ranked=rank_candidates(&app,&candidates);for c in &mut ranked{c["checkedAt"]=json!(checked_at);c["cached"]=json!(cached);}
        completed+=1;
        emit(json!({"jobId":job,"completed":completed,"total":total,"apps":[{"app":app,"selectedRepo":recommendation(&ranked),"candidates":ranked,"requiresConfirmation":true}],"errors":errors,"done":false}));
    }
    emit(json!({"jobId":job,"completed":completed,"total":total,"apps":[],"errors":[],"done":true,"cancelled":cancel.load(Ordering::SeqCst)}));
}
/// Cache holds only repository identifiers and timestamps, never tokens or raw
/// network envelopes. Kept in memory for 24h; restart deliberately clears it.
#[derive(Default)]
pub struct DiscoveryCache { merged: QueryCache, queries: QueryCache }
pub fn run<E:FnMut(Value)>(job:&str,allow:bool,cancel:&AtomicBool,tokens:&Tokens,cache:&mut DiscoveryCache,mut emit:E) {
    let apps=match library::installed_apps(){Ok(v)=>v,Err(error)=>{emit(json!({"jobId":job,"completed":0,"total":0,"apps":[],"errors":[{"error":error}],"done":true}));return;}};
    let now=library::now();let queries=&mut cache.queries;
    discover_with(job,apps.as_array().unwrap_or(&Vec::new()),allow,cancel,&mut cache.merged,now,|name|{
        let mut candidates=vec![];let mut errors=vec![];
        for (pf,platform,token) in [("github",Platform::Github,tokens.github.as_str()),("gitee",Platform::Gitee,tokens.gitee.as_str())] {
            if cancel.load(Ordering::SeqCst){break;}
            let key=format!("{pf}:{}",normalized(name));
            if let Some((_,value))=queries.get(&key,now){candidates.extend(value.as_array().into_iter().flatten().cloned());continue;}
            let response=(||->Result<Value,String>{
                // Only the individual application name leaves the machine.
                let (route,items_key)=match platform {
                    Platform::Github=>("/search/repositories","items"),
                    Platform::Gitee=>("/search/repos","data"),
                };
                let mut url=bridge::api_url(platform,route)?;
                match platform {
                    Platform::Github=>{url.query_pairs_mut().append_pair("q",name).append_pair("per_page","10").append_pair("page","1");},
                    Platform::Gitee=>{url.query_pairs_mut().append_pair("q",name).append_pair("from","0").append_pair("size","10");},
                }
                let response=bridge::request(url,platform,token,"application/json")?;
                if response["status"]!=200{return Err(format!("{pf} 名称匹配失败（HTTP {}）",response["status"]));}
                let body:Value=serde_json::from_str(text(&response,"body")).map_err(|_|format!("{pf} 响应格式异常"))?;
                let items=body[items_key].as_array().ok_or_else(||format!("{pf} 候选列表格式异常"))?;
                Ok(json!(items.iter().take(10).filter_map(|item|{
                    let full=if pf=="gitee" { item["title"].as_str().unwrap_or("") } else { item["full_name"].as_str().unwrap_or("") };
                    repo_key(&json!({"platform":pf,"full":full})).map(|(_,repo)|json!({"repo":repo}))
                }).collect::<Vec<_>>()))
            })();
            if cancel.load(Ordering::SeqCst){break;}
            match response{Ok(value)=>{queries.put(&key,value.clone(),now);candidates.extend(value.as_array().into_iter().flatten().cloned());},Err(e)=>errors.push(json!(e))}
        }
        Ok(json!({"candidates":candidates,"errors":errors}))
    },&mut emit);
}
