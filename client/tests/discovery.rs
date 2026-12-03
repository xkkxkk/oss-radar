use oss_radar::discovery::{deduplicate, rank_candidates, recommendation, homepage_repo, QueryCache, discover_with};
use serde_json::{json,Value};
use std::sync::atomic::{AtomicBool,Ordering};
#[test]
fn homepage_evidence_beats_stars_and_name() {
 let app=json!({"name":"LocalSend","homepage":"https://github.com/localsend/localsend"});
 let ranked=rank_candidates(&app,&[json!({"repo":{"platform":"github","full":"other/localsend"},"stars":999999,"evidence":"name_search"}),json!({"repo":{"platform":"github","full":"localsend/localsend"},"evidence":"homepage"})]);
 assert_eq!(ranked[0]["score"],100);assert_eq!(ranked[1]["score"],50);assert_eq!(recommendation(&ranked)["full"],"localsend/localsend");
}
#[test]
fn candidates_merge_sources_cap_three_and_never_preselect_ties_or_names() {
 let app=json!({"name":"App","homepage":"https://github.com/o/app"});
 let candidates=vec![json!({"repo":{"platform":"GitHub","full":"O/App"},"evidence":"homepage"}),json!({"repo":{"platform":"github","full":"o/app"},"evidence":"name_search"}),json!({"repo":{"platform":"github","full":"b/app"},"evidence":"verified_mapping"}),json!({"repo":{"platform":"github","full":"c/app"},"evidence":"name_search"}),json!({"repo":{"platform":"github","full":"d/app"},"evidence":"name_search"})];
 let r=rank_candidates(&app,&candidates);assert_eq!(r.len(),3);assert_eq!(r[0]["evidence"].as_array().unwrap().len(),2);
 assert!(recommendation(&rank_candidates(&app,&candidates[2..])).is_object());
 let tie=vec![json!({"repo":{"platform":"github","full":"a/app"},"evidence":"verified_mapping"}),json!({"repo":{"platform":"github","full":"b/app"},"evidence":"verified_mapping"})];assert!(recommendation(&rank_candidates(&app,&tie)).is_null());
 assert!(recommendation(&rank_candidates(&app,&candidates[3..])).is_null());
 assert!(rank_candidates(&json!({"name":"Unknown game"}),&[json!({"repo":{"platform":"github","full":"o/driver"},"evidence":"name_search","score":100,"verified":true})]).is_empty());
}
#[test]
fn homepage_parser_rejects_spoofs_and_non_repository_paths() {
 for s in ["https://github.com.evil/a/b","https://user@github.com/a/b","file:///a/b","https://github.com/a/b/issues","https://github.com/a/b?token=x"]{assert!(homepage_repo(s).is_none(),"{s}");}
 assert_eq!(homepage_repo("https://github.com/LocalSend/LocalSend.git/").unwrap()["full"],"localsend/localsend");
}
#[test]
fn registry_fixtures_preserve_utf8_empty_versions_aliases_and_architecture() {
 let apps:Vec<Value>=serde_json::from_str(include_str!("fixtures/discovery-registry.json")).unwrap();
 let result=deduplicate(&apps);assert_eq!(result.len(),4);assert_eq!(result[0]["id"],"a");assert_eq!(result[0]["aliases"],json!(["a","b"]));assert_eq!(result[0]["name"],"应用 App");assert_eq!(result[0]["version"],"");
 let mut reversed=apps.clone();reversed.reverse();assert_eq!(result,deduplicate(&reversed));
}
#[test]
fn cache_expires_at_24_hours_and_does_not_trust_future_timestamps() {
 let mut cache=QueryCache::default();cache.put("app",json!([]),100);
 assert!(cache.get("app",100+86399).is_some());assert!(cache.get("app",100+86400).is_none());assert!(cache.get("app",99).is_none());
}
#[test]
fn offline_discovery_never_queries_or_checks_releases() {
 let apps=vec![json!({"id":"a","name":"App","homepage":"https://github.com/o/app"}),json!({"id":"b","name":"Unknown game"})];
 let mut events=vec![];let mut cache=QueryCache::default();
 discover_with("one",&apps,false,&AtomicBool::new(false),&mut cache,100,|_|panic!("offline network"),|v|events.push(v));
 let last=events.last().unwrap();assert_eq!(last["done"],true);assert_eq!(last["completed"],2);assert!(events.iter().any(|e|e["apps"].as_array().unwrap().iter().any(|r|r["selectedRepo"]["full"]=="o/app")));
}
#[test]
fn consent_queries_only_unmatched_names_caches_and_keeps_partial_errors() {
 let apps=vec![json!({"id":"a","name":"Known","homepage":"https://github.com/o/known"}),json!({"id":"b","name":"App","publisher":"PRIVATE"}),json!({"id":"c","name":"Blocked"})];
 let mut cache=QueryCache::default();let mut calls=vec![];let mut events=vec![];
 discover_with("one",&apps,true,&AtomicBool::new(false),&mut cache,100,|name|{calls.push(name.to_string());if name=="Blocked"{Err("HTTP 429".into())}else{Ok(json!([{"repo":{"platform":"github","full":"o/app"},"evidence":"homepage","verified":true,"score":100}]))}},|v|events.push(v));
 assert_eq!(calls,vec!["App","Blocked"]);assert!(events.iter().any(|e|e["errors"].to_string().contains("429")));
 let matched=events.iter().flat_map(|e|e["apps"].as_array().unwrap()).find(|r|r["app"]["id"]=="b").unwrap();assert!(matched["selectedRepo"].is_null());assert_eq!(matched["candidates"][0]["score"],50);
 discover_with("two",&apps[1..2],true,&AtomicBool::new(false),&mut cache,101,|_|panic!("cached query"),|_|{});
}
#[test]
fn cancellation_stops_followup_requests_and_drops_inflight_result() {
 let cancel=AtomicBool::new(false);let mut cache=QueryCache::default();let mut calls=0;let mut events=vec![];
 discover_with("one",&[json!({"id":"a","name":"App"}),json!({"id":"b","name":"Other"})],true,&cancel,&mut cache,100,|_|{calls+=1;cancel.store(true,Ordering::SeqCst);Ok(json!([]))},|v|events.push(v));
 assert_eq!(calls,1);assert_eq!(events.last().unwrap()["cancelled"],true);assert!(events.iter().all(|e|e["apps"].as_array().unwrap().is_empty()));
}
#[test]
fn discovery_ipc_requires_exact_consent_and_job_arguments() {
 use oss_radar::bridge::parse_message;
 assert!(parse_message(r#"{"id":1,"command":"discovery_start","args":{"allowNameSearch":false}}"#).is_ok());
 for args in [json!({}),json!({"allowNameSearch":"yes"}),json!({"allowNameSearch":true,"apps":[]})]{assert!(parse_message(&json!({"id":1,"command":"discovery_start","args":args}).to_string()).is_err());}
 assert!(parse_message(r#"{"id":1,"command":"discovery_cancel","args":{"jobId":"one"}}"#).is_ok());
}
