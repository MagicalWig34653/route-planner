//! Map files from an S3 service, and pictures that move between database and S3 in both directions.

mod common;
use common::people::{Person, first_admin};
use common::s3::{self, Bucket};
use common::{Browser, Server};
use object_store::{ObjectStoreExt, path::Path};
use reqwest::Method;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::time::Duration;

async fn connect(admin: &Browser, bucket: &Bucket) {
    let (status, v) = admin
        .send(Method::PUT, "/api/admin/storage/s3", bucket.settings())
        .await;
    assert_eq!(status, 200, "{v}");
}

async fn storage(admin: &Browser) -> Value {
    admin.get("/api/admin/storage").await.1
}

/// Waits until `done` says so.
async fn until(admin: &Browser, what: &str, done: impl Fn(&Value) -> bool) -> Value {
    for _ in 0..200 {
        let v = storage(admin).await;
        if done(&v) {
            return v;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("{what}: {}", storage(admin).await);
}

/// Not compressible and different everywhere, so mixed up blocks are noticed.
fn content(seed: u64, size: usize) -> Vec<u8> {
    let mut x = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
    (0..size)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x as u8
        })
        .collect()
}

async fn range(b: &Browser, path: &str, range: &str) -> (u16, Vec<u8>) {
    let r = b
        .request(Method::GET, path)
        .header("range", range)
        .send()
        .await
        .unwrap();
    (r.status().as_u16(), r.bytes().await.unwrap().to_vec())
}

async fn setup(env: &[(&str, &str)]) -> (Server, Person, Bucket) {
    let s = Server::with(env).await;
    let mara = first_admin(&s).await;
    (s, mara, Bucket::new().await)
}

#[tokio::test]
async fn a_connection_is_tried_before_it_is_kept_and_its_key_stays_secret() {
    let (s, mara, bucket) = setup(&[]).await;
    let admin = &mara.browser;
    assert_eq!(storage(admin).await["s3"], Value::Null);
    for (field, wrong) in [
        ("secret_key", "wrong"),
        ("access_key", "nobody"),
        ("bucket", "not-there"),
        ("endpoint", "http://127.0.0.1:1"),
        ("endpoint", "http://s3.example.org"),
        ("endpoint", "ftp://127.0.0.1"),
        ("bucket", "../x"),
    ] {
        let mut settings = bucket.settings();
        settings[field] = json!(wrong);
        let (status, v) = admin
            .send(Method::PUT, "/api/admin/storage/s3", settings)
            .await;
        assert_eq!(status, 400, "{field} {wrong}: {v}");
        assert!(
            !v["error"].as_str().unwrap().contains(wrong),
            "no raw messages: {v}"
        );
    }
    assert_eq!(storage(admin).await["s3"], Value::Null);
    connect(admin, &bucket).await;
    let v = storage(admin).await;
    assert_eq!(v["s3"]["bucket"], json!(bucket.name));
    assert_eq!(v["s3"]["region"], json!(s3::REGION));
    assert!(!v.to_string().contains(s3::SECRET), "{v}");
    let sealed: Vec<u8> =
        sqlx::query_scalar("SELECT sealed FROM server_settings WHERE name = 's3_secret_key'")
            .fetch_one(&s.db)
            .await
            .unwrap();
    assert!(!String::from_utf8_lossy(&sealed).contains(s3::SECRET));
    assert!(
        bucket.names().await.is_empty(),
        "the trial leaves nothing behind"
    );
    // Without a new secret the stored one is used, but never for another place.
    let mut same = bucket.settings();
    same.as_object_mut().unwrap().remove("secret_key");
    assert_eq!(
        admin
            .send(Method::PUT, "/api/admin/storage/s3", same.clone())
            .await
            .0,
        200
    );
    same["endpoint"] = json!(s3::endpoint().replace("127.0.0.1", "localhost"));
    assert_eq!(
        admin
            .send(Method::PUT, "/api/admin/storage/s3", same)
            .await
            .0,
        400
    );
    assert_eq!(
        admin
            .send(Method::DELETE, "/api/admin/storage/s3", Value::Null)
            .await
            .0,
        200
    );
    assert_eq!(storage(admin).await["s3"], Value::Null);
}

#[tokio::test]
async fn map_files_come_from_s3_once_they_are_there() {
    let (s, mara, bucket) = setup(&[("ROUTE_PLANNER_CACHE_MB", "3")]).await;
    let admin = &mara.browser;
    let big = content(1, 9 * 1024 * 1024 + 123);
    let small = content(2, 5000);
    std::fs::write(s.dir.join("data/map/overview.pmtiles"), &big).unwrap();
    std::fs::write(s.dir.join("data/search/places.idx.gz"), &small).unwrap();
    std::fs::write(s.dir.join("data/manifest.json"), r#"{"version":"one"}"#).unwrap();
    assert_eq!(
        admin
            .post("/api/admin/storage/map", json!({"source": "s3"}))
            .await
            .0,
        400,
        "no connection yet"
    );
    connect(admin, &bucket).await;
    assert_eq!(
        admin
            .post("/api/admin/storage/map", json!({"source": "s3"}))
            .await
            .0,
        400,
        "nothing there yet"
    );
    let v = storage(admin).await;
    assert_eq!(
        (&v["map"]["source"], &v["map"]["version"]),
        (&json!("folder"), &json!("one")),
        "{v}"
    );

    admin.ok("/api/admin/storage/map/copy", json!({})).await;
    let v = until(admin, "copied", |v| v["map"]["copy"]["state"] == "done").await;
    assert_eq!(v["map"]["copy"]["files"], 3, "{v}");
    assert_eq!(
        v["map"]["copy"]["total_bytes"],
        v["map"]["copy"]["done_bytes"]
    );
    assert_eq!(
        bucket.names().await,
        [
            "map-data/manifest.json",
            "map-data/map/overview.pmtiles",
            "map-data/search/places.idx.gz"
        ]
    );
    admin
        .ok("/api/admin/storage/map", json!({"source": "s3"}))
        .await;
    for path in [
        "map/overview.pmtiles",
        "search/places.idx.gz",
        "manifest.json",
    ] {
        std::fs::remove_file(s.dir.join("data").join(path)).unwrap();
    }

    let b = s.browser();
    let path = "/data/map/overview.pmtiles";
    let (status, part) = range(&b, path, "bytes=1048000-3200000").await;
    assert_eq!(status, 206);
    assert!(part == big[1_048_000..=3_200_000]);
    let (_, end) = range(&b, path, "bytes=-10").await;
    assert_eq!(end, big[big.len() - 10..]);
    let r = b.request(Method::GET, path).send().await.unwrap();
    let etag = r.headers()["etag"].to_str().unwrap().to_string();
    assert!(
        r.bytes().await.unwrap() == big,
        "the whole file, more than fits into the cache"
    );
    let r = b
        .request(Method::GET, path)
        .header("if-none-match", etag)
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 304);
    let head = b.request(Method::HEAD, path).send().await.unwrap();
    assert_eq!(
        head.headers()["content-length"],
        big.len().to_string().as_str()
    );
    assert_eq!(b.get("/data/map/gone.pmtiles").await.0, 404);
    assert_eq!(b.get("/data/manifest.json").await.1["version"], "one");

    let cached: u64 = std::fs::read_dir(s.dir.join("cache"))
        .unwrap()
        .map(|f| f.unwrap().metadata().unwrap().len())
        .sum();
    assert!(cached > 0 && cached <= 3 * 1024 * 1024, "{cached}");
    // Back to the folder only when something is there.
    assert_eq!(
        admin
            .post("/api/admin/storage/map", json!({"source": "folder"}))
            .await
            .0,
        400
    );
    assert_eq!(
        admin
            .send(Method::DELETE, "/api/admin/storage/s3", Value::Null)
            .await
            .0,
        400,
        "in use"
    );
}

#[tokio::test]
async fn blocks_are_kept_and_a_new_version_is_never_mixed_with_the_old_one() {
    let (mut s, mara, bucket) = setup(&[]).await;
    let (old, new) = (content(3, 3 * 1024 * 1024), content(4, 3 * 1024 * 1024));
    bucket
        .put("map-data/manifest.json", br#"{"version":"one"}"#.to_vec())
        .await;
    bucket.put("map-data/roads/E5_N50.rd5", old.clone()).await;
    connect(&mara.browser, &bucket).await;
    mara.browser
        .ok("/api/admin/storage/map", json!({"source": "s3"}))
        .await;
    let b = s.browser();
    let path = "/data/roads/E5_N50.rd5";
    assert!(range(&b, path, "bytes=0-2000000").await.1 == old[..=2_000_000]);
    // Gone from S3, but known here.
    bucket
        .store
        .delete(&Path::from("map-data/roads/E5_N50.rd5"))
        .await
        .unwrap();
    assert!(range(&b, path, "bytes=500-1500000").await.1 == old[500..=1_500_000]);
    // Replaced: whoever asks after a restart gets the new file only, although old blocks are still on the disk.
    bucket.put("map-data/roads/E5_N50.rd5", new.clone()).await;
    let r = b
        .request(Method::GET, path)
        .header("range", "bytes=2500000-2600000")
        .send()
        .await;
    let mixed = match r {
        Ok(r) if r.status() == 206 => r
            .bytes()
            .await
            .is_ok_and(|b| b == new[2_500_000..=2_600_000]),
        _ => false,
    };
    assert!(!mixed, "the old size and version were promised");
    s.restart(&[]).await;
    assert!(range(&s.browser(), path, "bytes=0-2999999").await.1 == new[..=2_999_999]);
}

#[tokio::test]
async fn files_can_be_brought_to_s3_from_the_command_line() {
    let (s, mara, bucket) = setup(&[]).await;
    std::fs::write(s.dir.join("data/manifest.json"), r#"{"version":"cli"}"#).unwrap();
    let (ok, out) = s.cli(&["data", "push"]);
    assert!(!ok && out.contains("S3"), "{out}");
    connect(&mara.browser, &bucket).await;
    let (ok, out) = s.cli(&["data", "push"]);
    assert!(ok, "{out}");
    assert_eq!(bucket.names().await, ["map-data/manifest.json"]);
}

async fn add_pictures(s: &Server, count: u64) {
    for i in 0..count {
        let picture = content(i + 10, 20_000 + i as usize);
        sqlx::query("INSERT INTO pictures (user_id, content_type, size, sha256, store, content, created_at) VALUES (1, 'image/webp', ?, ?, 'database', ?, UTC_TIMESTAMP())")
            .bind(picture.len() as u32)
            .bind(hex(&Sha256::digest(&picture)))
            .bind(&picture)
            .execute(&s.db)
            .await
            .unwrap();
    }
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02x}")).collect()
}

fn all_in(store: &'static str, count: u64) -> impl Fn(&Value) -> bool {
    move |v| v["pictures"][store]["count"] == json!(count) && v["pictures"]["left"] == 0
}

#[tokio::test]
async fn pictures_move_to_s3_and_back_without_a_loss() {
    let (mut s, mara, bucket) = setup(&[]).await;
    let admin = mara.browser.clone();
    add_pictures(&s, 40).await;
    let v = storage(&admin).await;
    assert_eq!(
        (&v["pictures"]["store"], &v["pictures"]["database"]["count"]),
        (&json!("database"), &json!(40)),
        "{v}"
    );
    assert_eq!(
        admin
            .post("/api/admin/storage/pictures", json!({"store": "s3"}))
            .await
            .0,
        400,
        "no connection yet"
    );
    connect(&admin, &bucket).await;

    // Paused first: nothing moves until it goes on.
    admin
        .ok("/api/admin/storage/pictures/pause", json!({"paused": true}))
        .await;
    admin
        .ok("/api/admin/storage/pictures", json!({"store": "s3"}))
        .await;
    tokio::time::sleep(Duration::from_millis(400)).await;
    let v = storage(&admin).await;
    assert_eq!(
        (&v["pictures"]["left"], &v["pictures"]["is_paused"]),
        (&json!(40), &json!(true)),
        "{v}"
    );
    admin
        .ok(
            "/api/admin/storage/pictures/pause",
            json!({"paused": false}),
        )
        .await;
    // Interrupted in the middle, it goes on by itself.
    until(&admin, "started", |v| v["pictures"]["left"] != 40).await;
    s.restart(&[]).await;
    until(&admin, "all in S3", all_in("s3", 40)).await;
    let empty: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM pictures WHERE content IS NULL AND store = 's3'")
            .fetch_one(&s.db)
            .await
            .unwrap();
    assert_eq!(empty, 40);

    // The connection stays as long as pictures need it.
    let other = Bucket::new().await;
    assert_eq!(
        admin
            .send(Method::PUT, "/api/admin/storage/s3", other.settings())
            .await
            .0,
        400
    );
    assert_eq!(
        admin
            .send(Method::DELETE, "/api/admin/storage/s3", Value::Null)
            .await
            .0,
        400
    );

    admin
        .ok("/api/admin/storage/pictures", json!({"store": "database"}))
        .await;
    until(&admin, "all in the database", all_in("database", 40)).await;
    let back: Vec<(u64, Vec<u8>)> = sqlx::query_as("SELECT id, content FROM pictures ORDER BY id")
        .fetch_all(&s.db)
        .await
        .unwrap();
    for (i, (_, picture)) in back.iter().enumerate() {
        assert!(*picture == content(i as u64 + 10, 20_000 + i));
    }
    // What the interruption left behind was noted before it was sent, and goes after an hour.
    let noted: Vec<String> = sqlx::query_scalar("SELECT object_key FROM picture_leftovers")
        .fetch_all(&s.db)
        .await
        .unwrap();
    assert!(bucket.names().await.iter().all(|n| noted.contains(n)));
    sqlx::query("UPDATE picture_leftovers SET remove_after = UTC_TIMESTAMP()")
        .execute(&s.db)
        .await
        .unwrap();
    admin
        .ok(
            "/api/admin/storage/pictures/pause",
            json!({"paused": false}),
        )
        .await;
    for _ in 0..100 {
        if bucket.names().await.is_empty() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("left behind in S3: {:?}", bucket.names().await);
}

#[tokio::test]
async fn a_damaged_picture_is_reported_and_not_taken_over() {
    let (s, mara, bucket) = setup(&[]).await;
    let admin = &mara.browser;
    add_pictures(&s, 3).await;
    connect(admin, &bucket).await;
    admin
        .ok("/api/admin/storage/pictures", json!({"store": "s3"}))
        .await;
    until(admin, "all in S3", all_in("s3", 3)).await;
    let key: String = sqlx::query_scalar("SELECT object_key FROM pictures WHERE id = 2")
        .fetch_one(&s.db)
        .await
        .unwrap();
    bucket.put(&key, b"something else".to_vec()).await;
    admin
        .ok("/api/admin/storage/pictures", json!({"store": "database"}))
        .await;
    let v = until(admin, "the good ones", |v| {
        v["pictures"]["left"] == 1 && v["pictures"]["problems"] == 1
    })
    .await;
    assert_eq!(v["pictures"]["database"]["count"], 2, "{v}");
    let (store, content): (String, Option<Vec<u8>>) =
        sqlx::query_as("SELECT store, content FROM pictures WHERE id = 2")
            .fetch_one(&s.db)
            .await
            .unwrap();
    assert_eq!((store.as_str(), content), ("s3", None));
    assert!(
        bucket.names().await.contains(&key),
        "what is there stays there"
    );
}

#[tokio::test]
async fn nothing_of_a_deleted_account_stays_in_s3() {
    let (s, mara, bucket) = setup(&[]).await;
    let mut tom = common::people::invited(&s, &mara, "Tom", "tom@example.org").await;
    add_pictures(&s, 2).await;
    sqlx::query("UPDATE pictures SET user_id = (SELECT id FROM users WHERE name = 'Tom')")
        .execute(&s.db)
        .await
        .unwrap();
    connect(&mara.browser, &bucket).await;
    mara.browser
        .ok("/api/admin/storage/pictures", json!({"store": "s3"}))
        .await;
    until(&mara.browser, "in S3", all_in("s3", 2)).await;
    tom.passkey.sign_in(&tom.browser).await;
    assert_eq!(
        tom.browser
            .send(Method::DELETE, "/api/account", json!({"confirm": true}))
            .await
            .0,
        200
    );
    for _ in 0..100 {
        if bucket.names().await.is_empty() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("left behind in S3: {:?}", bucket.names().await);
}

#[tokio::test]
async fn storage_is_for_confirmed_admins() {
    let (s, mara, _) = setup(&[]).await;
    let tom = common::people::invited(&s, &mara, "Tom", "tom@example.org").await;
    sqlx::query("UPDATE sessions SET confirmed_at = UTC_TIMESTAMP() - INTERVAL 1 HOUR")
        .execute(&s.db)
        .await
        .unwrap();
    for (method, path) in [
        (Method::GET, "/api/admin/storage"),
        (Method::PUT, "/api/admin/storage/s3"),
        (Method::DELETE, "/api/admin/storage/s3"),
        (Method::POST, "/api/admin/storage/map"),
        (Method::POST, "/api/admin/storage/map/copy"),
        (Method::POST, "/api/admin/storage/pictures"),
        (Method::POST, "/api/admin/storage/pictures/pause"),
    ] {
        let body = if method == Method::GET {
            Value::Null
        } else {
            json!({})
        };
        assert_eq!(
            s.browser().send(method.clone(), path, body.clone()).await.0,
            401,
            "{path}"
        );
        assert_eq!(
            tom.browser.send(method.clone(), path, body.clone()).await.0,
            403,
            "{path}"
        );
        if method != Method::GET {
            let (status, v) = mara.browser.send(method, path, body).await;
            assert_eq!(
                (status.as_u16(), &v["code"]),
                (403, &json!("confirm_identity")),
                "{path}"
            );
        }
    }
}

#[tokio::test]
async fn admins_see_month_by_month_how_much_is_stored_and_where() {
    let (mut s, mara, bucket) = setup(&[]).await;
    let admin = &mara.browser;
    let overview = async || admin.get("/api/admin/overview").await.1["storage"].clone();
    std::fs::write(s.dir.join("data/map/overview.pmtiles"), content(1, 700_000)).unwrap();
    std::fs::write(s.dir.join("data/manifest.json"), "{}").unwrap();
    let v = overview().await;
    let maps = v["map_bytes"].as_u64().unwrap();
    let database = v["database_bytes"].as_u64().unwrap();
    assert!(maps >= 700_000 && database > 0, "{v}");
    assert_eq!(v["months"].as_array().unwrap().len(), 1, "{v}");
    assert_eq!(v["months"][0]["server_bytes"], json!(maps + database));
    assert_eq!(v["months"][0]["s3_bytes"], json!(0));

    // What is in S3 counts there: maps and pictures.
    connect(admin, &bucket).await;
    admin.ok("/api/admin/storage/map/copy", Value::Null).await;
    until(admin, "copied", |v| v["map"]["copy"]["state"] == "done").await;
    sqlx::query(
        "INSERT INTO pictures (user_id, content_type, size, sha256, store, object_key, created_at) \
         SELECT id, 'image/jpeg', 1234, '', 's3', 'pictures/x', UTC_TIMESTAMP() FROM users",
    )
    .execute(&s.db)
    .await
    .unwrap();
    let v = overview().await;
    assert_eq!(v["months"][0]["s3_bytes"], json!(maps + 1234), "{v}");
    assert_eq!(v["map_bytes"], json!(maps), "the same maps, only once");

    // An S3 service that does not answer changes nothing about what was measured; a month that is over stays.
    for sql in [
        "UPDATE server_settings SET value = REGEXP_REPLACE(value, ':[0-9]+\"', ':1\"') WHERE name = 's3'",
        "INSERT INTO storage_use SELECT '2026-01', kind, 5 FROM storage_use",
    ] {
        sqlx::query(sql).execute(&s.db).await.unwrap();
    }
    s.restart(&[]).await;
    let v = overview().await;
    assert_eq!(v["months"][0]["s3_bytes"], json!(maps + 1234), "{v}");
    assert_eq!(
        v["months"][1],
        json!({"month": "2026-01", "server_bytes": 10, "s3_bytes": 10})
    );
}
