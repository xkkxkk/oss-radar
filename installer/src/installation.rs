use std::path::{Path, PathBuf};

pub fn installed_in(dir: &Path) -> bool {
    dir.join("开源项目雷达.exe").is_file()
}

pub fn find_existing(registered: Option<PathBuf>, default: &Path) -> Option<PathBuf> {
    registered.filter(|p| p.is_absolute() && installed_in(p))
        .or_else(|| installed_in(default).then(|| default.to_path_buf()))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn detects_custom_install_and_ignores_stale_registration() {
        let root = std::env::temp_dir().join(format!("oss-install-test-{}-{}", std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        let custom = root.join("自定义目录 with spaces");
        let default = root.join("default");
        std::fs::create_dir_all(&custom).unwrap();
        std::fs::create_dir_all(&default).unwrap();
        assert_eq!(find_existing(None, &default), None);
        std::fs::write(custom.join("开源项目雷达.exe"), b"test").unwrap();
        assert_eq!(find_existing(Some(custom.clone()), &default), Some(custom.clone()));
        std::fs::write(default.join("开源项目雷达.exe"), b"test").unwrap();
        assert_eq!(find_existing(Some(custom), &default), Some(root.join("自定义目录 with spaces")));
        assert_eq!(find_existing(Some(root.join("removed")), &default), Some(default.clone()));
        assert_eq!(find_existing(None, &default), Some(default));
        std::fs::remove_dir_all(root).unwrap();
    }
}
