//! Keeping routes: save, find, sort into folders, change on two devices, take along, delete. Only for their owner.

mod common;
use common::Server;
use common::drawings::{loop_of, opened};
use common::people::{Person, first_admin, invited};
use common::s3::Bucket;
use reqwest::Method;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::io::Read;
use std::time::Duration;

const FILE: &str = "<?xml version='1.0'?>\n<gpx xmlns=\"http://www.topografix.com/GPX/1/1\"><trk><trkseg>\n<trkpt lat=\"52.00\" lon=\"9.0\"/> <trkpt lat='52.00' lon='9.1'/></trkseg></trk></gpx>\n";

async fn save(p: &Person, drawing: Value) -> u64 {
    p.browser.ok("/api/routes", drawing).await["id"]
        .as_u64()
        .unwrap()
}

async fn list(p: &Person) -> Value {
    let (status, v) = p.browser.get("/api/routes").await;
    assert_eq!(status, 200, "{v}");
    v
}

/// Name and content of every file in the download of all routes.
async fn export(p: &Person) -> BTreeMap<String, String> {
    let r = p
        .browser
        .request(Method::GET, "/api/account/export")
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 200);
    assert_eq!(r.headers()["content-type"], "application/zip");
    let content = r.bytes().await.unwrap().to_vec();
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(content)).unwrap();
    (0..zip.len())
        .map(|i| {
            let mut file = zip.by_index(i).unwrap();
            let mut text = String::new();
            file.read_to_string(&mut text).unwrap();
            (file.name().unwrap().into_owned(), text)
        })
        .collect()
}

fn jpeg(filling: u8) -> Vec<u8> {
    [
        &[0xff, 0xd8, 0xff, 0xe0][..],
        &[filling; 3000],
        &[0xff, 0xd9],
    ]
    .concat()
}

async fn send_picture(p: &Person, route: u64, content: Vec<u8>) -> u16 {
    let r = p
        .browser
        .request(Method::PUT, &format!("/api/routes/{route}/picture"))
        .header("content-type", "image/jpeg")
        .body(content)
        .send()
        .await
        .unwrap();
    r.status().as_u16()
}

async fn picture(p: &Person, route: u64) -> (u16, String, Vec<u8>) {
    let r = p
        .browser
        .request(Method::GET, &format!("/api/routes/{route}/picture"))
        .send()
        .await
        .unwrap();
    let kind = r
        .headers()
        .get("content-type")
        .map_or(String::new(), |v| v.to_str().unwrap().into());
    (r.status().as_u16(), kind, r.bytes().await.unwrap().to_vec())
}

#[tokio::test]
async fn a_saved_route_comes_back_exactly_with_its_figures() {
    let s = Server::start().await;
    let mara = first_admin(&s).await;
    assert_eq!(list(&mara).await, json!({"routes": [], "folders": []}));
    let sent = loop_of("Hasseröder Runde");
    let id = save(&mara, sent.clone()).await;
    let v = list(&mara).await;
    let route = &v["routes"][0];
    assert_eq!(route["id"], json!(id));
    assert_eq!(route["name"], "Hasseröder Runde");
    assert_eq!(
        (&route["bike"], &route["is_loop"], &route["folder_id"]),
        (&json!("gravel"), &json!(true), &Value::Null)
    );
    assert_eq!(
        route["length_m"], 2000,
        "measured by the service itself: {route}"
    );
    assert_eq!(
        route["surfaces"],
        json!({"asphalt": 1000, "rough": 0, "gravel": 1000, "unknown": 0})
    );
    assert_eq!(route["climb_m"], 11);
    assert_eq!(
        route["minutes"], 6,
        "1 km at 28 km/h, 1 km at 19 km/h, 11 m up"
    );
    assert_eq!(route["places"], json!(["Wernigerode", "Hasserode"]));
    assert_eq!(route["outline"][0], json!([10.78, 51.84]));
    assert_eq!(route["picture"], Value::Null);
    let (_, full) = mara.browser.get(&format!("/api/routes/{id}")).await;
    assert_eq!(full["plan"], sent["plan"]);
    assert_eq!(full["lines"], sent["lines"], "number for number");
    assert_eq!(full["version"], 1);
}

#[tokio::test]
async fn an_opened_file_stays_what_it_is() {
    let s = Server::start().await;
    let mara = first_admin(&s).await;
    let id = save(&mara, opened(FILE)).await;
    assert_eq!(export(&mara).await["Alte Runde.gpx"], FILE, "byte for byte");
    let (status, v) = mara
        .browser
        .send(
            Method::PATCH,
            &format!("/api/routes/{id}"),
            json!({"name": "Neue <Runde>"}),
        )
        .await;
    assert_eq!(status, 200, "{v}");
    let text = export(&mara).await["Neue Runde.gpx"].clone();
    assert!(text.contains("<name>Neue &lt;Runde&gt;</name>"), "{text}");
    assert!(
        text.contains("<trkpt lat=\"52.00\" lon=\"9.0\"><ele>80.00</ele></trkpt>"),
        "its own digits: {text}"
    );
    assert!(
        text.contains("<wpt lat=\"52.00\" lon=\"9.0\"><name>Bäcker &amp; Co</name></wpt>"),
        "{text}"
    );
    let (_, full) = mara.browser.get(&format!("/api/routes/{id}")).await;
    assert_eq!(full["plan"]["name"], "Neue <Runde>");
    assert_eq!(full["plan"]["original"]["name"], "Alte Runde");
}

#[tokio::test]
async fn two_devices_do_not_overwrite_each_other() {
    let s = Server::start().await;
    let mara = first_admin(&s).await;
    let id = save(&mara, loop_of("Runde")).await;
    let at = format!("/api/routes/{id}");
    let mut changed = loop_of("Runde am Abend");
    changed["version"] = json!(1);
    let (status, v) = mara.browser.send(Method::PUT, &at, changed.clone()).await;
    assert_eq!((status.as_u16(), &v["version"]), (200, &json!(2)), "{v}");
    changed["plan"]["name"] = json!("Vom Handy");
    let (status, v) = mara.browser.send(Method::PUT, &at, changed).await;
    assert_eq!(
        (status.as_u16(), &v["code"]),
        (409, &json!("changed_elsewhere")),
        "{v}"
    );
    assert_eq!(
        list(&mara).await["routes"][0]["name"],
        "Runde am Abend",
        "nothing is lost"
    );
}

#[tokio::test]
async fn folders_hold_routes_and_go_without_them() {
    let s = Server::start().await;
    let mara = first_admin(&s).await;
    let b = &mara.browser;
    let folder = b.ok("/api/folders", json!({"name": " Harz "})).await["id"].clone();
    let (status, v) = b.post("/api/folders", json!({"name": "harz"})).await;
    assert_eq!((status.as_u16(), &v["field"]), (400, &json!("name")), "{v}");
    assert_eq!(b.post("/api/folders", json!({"name": " "})).await.0, 400);
    let mut in_folder = loop_of("Eins");
    in_folder["folder_id"] = folder.clone();
    let one = save(&mara, in_folder).await;
    let two = save(&mara, loop_of("Zwei")).await;
    let (status, _) = b
        .send(
            Method::PATCH,
            "/api/routes",
            json!({"ids": [two], "folder_id": folder}),
        )
        .await;
    assert_eq!(status, 200);
    let v = list(&mara).await;
    assert_eq!(v["folders"], json!([{"id": folder, "name": "Harz"}]));
    assert!(
        v["routes"]
            .as_array()
            .unwrap()
            .iter()
            .all(|r| r["folder_id"] == folder),
        "{v}"
    );
    let at = format!("/api/folders/{folder}");
    assert_eq!(
        b.send(Method::PATCH, &at, json!({"name": "Harzrunden"}))
            .await
            .0,
        200
    );
    let (status, _) = b
        .send(
            Method::PATCH,
            "/api/routes",
            json!({"ids": [one], "folder_id": null}),
        )
        .await;
    assert_eq!(status, 200);
    assert_eq!(b.send(Method::DELETE, &at, Value::Null).await.0, 200);
    let v = list(&mara).await;
    assert_eq!(v["folders"], json!([]));
    assert_eq!(v["routes"].as_array().unwrap().len(), 2, "the routes stay");
    assert!(
        v["routes"]
            .as_array()
            .unwrap()
            .iter()
            .all(|r| r["folder_id"].is_null())
    );
}

#[tokio::test]
async fn nobody_else_gets_to_a_route_not_even_admins() {
    let s = Server::start().await;
    let mara = first_admin(&s).await;
    let tom = invited(&s, &mara, "Tom", "tom@example.org").await;
    let mine = save(&tom, loop_of("Toms Runde")).await;
    assert_eq!(send_picture(&tom, mine, jpeg(1)).await, 200);
    let folder = tom
        .browser
        .ok("/api/folders", json!({"name": "Privat"}))
        .await["id"]
        .clone();
    let hers = save(&mara, loop_of("Maras Runde")).await;
    let b = &mara.browser;
    let at = format!("/api/routes/{mine}");
    for (method, path, body) in [
        (Method::GET, at.clone(), Value::Null),
        (Method::GET, format!("{at}/picture"), Value::Null),
        (Method::PATCH, at.clone(), json!({"name": "x"})),
        (Method::PUT, at.clone(), {
            let mut d = loop_of("x");
            d["version"] = json!(1);
            d
        }),
        (
            Method::DELETE,
            "/api/routes".into(),
            json!({"ids": [hers, mine]}),
        ),
        (
            Method::PATCH,
            "/api/routes".into(),
            json!({"ids": [hers, mine], "folder_id": null}),
        ),
        (
            Method::PATCH,
            "/api/routes".into(),
            json!({"ids": [hers], "folder_id": folder}),
        ),
        (
            Method::PATCH,
            format!("/api/folders/{folder}"),
            json!({"name": "x"}),
        ),
        (
            Method::DELETE,
            format!("/api/folders/{folder}"),
            Value::Null,
        ),
        (Method::POST, "/api/routes".into(), {
            let mut d = loop_of("x");
            d["folder_id"] = folder.clone();
            d
        }),
    ] {
        let (status, v) = b.send(method.clone(), &path, body).await;
        assert_eq!(status, 404, "{method} {path}: {v}");
    }
    assert_eq!(send_picture(&mara, mine, jpeg(2)).await, 404);
    assert_eq!(list(&mara).await["routes"].as_array().unwrap().len(), 1);
    assert_eq!(list(&tom).await["routes"].as_array().unwrap().len(), 1);
    let stranger = s.browser();
    for path in ["/api/routes", &at, &format!("{at}/picture")] {
        assert_eq!(stranger.get(path).await.0, 401, "{path}");
    }
    assert_eq!(stranger.post("/api/routes", loop_of("x")).await.0, 401);
    // The overview for admins counts, but names nothing.
    let (_, v) = b.get("/api/admin/overview").await;
    assert_eq!(v["routes"], 2);
    assert!(!v.to_string().contains("Toms"), "{v}");
}

#[tokio::test]
async fn nonsense_is_not_kept() {
    let s = Server::start().await;
    let mara = first_admin(&s).await;
    let spoil = |what: fn(&mut Value)| {
        let mut d = loop_of("Runde");
        what(&mut d);
        d
    };
    let cases: Vec<(&str, Value)> = vec![
        ("no name", spoil(|d| d["plan"]["name"] = json!("  "))),
        (
            "long name",
            spoil(|d| d["plan"]["name"] = json!("x".repeat(101))),
        ),
        ("a missing line", spoil(|d| d["lines"] = json!([]))),
        (
            "a missing leg",
            spoil(|d| {
                d["plan"]["legs"].as_array_mut().unwrap().pop();
            }),
        ),
        (
            "one point",
            spoil(|d| {
                d["plan"]["points"].as_array_mut().unwrap().pop();
            }),
        ),
        (
            "not on earth",
            spoil(|d| d["lines"][0][1]["coordinates"][0][0] = json!(200.0)),
        ),
        (
            "a short line",
            spoil(|d| {
                d["lines"][0][1]["coordinates"]
                    .as_array_mut()
                    .unwrap()
                    .truncate(1);
            }),
        ),
        (
            "sections out of order",
            spoil(|d| {
                d["lines"][0][1]["sections"] = json!([
                {"start": 1, "surface": "asphalt", "bigRoad": false, "oneWay": false, "steps": false}]);
            }),
        ),
        (
            "another surface",
            spoil(|d| {
                d["lines"][0][1]["sections"][0]["surface"] = json!("lava");
            }),
        ),
        (
            "markup as digits",
            spoil(|d| {
                d["lines"][1][1]["verbatim"] = json!(["1\"/><x> 2 ", "51.84 10.78 "]);
            }),
        ),
        (
            "too few digits",
            spoil(|d| {
                d["lines"][1][1]["verbatim"] = json!(["51.84 10.78 "]);
            }),
        ),
        ("foreign fields", {
            let mut d = opened(FILE);
            d["plan"]["original"]["waypoints"][0]["fields"] = json!([["script", "x"]]);
            d
        }),
        ("a file that is none", {
            let mut d = opened("no gpx");
            d["plan"]["original"]["legs"] = json!(["x"]);
            d
        }),
        (
            "more places than sense",
            spoil(|d| d["places"] = json!(vec!["x"; 200])),
        ),
    ];
    for (what, drawing) in cases {
        let (status, v) = mara.browser.post("/api/routes", drawing).await;
        assert_eq!(status, 400, "{what}: {v}");
    }
    assert_eq!(list(&mara).await["routes"], json!([]));
    let id = save(&mara, loop_of("Runde")).await;
    for (what, content, expected) in [
        ("a page", b"<html></html>".to_vec(), 400),
        ("too big", [jpeg(1), vec![0; 400_000]].concat(), 413),
    ] {
        assert_eq!(send_picture(&mara, id, content).await, expected, "{what}");
    }
}

/// Whether the bucket comes to hold so many objects.
async fn holds(bucket: &Bucket, expected: usize) -> bool {
    for _ in 0..100 {
        if bucket.names().await.len() == expected {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    false
}

#[tokio::test]
async fn pictures_belong_to_their_route_wherever_they_are_kept() {
    let s = Server::start().await;
    let mara = first_admin(&s).await;
    let b = &mara.browser;
    let id = save(&mara, loop_of("Runde")).await;
    assert_eq!(picture(&mara, id).await.0, 404);
    assert_eq!(send_picture(&mara, id, jpeg(1)).await, 200);
    let first = list(&mara).await["routes"][0]["picture"].clone();
    assert!(first.is_string() || first.is_u64(), "{first}");
    let (status, kind, content) = picture(&mara, id).await;
    assert_eq!((status, kind.as_str()), (200, "image/jpeg"));
    assert!(content == jpeg(1));
    // A new one takes the place of the old one.
    assert_eq!(send_picture(&mara, id, jpeg(2)).await, 200);
    assert_ne!(list(&mara).await["routes"][0]["picture"], first);
    assert!(picture(&mara, id).await.2 == jpeg(2));
    let count = async || -> i64 {
        sqlx::query_scalar("SELECT COUNT(*) FROM pictures")
            .fetch_one(&s.db)
            .await
            .unwrap()
    };
    assert_eq!(count().await, 1);

    let bucket = Bucket::new().await;
    let (status, v) = b
        .send(Method::PUT, "/api/admin/storage/s3", bucket.settings())
        .await;
    assert_eq!(status, 200, "{v}");
    b.ok("/api/admin/storage/pictures", json!({"store": "s3"}))
        .await;
    for _ in 0..200 {
        if b.get("/api/admin/storage").await.1["pictures"]["s3"]["count"] == 1 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(picture(&mara, id).await.2 == jpeg(2), "after the move");
    // New ones follow by themselves, and nothing is left there of the old ones.
    assert_eq!(send_picture(&mara, id, jpeg(3)).await, 200);
    assert!(picture(&mara, id).await.2 == jpeg(3));
    assert!(holds(&bucket, 1).await, "{:?}", bucket.names().await);
    // Even if somebody else is still at the pictures in this moment.
    let mut other = s.db.acquire().await.unwrap();
    let taken: i64 =
        sqlx::query_scalar("SELECT GET_LOCK(CONCAT('route-planner pictures ', DATABASE()), 9)")
            .fetch_one(&mut *other)
            .await
            .unwrap();
    assert_eq!(taken, 1);
    let (status, _) = b
        .send(Method::DELETE, "/api/routes", json!({"ids": [id]}))
        .await;
    assert_eq!(status, 200);
    tokio::time::sleep(Duration::from_millis(500)).await;
    sqlx::query("DO RELEASE_LOCK(CONCAT('route-planner pictures ', DATABASE()))")
        .execute(&mut *other)
        .await
        .unwrap();
    assert!(holds(&bucket, 0).await, "{:?}", bucket.names().await);
    assert_eq!(count().await, 0);
    assert_eq!(list(&mara).await["routes"], json!([]));
}

#[tokio::test]
async fn a_new_picture_waits_for_the_move_of_the_old_one() {
    let s = Server::start().await;
    let mara = first_admin(&s).await;
    let id = save(&mara, loop_of("Runde")).await;
    assert_eq!(send_picture(&mara, id, jpeg(1)).await, 200);
    // Holds the old picture the way the move to S3 does.
    let mut moving = s.db.begin().await.unwrap();
    sqlx::query("UPDATE pictures SET has_problem = 1")
        .execute(&mut *moving)
        .await
        .unwrap();
    let (status, ()) = tokio::join!(send_picture(&mara, id, jpeg(2)), async {
        tokio::time::sleep(Duration::from_millis(500)).await;
        moving.commit().await.unwrap();
    });
    assert_eq!(status, 200);
    assert!(picture(&mara, id).await.2 == jpeg(2));
}

/// Whoever deletes something while its picture moves leaves nothing behind in S3.
#[tokio::test]
async fn a_picture_deleted_while_it_moves_is_removed_from_s3_too() {
    let s = Server::start().await;
    let mara = first_admin(&s).await;
    for what in ["route", "picture", "account"] {
        let tom = invited(&s, &mara, "Tom", &format!("{what}@example.org")).await;
        let id = save(&tom, loop_of("Runde")).await;
        assert_eq!(send_picture(&tom, id, jpeg(1)).await, 200);
        let mut moving = s.db.begin().await.unwrap();
        sqlx::query(
            "UPDATE pictures SET store = 's3', object_key = ?, content = NULL WHERE store = 'database'",
        )
        .bind(what)
        .execute(&mut *moving)
        .await
        .unwrap();
        let deleting = async {
            match what {
                "picture" => send_picture(&tom, id, jpeg(2)).await,
                "route" => {
                    let ids = json!({"ids": [id]});
                    let b = &tom.browser;
                    b.send(Method::DELETE, "/api/routes", ids).await.0.as_u16()
                }
                _ => {
                    let sure = json!({"confirm": true});
                    let b = &tom.browser;
                    b.send(Method::DELETE, "/api/account", sure)
                        .await
                        .0
                        .as_u16()
                }
            }
        };
        let (status, ()) = tokio::join!(deleting, async {
            tokio::time::sleep(Duration::from_millis(500)).await;
            moving.commit().await.unwrap();
        });
        assert_eq!(status, 200, "{what}");
        let noted: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM picture_leftovers WHERE object_key = ?")
                .bind(what)
                .fetch_one(&s.db)
                .await
                .unwrap();
        assert_eq!(noted, 1, "{what}");
        sqlx::query("DELETE FROM pictures")
            .execute(&s.db)
            .await
            .unwrap();
    }
}

#[tokio::test]
async fn a_copy_nobody_needs_any_more_goes_right_away() {
    let s = Server::start().await;
    let mara = first_admin(&s).await;
    let b = &mara.browser;
    let id = save(&mara, loop_of("Runde")).await;
    assert_eq!(send_picture(&mara, id, jpeg(1)).await, 200);
    let bucket = Bucket::new().await;
    let (status, v) = b
        .send(Method::PUT, "/api/admin/storage/s3", bucket.settings())
        .await;
    assert_eq!(status, 200, "{v}");
    b.ok("/api/admin/storage/pictures/pause", json!({"paused": true}))
        .await;
    b.ok("/api/admin/storage/pictures", json!({"store": "s3"}))
        .await;
    // The copy gets as far as S3, and then the picture is gone.
    let mut deleting = s.db.begin().await.unwrap();
    sqlx::query("SELECT id FROM pictures FOR UPDATE")
        .execute(&mut *deleting)
        .await
        .unwrap();
    b.ok(
        "/api/admin/storage/pictures/pause",
        json!({"paused": false}),
    )
    .await;
    assert!(holds(&bucket, 1).await);
    sqlx::query("DELETE FROM pictures")
        .execute(&mut *deleting)
        .await
        .unwrap();
    deleting.commit().await.unwrap();
    assert!(holds(&bucket, 0).await, "{:?}", bucket.names().await);
}

#[tokio::test]
async fn everything_can_be_taken_along_and_goes_with_the_account() {
    let s = Server::start().await;
    let mara = first_admin(&s).await;
    let tom = invited(&s, &mara, "Tom", "tom@example.org").await;
    save(&mara, loop_of("Maras Runde")).await;
    let folder = tom
        .browser
        .ok("/api/folders", json!({"name": "Harz / Nord"}))
        .await["id"]
        .clone();
    let mut d = loop_of("Hin: und zurück");
    d["folder_id"] = folder;
    save(&tom, d).await;
    save(&tom, opened(FILE)).await;
    save(&tom, opened(FILE)).await;
    let files = export(&tom).await;
    let names: Vec<&str> = files.keys().map(String::as_str).collect();
    assert_eq!(
        names,
        [
            "Alte Runde (2).gpx",
            "Alte Runde.gpx",
            "Harz Nord/Hin und zurück.gpx",
            "Konto.txt"
        ]
    );
    assert_eq!(files["Alte Runde.gpx"], FILE);
    assert!(files["Harz Nord/Hin und zurück.gpx"].contains("<name>Hin: und zurück</name>"));
    let account = &files["Konto.txt"];
    assert!(
        account.contains("Tom") && account.contains("tom@example.org"),
        "{account}"
    );
    let (status, _) = tom
        .browser
        .send(Method::DELETE, "/api/account", json!({"confirm": true}))
        .await;
    assert_eq!(status, 200);
    let left: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM routes")
        .fetch_one(&s.db)
        .await
        .unwrap();
    assert_eq!(left, 1);
}
