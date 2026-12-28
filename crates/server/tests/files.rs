//! What the service hands out without an account: the app, the map files, links for bike computers.

mod common;
use common::{Browser, Server};
use reqwest::Method;

const GPX: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<gpx version="1.1" creator="test" xmlns="http://www.topografix.com/GPX/1/1"><trk><name>Runde</name><trkseg>
<trkpt lat="51.83" lon="10.78"><ele>240</ele></trkpt><trkpt lat="51.84" lon="10.79"/></trkseg></trk></gpx>"#;

async fn share(b: &Browser, body: &str) -> reqwest::Response {
    b.request(Method::POST, "/api/shared-links")
        .header("content-type", "application/gpx+xml")
        .body(body.to_string())
        .send()
        .await
        .unwrap()
}

#[tokio::test]
async fn the_app_opens_at_every_address_but_missing_files_stay_missing() {
    let s = Server::start().await;
    let b = s.browser();
    for path in ["/", "/account", "/routes/12"] {
        let r = b.request(Method::GET, path).send().await.unwrap();
        assert_eq!(r.status(), 200, "{path}");
        assert_eq!(r.headers()["cache-control"], "no-cache");
        assert!(
            r.headers()["content-security-policy"]
                .to_str()
                .unwrap()
                .contains("frame-ancestors 'none'")
        );
        assert_eq!(r.headers()["x-content-type-options"], "nosniff");
        assert!(r.text().await.unwrap().contains("<title>app</title>"));
    }
    let r = b
        .request(Method::GET, "/assets/main-abc.js")
        .send()
        .await
        .unwrap();
    assert!(
        r.headers()["cache-control"]
            .to_str()
            .unwrap()
            .contains("immutable")
    );
    let r = b
        .request(Method::GET, "/assets/router.wasm")
        .send()
        .await
        .unwrap();
    assert_eq!(r.headers()["content-type"], "application/wasm");
    for path in [
        "/assets/gone.js",
        "/data/map/gone.pmtiles",
        "/api/unknown",
        "/data/",
    ] {
        assert_eq!(b.get(path).await.0, 404, "{path}");
    }
}

#[tokio::test]
async fn map_files_come_in_ranges() {
    let s = Server::start().await;
    let content: Vec<u8> = (0..3_000_000u32).map(|i| (i % 251) as u8).collect();
    std::fs::write(s.dir.join("data/map/detail-33-21.pmtiles"), &content).unwrap();
    std::fs::write(s.dir.join("data/search/places.idx.gz"), b"\x1f\x8bxx").unwrap();
    let b = s.browser();
    let get = |range: &'static str| {
        b.request(Method::GET, "/data/map/detail-33-21.pmtiles")
            .header("range", range)
            .send()
    };
    let r = get("bytes=1048570-1048590").await.unwrap();
    assert_eq!(r.status(), 206);
    assert_eq!(
        r.headers()["content-range"],
        "bytes 1048570-1048590/3000000"
    );
    assert_eq!(r.headers()["accept-ranges"], "bytes");
    let etag = r.headers()["etag"].clone();
    assert_eq!(r.bytes().await.unwrap(), &content[1048570..=1048590]);
    let r = get("bytes=-5").await.unwrap();
    assert_eq!(r.bytes().await.unwrap(), &content[2_999_995..]);
    let r = get("bytes=2999990-").await.unwrap();
    assert_eq!(r.bytes().await.unwrap().len(), 10);
    let r = get("bytes=3000000-").await.unwrap();
    assert_eq!(r.status(), 416);
    assert_eq!(r.headers()["content-range"], "bytes */3000000");
    let r = b
        .request(Method::GET, "/data/map/detail-33-21.pmtiles")
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 200);
    assert_eq!(r.headers()["content-length"], "3000000");
    assert_eq!(r.bytes().await.unwrap(), content);
    let r = b
        .request(Method::HEAD, "/data/map/detail-33-21.pmtiles")
        .send()
        .await
        .unwrap();
    assert_eq!(
        (
            r.status().as_u16(),
            r.headers()["content-length"].to_str().unwrap()
        ),
        (200, "3000000")
    );
    let r = b
        .request(Method::GET, "/data/map/detail-33-21.pmtiles")
        .header("if-none-match", etag)
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 304);
    // The browser unpacks the search files itself.
    let r = b
        .request(Method::GET, "/data/search/places.idx.gz")
        .send()
        .await
        .unwrap();
    assert_eq!(r.headers()["content-type"], "application/octet-stream");
    assert!(r.headers().get("content-encoding").is_none());
}

#[tokio::test]
async fn nothing_outside_the_data_folder_is_reachable() {
    let s = Server::start().await;
    std::fs::write(s.dir.join("secret.txt"), "no").unwrap();
    std::fs::write(s.dir.join("data/.hidden"), "no").unwrap();
    std::os::unix::fs::symlink(s.dir.join("secret.txt"), s.dir.join("data/link.txt")).unwrap();
    for path in [
        "/data/..%2fsecret.txt",
        "/data/%2e%2e/secret.txt",
        "/data/.hidden",
        "/data//etc/passwd",
        "/data/link.txt",
        "/..%2fsecret.txt",
    ] {
        // Written by hand: a client library would tidy the address up.
        use std::io::{Read, Write};
        let mut c = std::net::TcpStream::connect(("127.0.0.1", s.port)).unwrap();
        write!(
            c,
            "GET {path} HTTP/1.1\r\nHost: localhost:{}\r\nConnection: close\r\n\r\n",
            s.port
        )
        .unwrap();
        let mut answer = String::new();
        c.read_to_string(&mut answer).unwrap();
        assert!(
            answer.starts_with("HTTP/1.1 404") || answer.starts_with("HTTP/1.1 400"),
            "{path}: {answer}"
        );
    }
}

#[tokio::test]
async fn a_link_for_the_bike_computer() {
    let s = Server::start().await;
    let b = s.browser();
    let r = share(&b, GPX).await;
    assert_eq!(r.status(), 201);
    let v: serde_json::Value = r.json().await.unwrap();
    let url = v["url"].as_str().unwrap();
    assert!(
        url.starts_with(&format!("{}/l/", s.url)) && url.ends_with(".gpx"),
        "{url}"
    );
    assert!(v["expires_at"].as_str().unwrap().ends_with('Z'));
    let r = reqwest::get(url).await.unwrap();
    assert_eq!(r.status(), 200);
    assert_eq!(r.headers()["content-type"], "application/gpx+xml");
    assert!(
        r.headers()["content-disposition"]
            .to_str()
            .unwrap()
            .starts_with("attachment")
    );
    assert_eq!(r.headers()["cache-control"], "private, no-store");
    assert_eq!(r.text().await.unwrap(), GPX);
    // The database does not know the address.
    let token = url
        .rsplit('/')
        .next()
        .unwrap()
        .trim_end_matches(".gpx")
        .to_string();
    let hash: String = sqlx::query_scalar("SELECT token_hash FROM shared_links")
        .fetch_one(&s.db)
        .await
        .unwrap();
    assert_ne!(hash, token);
    // After 30 days it is gone.
    sqlx::query("UPDATE shared_links SET expires_at = UTC_TIMESTAMP() - INTERVAL 1 SECOND")
        .execute(&s.db)
        .await
        .unwrap();
    assert_eq!(reqwest::get(url).await.unwrap().status(), 404);
}

#[tokio::test]
async fn links_only_carry_routes() {
    let s = Server::start().await;
    let b = s.browser();
    for bad in [
        "",
        "hello",
        "<html><script>alert(1)</script></html>",
        r#"<!DOCTYPE gpx [<!ENTITY a "b">]><gpx><trk><trkseg><trkpt lat="1" lon="1"/><trkpt lat="1" lon="2"/></trkseg></trk></gpx>"#,
        r#"<gpx><trk><trkseg><trkpt lat="1" lon="1"/></trkseg></trk></gpx>"#,
        r#"<gpx><trk><trkseg><trkpt lat="91" lon="1"/><trkpt lat="1" lon="2"/></trkseg></trk></gpx>"#,
        r#"<gpx><trk><trkseg><trkpt lat="1" lon="1"/><trkpt lat="1" lon="2"/></trkseg></trk>"#,
    ] {
        let r = share(&b, bad).await;
        assert_eq!(r.status(), 400, "{bad}");
        let v: serde_json::Value = r.json().await.unwrap();
        assert!(v["error"].as_str().unwrap().len() > 10);
    }
    let r = share(&b, &format!("{GPX}{}", " ".repeat(5 * 1024 * 1024))).await;
    assert_eq!(r.status(), 413);
    // Another website cannot fill the storage through its visitors.
    let r = b
        .request(Method::POST, "/api/shared-links")
        .header("origin", "https://evil.example")
        .body(GPX)
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 403);
}

#[tokio::test]
async fn one_sender_cannot_create_endless_links() {
    let s = Server::start().await;
    let one = s.browser().from("198.51.100.7");
    for _ in 0..30 {
        assert_eq!(share(&one, GPX).await.status(), 201);
    }
    assert_eq!(share(&one, GPX).await.status(), 429);
    assert_eq!(
        share(&s.browser().from("198.51.100.8"), GPX).await.status(),
        201
    );
}

#[tokio::test]
async fn a_foreign_host_name_gets_no_api() {
    let s = Server::start().await;
    let r = s
        .browser()
        .request(Method::POST, "/api/shared-links")
        .header("host", "evil.example")
        .header("origin", "http://evil.example")
        .body(GPX)
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 421);
}
