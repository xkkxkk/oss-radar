use oss_radar::bridge::{api_url, is_app_url, parse_message, response_script, safe_external_url, validate_prefs, Envelope, Platform};
use oss_radar::geometry::{centered, WorkArea};
use serde_json::json;

#[test]
fn api_allowlist_accepts_only_the_shared_pages_get_routes() {
    assert!(api_url(Platform::Github, "/search/repositories?q=rust&page=2&per_page=30&sort=stars&order=desc").is_ok());
    assert!(api_url(Platform::Gitee, "/repos/owner/repo/readme?ref=main").is_ok());
    assert_eq!(api_url(Platform::Github, "/repos/owner/repo").unwrap().host_str(), Some("api.github.com"));
    assert_eq!(api_url(Platform::Gitee, "/repos/owner/repo").unwrap().path(), "/api/v5/repos/owner/repo");
    for path in ["https://evil.test/", "//evil.test/", "/user", "/repos/a/b/issues", "/repos/a/b/../../user", "/repos/a/b%2f..", "/repos/a/%2e%2e", "/repos/a/b\\readme", "/repos/a/b#fragment", "/search/repositories?access_token=secret", "/search/repositories?q=a&evil=b", "/search/repositories?q=a&q=b", "/repos/a/b?access_token=x", "/search/repositories?q=a%0d%0aHost:x"] {
        assert!(api_url(Platform::Github, path).is_err(), "accepted {path}");
        assert!(api_url(Platform::Gitee, path).is_err(), "accepted {path}");
    }
}

#[test]
fn releases_accept_pagination_only() {
    for platform in [Platform::Github, Platform::Gitee] {
        assert!(api_url(platform, "/repos/localsend/localsend/releases?per_page=20&page=1").is_ok());
    }
    for query in ["page=0", "page=-1", "page=x", "page=", "per_page=101", "per_page=0", "page=1&page=2", "ref=main", "access_token=x", "page=1&evil=x"] {
        let path = format!("/repos/a/b/releases?{query}");
        assert!(api_url(Platform::Github, &path).is_err(), "accepted {path}");
        assert!(api_url(Platform::Gitee, &path).is_err(), "accepted {path}");
    }
    for path in ["/repos/a/b/readme?page=1", "/repos/a/b?per_page=20", "/repos/a/b?ref=main"] {
        assert!(api_url(Platform::Github, path).is_err(), "accepted {path}");
        assert!(api_url(Platform::Gitee, path).is_err(), "accepted {path}");
    }
    assert!(api_url(Platform::Github, "/repos/a/b/readme?ref=main").is_ok());
    assert!(api_url(Platform::Gitee, "/repos/a/b/readme?ref=main").is_ok());
}

#[test]
fn origin_and_external_protocols_fail_closed() {
    assert!(is_app_url("https://oss.localhost/index.html"));
    assert!(is_app_url("https://oss.localhost/index.html#preview"));
    for url in ["https://oss.localhost.evil/index.html", "http://oss.localhost/index.html", "https://oss.localhost/other", "https://oss.localhost/index.html?x=1", "about:blank", "null"] { assert!(!is_app_url(url)); }
    assert!(safe_external_url("https://github.com/a/b").is_ok());
    for url in ["file:///C:/Windows/a.exe", "javascript:alert(1)", "data:text/html,x", "https://a:b@github.com/", "https://oss.localhost/index.html", "https://example.org/\r\nx"] { assert!(safe_external_url(url).is_err()); }
}

#[test]
fn ipc_envelope_is_strict_and_response_is_serialized_not_interpolated() {
    assert!(parse_message(r#"{"id":1,"command":"bootstrap","args":{}}"#).is_ok());
    for raw in [r#"{"id":-1,"command":"bootstrap","args":{}}"#, r#"{"id":1,"command":"exec","args":{}}"#, r#"{"id":1,"command":"bootstrap","args":{},"extra":true}"#, r#"{"id":1,"command":"bootstrap","args":null}"#] { assert!(parse_message(raw).is_err()); }
    let response = Envelope::success(7, json!({"body":"');evil(); //\n\u{2028}"}));
    let script = response_script(&response).unwrap();
    let value: serde_json::Value = serde_json::from_str(script.strip_prefix("window.__ossResolve(").unwrap().strip_suffix(");").unwrap()).unwrap();
    assert_eq!(value["id"], 7);
    assert_eq!(value["value"]["body"], "');evil(); //\n\u{2028}");
    assert_eq!(value["ok"], true);
    assert!(value["error"].is_null());
}

#[test]
fn preferences_cannot_be_a_second_token_store() {
    assert!(validate_prefs(&json!({"sort":"stars","pageSize":30,"filters":{"archived":false}})).is_ok());
    for prefs in [json!({"githubToken":"secret"}), json!({"nested":{"access_token":"secret"}}), json!({"authorization":"secret"}), json!({"github":"secret"}), json!([1,2])] { assert!(validate_prefs(&prefs).is_err()); }
}

#[test]
fn window_geometry_uses_work_area_negative_coordinates_and_dpi() {
    let work = WorkArea { x: -1920, y: 0, width: 1920, height: 1040 };
    let g = centered(work, 1.0, (16, 39));
    assert_eq!((g.width, g.height), (1336, 919));
    assert_eq!((g.x, g.y), (-1628, 60));
    let small = WorkArea { x: 40, y: 24, width: 800, height: 560 };
    let g = centered(small, 2.0, (32, 78));
    assert!(g.x >= small.x && g.y >= small.y);
    assert!(g.width <= small.width && g.height <= small.height);
    assert!(g.x + g.width as i32 <= small.x + small.width as i32);
    assert!(g.y + g.height as i32 <= small.y + small.height as i32);
}
