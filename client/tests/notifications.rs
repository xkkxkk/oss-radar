use oss_radar::notifications::apply;
use serde_json::json;

#[test]
fn bulk_changes_only_selected_messages() {
    let mut lib=json!({"favorites":[{"platform":"github","full":"o/r"}],"links":[{"appId":"x","seenTags":["v2"]}],"notifications":[{"id":"a","read":false},{"id":"b","read":false}]});
    let untouched=lib["favorites"].clone();
    apply(&mut lib,&["a".into()],"read").unwrap();
    assert_eq!(lib["notifications"][0]["read"],true);
    assert_eq!(lib["notifications"][1]["read"],false);
    apply(&mut lib,&["a".into()],"unread").unwrap();
    assert_eq!(lib["notifications"][0]["read"],false);
    apply(&mut lib,&["a".into()],"delete").unwrap();
    assert_eq!(lib["notifications"].as_array().unwrap().len(),1);
    assert_eq!(lib["favorites"],untouched);
    assert_eq!(lib["links"][0]["seenTags"],json!(["v2"]));
    let before=lib.clone();
    assert!(apply(&mut lib,&["b".into()],"execute").is_err());
    assert_eq!(before,lib);
}

#[test]
fn empty_and_unknown_ids_are_noops() {
    let mut lib=json!({"notifications":[{"id":"a","read":false}]});
    let before=lib.clone();
    apply(&mut lib,&[],"read").unwrap();
    apply(&mut lib,&["missing".into()],"delete").unwrap();
    assert_eq!(lib,before);
}
