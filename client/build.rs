fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") { return; }
    let mut r = winres::WindowsResource::new();
    r.set_icon("assets/icon.ico");
    r.set("ProductName", "开源项目雷达");
    r.set("FileDescription", "开源项目雷达 - GitHub / Gitee 聚合搜索客户端");
    r.set("CompanyName", "OssRadar");
    r.set("LegalCopyright", "MIT");
    r.compile().expect("嵌入图标资源失败");
}
