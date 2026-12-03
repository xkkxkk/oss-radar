use oss_radar::settings::{apply_patch,with_defaults};
use serde_json::json;

#[test]
fn migrates_without_losing_existing_values() {
    let old=json!({"favorites":[1],"links":[],"notifications":[],"backgroundEnabled":true});
    let migrated=with_defaults(old.clone()).unwrap();
    assert_eq!(migrated["favorites"],old["favorites"]);
    assert_eq!(migrated["backgroundEnabled"],true);
    assert_eq!(migrated["settings"]["flashOnMessage"],true);
    assert_eq!(migrated["settings"]["badgeOnMessage"],true);
    assert_eq!(migrated["settings"]["backgroundMotion"],true);
    assert_eq!(migrated["settings"]["packagePreference"],"ask");
}

#[test]
fn patch_is_allowlisted_atomic_and_typed() {
    let mut lib=with_defaults(json!({"favorites":[],"links":[],"notifications":[],"backgroundEnabled":false})).unwrap();
    apply_patch(&mut lib,&json!({"flashOnMessage":false,"packagePreference":"portable"})).unwrap();
    assert_eq!(lib["settings"]["flashOnMessage"],false);
    assert_eq!(lib["settings"]["packagePreference"],"portable");
    let before=lib.clone();
    assert!(apply_patch(&mut lib,&json!({"badgeOnMessage":"yes"})).is_err());
    assert_eq!(lib,before);
    assert!(apply_patch(&mut lib,&json!({"token":"secret"})).is_err());
    assert_eq!(lib,before);
}
