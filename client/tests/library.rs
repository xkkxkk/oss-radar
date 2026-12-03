use oss_radar::{bridge, store::Store};
use serde_json::{json, Value};
use std::{fs, path::PathBuf};
struct Temp(PathBuf);
impl Temp {
    fn new() -> Self { let p=std::env::temp_dir().join(format!("oss-library-{}",rand::random::<u64>())); fs::create_dir_all(&p).unwrap(); Self(p) }
    fn store(&self)->Store {Store::at(self.0.clone(),b"test".to_vec())}
    fn call(&self,command:&str,args:Value)->Result<Value,String>{
        let m=bridge::parse_message(&json!({"id":1,"command":command,"args":args}).to_string())?;
        bridge::execute(&self.store(),&m)
    }
}
impl Drop for Temp {fn drop(&mut self){let _=fs::remove_dir_all(&self.0);}}
#[test]
fn empty_library_contract_and_favorite_round_trip(){
    let t=Temp::new();
    assert_eq!(t.call("library_get",json!({})).unwrap(),json!({
        "favorites":[],"links":[],"notifications":[],"backgroundEnabled":false,
        "settings":{"flashOnMessage":true,"badgeOnMessage":true,"backgroundMotion":true,"packagePreference":"ask"}
    }));
    let repo=json!({"platform":"github","full":"owner/repo","name":"repo","desc":"keep me","owner":"owner","stars":42});
    t.call("library_save",json!({"favorites":[repo.clone()]})).unwrap();
    assert_eq!(t.call("library_get",json!({})).unwrap()["favorites"],json!([repo]));
    assert!(t.0.join("library.json").exists());
    assert!(!t.0.join("prefs.json").exists());
}
#[test]
fn invalid_input_and_corrupt_library_are_not_overwritten(){
    let t=Temp::new();
    for args in [json!({"favorites":[],"links":[]}),json!({"favorites":[{"platform":"evil","full_name":"a/b"}]}),json!({"favorites":[{"platform":"github","full_name":"../b"}]}),json!({"favorites":[{"platform":"github","full_name":"a/b","access_token":"secret"}]})] {
        assert!(t.call("library_save",args).is_err());
    }
    fs::write(t.0.join("library.json"),"{broken").unwrap();
    assert!(t.call("library_save",json!({"favorites":[]})).is_err());
    assert_eq!(fs::read_to_string(t.0.join("library.json")).unwrap(),"{broken");
}
#[test]
fn missing_apps_cannot_be_linked_and_background_is_not_silently_enabled(){
    let t=Temp::new();
    assert!(t.call("link_save",json!({"appId":"made-up","repo":{"platform":"github","full_name":"a/b"},"installedVersion":"1.0"})).is_err());
    assert!(t.call("background_set",json!({"enabled":true})).is_err());
    assert_eq!(t.call("background_set",json!({"enabled":false})).unwrap()["backgroundEnabled"],false);
}
