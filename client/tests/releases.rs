use oss_radar::releases::{normalize,rank_assets};
use serde_json::json;

#[test]
fn normalizes_github_release_without_source_archives() {
    let release=json!({"id":42,"tag_name":"v2","assets":[
      {"id":1,"name":"App-windows-x64.exe","size":12,"browser_download_url":"https://github.com/o/r/releases/download/v2/App.exe","digest":"sha256:abcd"},
      {"id":2,"name":"Source code (zip)","size":3,"browser_download_url":"https://github.com/o/r/archive/v2.zip"}
    ]});
    let value=normalize("github",&release).unwrap();
    assert_eq!(value["releaseId"],"42");
    assert_eq!(value["tag"],"v2");
    assert_eq!(value["assets"].as_array().unwrap().len(),1);
}

#[test]
fn wrong_platform_arch_and_source_are_not_compatible() {
    let assets=vec![
      json!({"id":"x","name":"App-windows-x64.exe"}),
      json!({"id":"a","name":"App-windows-arm64.exe"}),
      json!({"id":"l","name":"App-linux-x64.AppImage"}),
      json!({"id":"s","name":"Source-code.zip"}),
      json!({"id":"u","name":"App-windows.exe"})
    ];
    let items=rank_assets(&assets,"windows","x64");
    let compatible:Vec<_>=items.iter().filter(|x|x["compatible"]==true).collect();
    assert_eq!(compatible.len(),1);
    assert_eq!(compatible[0]["id"],"x");
    assert_eq!(items.iter().find(|x|x["id"]=="u").unwrap()["needsConfirmation"],true);
}

#[test]
fn x86_64_is_not_misclassified_as_x86() {
    let items=rank_assets(&[json!({"id":"x","name":"app-win-x86_64.msi"})],"windows","x86");
    assert_eq!(items[0]["compatible"],false);
}
