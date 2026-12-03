#![cfg(windows)]
#[path = "../src/instance.rs"]
mod instance;
use instance::{acquire, Acquire};

#[test]
fn duplicate_start_forwards_and_primary_release_allows_restart() {
    let dir = std::env::temp_dir().join(format!("oss-instance-{}", rand::random::<u64>()));
    std::fs::create_dir_all(&dir).unwrap();
    let primary = match acquire(&dir).unwrap() {
        Acquire::Primary(guard) => guard,
        Acquire::Forwarded => panic!("fresh directory must acquire ownership"),
    };
    let secondary_dir = dir.clone();
    let forwarded = std::thread::spawn(move || matches!(acquire(&secondary_dir).unwrap(), Acquire::Forwarded)).join().unwrap();
    assert!(forwarded, "duplicate start must not create another primary");
    drop(primary);
    let restarted = acquire(&dir).unwrap();
    assert!(matches!(&restarted, Acquire::Primary(_)));
    drop(restarted);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn canonical_directory_aliases_share_instance() {
    let dir = std::env::temp_dir().join(format!("oss-instance-{}", rand::random::<u64>()));
    std::fs::create_dir_all(dir.join("child")).unwrap();
    let primary = acquire(&dir).unwrap();
    assert!(matches!(&primary, Acquire::Primary(_)));
    let alias = dir.join("child").join("..");
    assert!(std::thread::spawn(move || matches!(acquire(&alias).unwrap(), Acquire::Forwarded)).join().unwrap());
    drop(primary);
    std::fs::remove_dir_all(dir).unwrap();
}
