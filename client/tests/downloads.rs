use oss_radar::downloads::{safe_filename,validate_download_url,DownloadPolicy};

#[test]
fn rejects_unsafe_filenames() {
    for name in ["../app.exe",r"..\app.exe","CON","nul.exe","app.exe.","app.exe ",""] {
        assert!(safe_filename(name).is_err(),"accepted {name:?}");
    }
    assert_eq!(safe_filename("LocalSend-windows-x64.exe").unwrap(),"LocalSend-windows-x64.exe");
}

#[test]
fn only_https_release_hosts_are_allowed() {
    let github=DownloadPolicy::github();
    assert!(validate_download_url("https://github.com/o/r/releases/download/v1/a.exe",&github).is_ok());
    assert!(validate_download_url("https://objects.githubusercontent.com/github-production-release-asset/a",&github).is_ok());
    for url in ["http://github.com/o/r/a.exe","https://user:pass@github.com/a","https://127.0.0.1/a","https://localhost/a","https://example.com/a"] {
        assert!(validate_download_url(url,&github).is_err(),"accepted {url}");
    }
}

#[test]
fn verifies_size_digest_and_cancel_without_installing() {
    use oss_radar::downloads::copy_verified;
    use std::sync::atomic::AtomicBool;
    let cancel=AtomicBool::new(false);
    let digest="sha256:ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
    let mut out=Vec::new();
    assert!(copy_verified(&mut &b"abc"[..],&mut out,Some(3),Some(digest),&cancel,|_|{}).is_ok());
    assert_eq!(out,b"abc");
    assert!(copy_verified(&mut &b"abc"[..],&mut Vec::new(),Some(2),None,&cancel,|_|{}).is_err());
    assert!(copy_verified(&mut &b"abc"[..],&mut Vec::new(),Some(4),None,&cancel,|_|{}).is_err());
    assert!(copy_verified(&mut &b"abd"[..],&mut Vec::new(),None,Some(digest),&cancel,|_|{}).is_err());
    assert!(copy_verified(&mut &b"abc"[..],&mut Vec::new(),None,None,&AtomicBool::new(true),|_|{}).is_err());
}
#[test]
fn rejects_windows_streams_and_invalid_characters(){for name in ["app.exe:stream","bad?.exe","bad\n.exe"]{assert!(safe_filename(name).is_err());}}
