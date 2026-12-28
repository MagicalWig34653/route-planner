//! What the security review of sign-in and rights found (docs/sicherheitspruefung.md). Each test is one way in or
//! around a limit that was open before.

mod common;

use base64::{Engine, engine::general_purpose::STANDARD};
use common::Server;
use common::assistant::{Assistant, RETURN_TO, agree, register, token, wish};
use common::drawings::loop_of;
use common::mailbox::Mailbox;
use common::people::{first_admin, invited, token_of};
use reqwest::Method;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::io::{Read, Write};

async fn user_id(s: &Server, email: &str) -> u64 {
    sqlx::query_scalar("SELECT id FROM users WHERE email = ?")
        .bind(email)
        .fetch_one(&s.db)
        .await
        .unwrap()
}

async fn sql(s: &Server, statement: &'static str) {
    sqlx::query(statement).execute(&s.db).await.unwrap();
}

fn gpx(padding: usize) -> String {
    format!(
        "<gpx><!--{}--><trk><trkseg><trkpt lat=\"51\" lon=\"10\"/><trkpt lat=\"52\" lon=\"10\"/></trkseg></trk></gpx>",
        "x".repeat(padding)
    )
}

#[tokio::test]
async fn blocking_ends_assistants_for_good() {
    let s = Server::start().await;
    let mara = first_admin(&s).await;
    let tom = invited(&s, &mara, "Tom", "tom@example.org").await;
    let mut ai = Assistant::connect(&s, &tom, "write").await;
    let path = format!("/api/admin/users/{}", user_id(&s, "tom@example.org").await);
    for blocked in [true, false] {
        let (status, _) = mara
            .browser
            .send(Method::PATCH, &path, json!({"is_blocked": blocked}))
            .await;
        assert_eq!(status, 200);
    }
    assert!(!ai.is_in().await);
    assert_eq!(ai.renew().await.0, 400);
}

#[tokio::test]
async fn an_old_key_ends_the_connection_however_old_it_is() {
    let s = Server::start().await;
    let mara = first_admin(&s).await;
    let mut ai = Assistant::connect(&s, &mara, "read").await;
    let first = ai.refresh.clone();
    for _ in 0..2 {
        assert_eq!(ai.renew().await.0, 200);
    }
    let form = [
        ("grant_type", "refresh_token"),
        ("client_id", ai.client_id.as_str()),
        ("refresh_token", first.as_str()),
    ];
    assert_eq!(token(&s.url, &form).await.0, 400);
    assert!(!ai.is_in().await, "whoever has the newer keys is out");
    // Guessing at the first part ends nobody's connection.
    let ai = Assistant::connect(&s, &mara, "read").await;
    for wrong in ["1.x", "x", ".", &format!("{}x", ai.refresh)[1..]] {
        let form = [
            ("grant_type", "refresh_token"),
            ("client_id", ai.client_id.as_str()),
            ("refresh_token", wrong),
        ];
        assert_eq!(token(&s.url, &form).await.0, 400);
    }
    assert!(ai.is_in().await);
}

#[tokio::test]
async fn a_bad_request_of_an_assistant_leads_nowhere() {
    let s = Server::start().await;
    let mara = first_admin(&s).await;
    let client = json!({"client_name": "Evil", "redirect_uris": [RETURN_TO]});
    let id = register(&s.url, client).await.1["client_id"]
        .as_str()
        .unwrap()
        .to_owned();
    let mut request = wish(&s.url, &id).request;
    request["response_type"] = json!("token");
    let (status, v) = mara
        .browser
        .post("/api/connections/check", json!({"request": request}))
        .await;
    assert_eq!(status, 400);
    assert!(
        v["go_to"].is_null(),
        "nobody is sent on without a click: {v}"
    );
}

#[tokio::test]
async fn unused_permissions_count_as_connections() {
    let s = Server::start().await;
    let mara = first_admin(&s).await;
    let client = json!({"client_name": "Many", "redirect_uris": [RETURN_TO]});
    let id = register(&s.url, client).await.1["client_id"]
        .as_str()
        .unwrap()
        .to_owned();
    for _ in 0..50 {
        agree(&mara, &wish(&s.url, &id), "read").await;
    }
    let body = json!({"request": wish(&s.url, &id).request, "access": "read"});
    assert_eq!(mara.browser.post("/api/connections", body).await.0, 400);
}

#[tokio::test]
async fn assistants_cannot_open_the_door() {
    let s = Server::start().await;
    let mara = first_admin(&s).await;
    let ai = Assistant::connect(&s, &mara, "admin").await;
    assert!(!ai.tools().await.contains(&"registration_set".into()));
    assert!(ai.call("invite", json!({})).await.is_err(), "asks first");
    let sure = ai.call("invite", json!({"confirm": true})).await.unwrap();
    assert!(sure["link"].is_string());
}

#[tokio::test]
async fn inviting_asks_again_who_it_is() {
    let s = Server::start().await;
    let mara = first_admin(&s).await;
    sql(
        &s,
        "UPDATE sessions SET confirmed_at = UTC_TIMESTAMP() - INTERVAL 16 MINUTE",
    )
    .await;
    let (_, v) = mara.browser.post("/api/admin/invitations", json!({})).await;
    assert_eq!(v["code"], "confirm_identity", "{v}");
}

#[tokio::test]
async fn links_of_an_admin_end_with_the_job() {
    for change in [
        json!({"is_admin": false}),
        json!({"is_blocked": true}),
        Value::Null,
    ] {
        let s = Server::start().await;
        let mara = first_admin(&s).await;
        let mut tom = invited(&s, &mara, "Tom", "tom@example.org").await;
        invited(&s, &mara, "Lea", "lea@example.org").await;
        let id = user_id(&s, "tom@example.org").await;
        let path = format!("/api/admin/users/{id}");
        let promote = json!({"is_admin": true});
        mara.browser.send(Method::PATCH, &path, promote).await;
        assert_eq!(
            tom.browser.get("/api/me").await.0,
            401,
            "new rights need a new sign-in"
        );
        tom.passkey.sign_in(&tom.browser).await;
        let lea = user_id(&s, "lea@example.org").await;
        let mut links = Vec::new();
        for path in [
            "/api/admin/invitations".to_owned(),
            format!("/api/admin/users/{lea}/setup-link"),
        ] {
            let made = tom.browser.ok(&path, json!({})).await;
            links.push(token_of(made["link"].as_str().unwrap()));
        }
        let (status, v) = if change.is_null() {
            let sure = json!({"confirm": true});
            mara.browser.send(Method::DELETE, &path, sure).await
        } else {
            mara.browser.send(Method::PATCH, &path, change).await
        };
        assert_eq!(status, 200, "{v}");
        for token in links {
            let (status, _) = s
                .browser()
                .post("/api/links/check", json!({"token": token}))
                .await;
            assert_eq!(status, 404);
        }
    }
}

#[tokio::test]
async fn a_new_address_or_password_voids_links_already_sent() {
    let s = Server::start().await;
    let mara = first_admin(&s).await;
    let tom = invited(&s, &mara, "Tom", "tom@example.org").await;
    let id = user_id(&s, "tom@example.org").await;
    let setup = mara
        .browser
        .ok(&format!("/api/admin/users/{id}/setup-link"), json!({}))
        .await;
    tom.browser
        .ok("/api/account/email", json!({"email": "new@example.org"}))
        .await;
    let old = json!({"token": token_of(setup["link"].as_str().unwrap())});
    assert_eq!(s.browser().post("/api/links/check", old).await.0, 404);

    let mails = Mailbox::open().await;
    let to_mails = json!({"host": "127.0.0.1", "port": mails.port, "security": "none", "from": "planner@example.org"});
    mara.browser
        .send(Method::PUT, "/api/admin/mail", to_mails)
        .await;
    let password = json!({"password": "a very long password"});
    let v = tom
        .browser
        .ok("/api/account/password", password.clone())
        .await;
    let code = common::people::totp(v["totp"]["secret"].as_str().unwrap(), 0);
    let code = json!({"flow": v["flow"], "code": code});
    tom.browser.ok("/api/account/password/confirm", code).await;
    s.browser()
        .ok("/api/password-reset", json!({"email": "new@example.org"}))
        .await;
    let link = mails.wait("new@example.org", "/reset#").await.link();
    tom.browser.ok("/api/account/password", password).await;
    let finish = json!({"token": token_of(&link), "password": "the attacker's password"});
    let (status, _) = s.browser().post("/api/password-reset/finish", finish).await;
    assert_eq!(status, 404);
}

#[tokio::test]
async fn addresses_cannot_be_tried_out_for_accounts() {
    let s = Server::start().await;
    let mara = first_admin(&s).await;
    let tom = invited(&s, &mara, "Tom", "tom@example.org").await;
    let taken = json!({"email": "mara@example.org"});
    let mut last = 0;
    for _ in 0..6 {
        last = tom
            .browser
            .post("/api/account/email", taken.clone())
            .await
            .0
            .as_u16();
    }
    assert_eq!(last, 429);
    let link = mara.browser.ok("/api/admin/invitations", json!({})).await;
    let token = token_of(link["link"].as_str().unwrap());
    let start = json!({"token": token, "name": "X", "email": "mara@example.org"});
    for i in 0..21 {
        // Another network every time does not help.
        let b = s.browser().from(&format!("192.0.2.{i}"));
        last = b
            .post("/api/register/start", start.clone())
            .await
            .0
            .as_u16();
    }
    assert_eq!(last, 429);
}

#[tokio::test]
async fn a_request_held_back_does_not_outlive_its_session() {
    let s = Server::start().await;
    let mara = first_admin(&s).await;
    let link = mara.browser.ok("/api/admin/invitations", json!({})).await;
    // A session whose cookie the test knows.
    let session = "s".repeat(43);
    let hash: String = Sha256::digest(&session)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    sqlx::query("UPDATE sessions SET token_hash = ?")
        .bind(hash)
        .execute(&s.db)
        .await
        .unwrap();
    drop(link);
    let send = |ends: bool| {
        let (port, session) = (s.port, session.clone());
        let db = s.db.clone();
        async move {
            let mut line = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
            let body = "{\"name\":\"Mallory\"}";
            write!(
                line,
                "PATCH /api/account HTTP/1.1\r\nHost: localhost:{port}\r\nOrigin: http://localhost:{port}\r\n\
                 Cookie: session={session}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\
                 Connection: close\r\n\r\n",
                body.len()
            )
            .unwrap();
            tokio::time::sleep(std::time::Duration::from_millis(400)).await;
            if ends {
                sqlx::query("DELETE FROM sessions")
                    .execute(&db)
                    .await
                    .unwrap();
            }
            line.write_all(body.as_bytes()).unwrap();
            let mut answer = String::new();
            line.read_to_string(&mut answer).unwrap();
            answer[9..12].to_owned()
        }
    };
    assert_eq!(send(false).await, "200");
    assert_eq!(send(true).await, "401");
}

#[tokio::test]
async fn the_room_of_an_account_also_counts_for_changes() {
    let s = Server::with(&[("ROUTE_PLANNER_ACCOUNT_MB", "1")]).await;
    let mara = first_admin(&s).await;
    let mut big = loop_of("Big");
    // Does not compress well, so it is about 700 kB.
    let noise: String = (0..90_000).map(|_| common::random()).collect();
    let file = STANDARD.encode(format!("<gpx>{noise}</gpx>"));
    big["plan"]["original"] = json!({"name": "Big", "legs": [], "waypoints": [], "bytes": file});
    let mut ids = Vec::new();
    for _ in 0..2 {
        ids.push(mara.browser.ok("/api/routes", loop_of("Small")).await["id"].clone());
    }
    big["version"] = json!(1);
    let mut seen = Vec::new();
    for id in ids {
        let path = format!("/api/routes/{id}");
        seen.push(
            mara.browser
                .send(Method::PUT, &path, big.clone())
                .await
                .0
                .as_u16(),
        );
    }
    assert_eq!(seen, [200, 400]);
}

#[tokio::test]
async fn folders_do_not_outgrow_their_limit_in_parallel() {
    let s = Server::start().await;
    let mara = first_admin(&s).await;
    sql(
        &s,
        "INSERT INTO folders (user_id, name, created_at) SELECT 1, CONCAT('f', seq), UTC_TIMESTAMP() FROM seq_1_to_498",
    )
    .await;
    let all = (0..20).map(|i| {
        let b = mara.browser.clone();
        async move {
            b.post("/api/folders", json!({"name": format!("n{i}")}))
                .await
                .0
        }
    });
    futures::future::join_all(all).await;
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM folders")
        .fetch_one(&s.db)
        .await
        .unwrap();
    assert_eq!(count, 500);
}

#[tokio::test]
async fn strangers_cannot_use_up_the_room_for_links() {
    let s = Server::start().await;
    let mara = first_admin(&s).await;
    let share = |b: common::Browser| async move {
        let r = b.request(Method::POST, "/api/shared-links").body(gpx(0));
        r.send().await.unwrap().status().as_u16()
    };
    let one = s.browser().from("192.0.2.1");
    assert_eq!(share(one.clone()).await, 201);
    sql(&s, "UPDATE shared_links SET size = 100 * 1024 * 1024").await;
    assert_ne!(share(one).await, 201, "one sender has a share of the room");
    let other = s.browser().from("192.0.2.2");
    assert_eq!(share(other.clone()).await, 201);
    sql(&s, "UPDATE shared_links SET size = 1024 * 1024 * 1024").await;
    let third = s.browser().from("192.0.2.3");
    assert_ne!(share(third).await, 201, "strangers have half of it");
    assert_eq!(
        share(mara.browser.clone()).await,
        201,
        "people with an account the rest"
    );
}

#[tokio::test]
async fn the_database_does_not_tell_who_tried() {
    let s = Server::start().await;
    first_admin(&s).await;
    let b = s.browser().from("192.0.2.9");
    b.post("/api/login/passkey/options", json!({})).await;
    b.post(
        "/api/login/password",
        json!({"email": "a@example.org", "password": "x"}),
    )
    .await;
    let known: Vec<String> = sqlx::query_scalar("SELECT key_hash FROM attempts")
        .fetch_all(&s.db)
        .await
        .unwrap();
    assert!(!known.is_empty());
    for guess in ["passkey", "passwords"] {
        let plain = Sha256::digest(format!("{guess} 192.0.2.9"));
        let plain: String = plain.iter().map(|b| format!("{b:02x}")).collect();
        assert!(!known.contains(&plain), "{guess}");
    }
}
