//! One-use loopback handoff. Tokens are never written to files or the launch URL.
use crate::store::Tokens;
use base64::{engine::general_purpose::STANDARD, Engine};
use rand::RngCore;
use std::{io::{Read, Write}, net::TcpListener, sync::{Arc, atomic::{AtomicBool, Ordering}}, time::{Duration, Instant}};

pub struct Handoff { pub url: String, stop: Arc<AtomicBool> }
impl Handoff { pub fn cancel(&self) { self.stop.store(true, Ordering::Relaxed); } }

fn page(tokens: &Tokens) -> Result<String, String> {
    let encoded = STANDARD.encode(serde_json::to_vec(tokens).map_err(|_| "无法准备浏览器令牌")?);
    // Base64 prevents credentials from ending the script element or injecting markup.
    let bootstrap = format!("<script>window.__OSS_BROWSER_TOKENS__=JSON.parse(new TextDecoder().decode(Uint8Array.from(atob('{}'),c=>c.charCodeAt(0))));document.currentScript.remove();</script>", encoded);
    Ok(include_str!("../../web/index.html").replacen("<script>", &format!("{}<script>", bootstrap), 1))
}

fn allowed(request: &str, host: &str, path: &str) -> bool {
    let mut lines = request.split("\r\n");
    if lines.next() != Some(format!("GET {} HTTP/1.1", path).as_str()) { return false; }
    let mut hosts = 0;
    for line in lines.take_while(|line| !line.is_empty()) {
        let Some((key, value)) = line.split_once(':') else { return false; };
        let value = value.trim();
        if key.eq_ignore_ascii_case("host") { if value != host { return false; } hosts += 1; }
        if key.eq_ignore_ascii_case("origin") { return false; }
        if key.eq_ignore_ascii_case("sec-fetch-site") && value != "none" { return false; }
        if key.eq_ignore_ascii_case("sec-fetch-dest") && value != "document" { return false; }
        if key.eq_ignore_ascii_case("sec-fetch-mode") && value != "navigate" { return false; }
    }
    hosts == 1
}

pub fn start(tokens: Tokens) -> Result<Handoff, String> {
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|_| "无法创建本机浏览器入口")?;
    listener.set_nonblocking(true).map_err(|_| "无法配置本机浏览器入口")?;
    let host = listener.local_addr().map_err(|_| "无法读取本机端口")?.to_string();
    let mut random = [0u8; 32]; rand::rngs::OsRng.fill_bytes(&mut random);
    let path = format!("/{}/index.html", random.iter().map(|b| format!("{:02x}", b)).collect::<String>());
    let url = format!("http://{}{}", host, path);
    let html = page(&tokens)?;
    let stop = Arc::new(AtomicBool::new(false)); let cancel = stop.clone();
    std::thread::Builder::new().name("browser-handoff".into()).spawn(move || {
        let deadline = Instant::now() + Duration::from_secs(90);
        while Instant::now() < deadline && !cancel.load(Ordering::Relaxed) {
            let (mut stream, _) = match listener.accept() {
                Ok(pair) => pair,
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => { std::thread::sleep(Duration::from_millis(25)); continue; }
                Err(_) => break,
            };
            if stream.set_nonblocking(false).is_err() { continue; }
            if stream.set_read_timeout(Some(Duration::from_secs(2))).is_err() || stream.set_write_timeout(Some(Duration::from_secs(5))).is_err() { continue; }
            let mut request = Vec::new(); let mut buf = [0u8; 1024];
            let read_deadline = Instant::now() + Duration::from_secs(2);
            while request.len() < 8192 && Instant::now() < read_deadline {
                match stream.read(&mut buf) { Ok(0) | Err(_) => break, Ok(n) => request.extend_from_slice(&buf[..n]) }
                if request.windows(4).any(|s| s == b"\r\n\r\n") { break; }
            }
            let ok = request.len() <= 8192 && request.ends_with(b"\r\n\r\n") && std::str::from_utf8(&request).map(|s| allowed(s, &host, &path)).unwrap_or(false);
            if !ok { let _ = stream.write_all(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"); continue; }
            let headers = format!("HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nX-Content-Type-Options: nosniff\r\nX-Frame-Options: DENY\r\nContent-Security-Policy: frame-ancestors 'none'; object-src 'none'; base-uri 'none'\r\nConnection: close\r\n\r\n", html.len());
            let _ = stream.write_all(headers.as_bytes()).and_then(|_| stream.write_all(html.as_bytes()));
            break; // Credentials are served at most once, then listener and HTML are dropped.
        }
    }).map_err(|_| "无法启动浏览器交接线程")?;
    Ok(Handoff { url, stop })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_other_origins_hosts_paths_and_methods() {
        let req = "GET /nonce/index.html HTTP/1.1\r\nHost: 127.0.0.1:1234\r\nSec-Fetch-Site: none\r\nSec-Fetch-Dest: document\r\n\r\n";
        assert!(allowed(req,"127.0.0.1:1234","/nonce/index.html"));
        for bad in [req.replace("none","cross-site"), req.replace("document","iframe"), req.replace("GET","POST"), req.replace("/nonce/","/other/"),req.replace("Host: 127.0.0.1:1234","Host: evil.test"),req.replace("\r\n\r\n","\r\nOrigin: https://evil.test\r\n\r\n")] {
            assert!(!allowed(&bad,"127.0.0.1:1234","/nonce/index.html"));
        }
    }
    #[test]
    fn credentials_are_encoded_not_interpolated_as_markup() {
        let tokens = Tokens { github: "</script><script>bad()</script>".into(), gitee: "example-secret".into() };
        let html = page(&tokens).unwrap();
        assert!(!html.contains(&tokens.github)); assert!(!html.contains(&tokens.gitee));
        assert!(html.contains("window.__OSS_BROWSER_TOKENS__=JSON.parse(new TextDecoder()"));
    }
    #[test]
    fn serves_once_and_does_not_consume_on_wrong_path() {
        use std::net::TcpStream;
        let handoff = start(Tokens { github: "handoff-test".into(), gitee: String::new() }).unwrap();
        let url = url::Url::parse(&handoff.url).unwrap();
        assert!(!handoff.url.contains("handoff-test"));
        let host = format!("127.0.0.1:{}", url.port().unwrap());
        let fetch = |path: &str| {
            let mut connection = TcpStream::connect(&host).unwrap();
            connection.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            write!(connection, "GET {} HTTP/1.1\r\nHost: {}\r\nSec-Fetch-Site: none\r\nSec-Fetch-Dest: document\r\n\r\n", path, host).unwrap();
            let mut response = String::new();
            connection.read_to_string(&mut response).unwrap();
            response
        };
        assert!(fetch("/wrong").starts_with("HTTP/1.1 403"));
        let response = fetch(url.path());
        assert!(response.starts_with("HTTP/1.1 200"));
        assert!(response.contains("Cache-Control: no-store"));
        assert!(response.contains("window.__OSS_BROWSER_TOKENS__="));
        std::thread::sleep(Duration::from_millis(100));
        assert!(TcpStream::connect(&host).is_err());
    }
}
