//! Moving to another address: both work side by side, everybody gets a new passkey there, then the old one goes.

mod common;
use common::mailbox::Mailbox;
use common::passkey::Passkey;
use common::people::{Person, first_admin, invited, token_of};
use common::{Browser, Server, free_port};
use reqwest::Method;
use serde_json::{Value, json};

fn second_address(s: &Server) -> String {
    format!("http://new.localhost:{}", s.port)
}

/// From the old address to the new one, up to the new passkey.
async fn take_along(person: &Person, new: &str) -> (Browser, Passkey) {
    let v = person.browser.ok("/api/move", json!({})).await;
    let link = v["url"].as_str().unwrap();
    assert!(link.starts_with(&format!("{new}/welcome#")), "{link}");
    let b = Browser::at(new);
    b.ok("/api/login/handover", json!({"code": token_of(link)}))
        .await;
    let start = b.ok("/api/account/passkeys/options", json!({})).await;
    let (key, credential) = Passkey::create(&start["options"], new);
    assert_eq!(key.rp_id, "new.localhost");
    b.ok(
        "/api/account/passkeys",
        json!({"flow": start["flow"], "credential": credential}),
    )
    .await;
    (b, key)
}

async fn sessions(b: &Browser) -> u16 {
    b.get("/api/me").await.0.as_u16()
}

#[tokio::test]
async fn everybody_moves_with_a_new_passkey_and_then_the_old_address_goes() {
    let s = Server::start().await;
    let new = second_address(&s);
    let mut mara = first_admin(&s).await;
    let mut tom = invited(&s, &mara, "Tom", "tom@example.org").await;
    assert_eq!(
        Browser::at(&new).get("/api/server").await.0,
        421,
        "not ours yet"
    );
    let shared = s
        .browser()
        .request(Method::POST, "/api/shared-links")
        .body(GPX)
        .send()
        .await
        .unwrap();
    let shared = shared.json::<Value>().await.unwrap()["url"]
        .as_str()
        .unwrap()
        .to_string();

    mara.browser
        .ok("/api/admin/address", json!({"address": new}))
        .await;
    let (_, v) = mara.browser.get("/api/admin/address").await;
    assert_eq!(
        (&v["current"], &v["previous"][0]),
        (&json!(new), &json!(s.url)),
        "{v}"
    );
    assert_eq!((&v["moved"], &v["total"]), (&json!(0), &json!(2)));
    assert_eq!(v["can_switch_off"], false);

    // Both work side by side, and the old one says where to go.
    let old = s.browser();
    let (_, v) = old.get("/api/server").await;
    assert_eq!(
        (&v["moved_to"], &v["moved_from"]),
        (&json!(new), &Value::Null),
        "{v}"
    );
    let (_, v) = Browser::at(&new).get("/api/server").await;
    assert_eq!(
        (&v["moved_to"], &v["moved_from"]),
        (&Value::Null, &json!(s.url)),
        "{v}"
    );
    assert_eq!(tom.passkey.sign_in(&old).await.0, 200);
    let (_, v) = old.get("/api/me").await;
    assert_eq!(
        v["moved_to"],
        json!(new),
        "whoever is still signed in there is told"
    );
    let r = old
        .request(Method::GET, shared.strip_prefix(&s.url).unwrap())
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 308);
    assert_eq!(r.headers()["location"], shared.replace(&s.url, &new));

    // Passkeys belong to one address, and new ones only come into being at the new one.
    let (status, _) = tom
        .browser
        .post("/api/account/passkeys/options", json!({}))
        .await;
    assert_eq!(status, 400);
    let (there, mut key) = take_along(&mara, &new).await;
    assert_eq!(key.sign_in(&Browser::at(&new)).await.0, 200);
    let (_, v) = there.get("/api/admin/address").await;
    assert_eq!(
        (&v["moved"], &v["can_switch_off"]),
        (&json!(1), &json!(true)),
        "{v}"
    );

    // From the old address it cannot be switched off: that would be sawing off one's own branch.
    let (status, _) = mara
        .browser
        .post("/api/admin/address/switch-off", json!({"confirm": true}))
        .await;
    assert_eq!(status, 400);
    assert_eq!(
        there
            .post("/api/admin/address/switch-off", json!({}))
            .await
            .0,
        400,
        "asks first"
    );
    there
        .ok("/api/admin/address/switch-off", json!({"confirm": true}))
        .await;
    assert_eq!(sessions(&mara.browser).await, 421);
    assert_eq!(mara.passkey.sign_in_status(&s.browser()).await, 421);
    let left: Vec<String> = sqlx::query_scalar("SELECT credential FROM passkeys")
        .fetch_all(&s.db)
        .await
        .unwrap();
    assert_eq!(
        left.len(),
        1,
        "a new owner of the old domain gets nothing out of old passkeys"
    );
    // Tom was too late, his recovery code still works.
    let b = Browser::at(&new);
    b.ok(
        "/api/login/recovery",
        json!({"email": "tom@example.org", "code": tom.recovery_codes[0]}),
    )
    .await;
}

const GPX: &str = r#"<gpx><trk><trkseg><trkpt lat="52" lon="9"/><trkpt lat="52.1" lon="9"/></trkseg></trk></gpx>"#;

#[tokio::test]
async fn the_code_for_the_way_over_works_once_there_and_only_shortly() {
    let s = Server::start().await;
    let new = second_address(&s);
    let mara = first_admin(&s).await;
    assert_eq!(
        mara.browser.post("/api/move", json!({})).await.0,
        404,
        "nowhere to go"
    );
    mara.browser
        .ok("/api/admin/address", json!({"address": new}))
        .await;
    let code = |v: Value| token_of(v["url"].as_str().unwrap());
    let one = code(mara.browser.ok("/api/move", json!({})).await);
    assert_eq!(
        s.browser()
            .post("/api/login/handover", json!({"code": one}))
            .await
            .0,
        400,
        "not at the old address"
    );
    Browser::at(&new)
        .ok("/api/login/handover", json!({"code": one}))
        .await;
    assert_eq!(
        Browser::at(&new)
            .post("/api/login/handover", json!({"code": one}))
            .await
            .0,
        400
    );
    let two = code(mara.browser.ok("/api/move", json!({})).await);
    let seconds: i64 = sqlx::query_scalar("SELECT TIMESTAMPDIFF(SECOND, UTC_TIMESTAMP(), expires_at) FROM flows WHERE kind = 'handover'")
        .fetch_one(&s.db).await.unwrap();
    assert!((50..=60).contains(&seconds), "{seconds}");
    sqlx::query("UPDATE flows SET expires_at = UTC_TIMESTAMP() - INTERVAL 1 SECOND")
        .execute(&s.db)
        .await
        .unwrap();
    assert_eq!(
        Browser::at(&new)
            .post("/api/login/handover", json!({"code": two}))
            .await
            .0,
        400
    );
    // An old sign-in alone does not open the new address: whoever moves proves again who they are.
    sqlx::query("UPDATE sessions SET confirmed_at = UTC_TIMESTAMP() - INTERVAL 1 HOUR")
        .execute(&s.db)
        .await
        .unwrap();
    let (status, v) = mara.browser.post("/api/move", json!({})).await;
    assert_eq!(
        (status.as_u16(), &v["code"]),
        (403, &json!("confirm_identity"))
    );
}

#[tokio::test]
async fn only_an_address_that_leads_here_is_taken() {
    let (s, other) = (
        Server::start().await,
        Server::with(&[("ROUTE_PLANNER_DATA_KEY", &"ab".repeat(32))]).await,
    );
    let mara = first_admin(&s).await;
    for (wrong, why) in [
        (
            format!("http://new.localhost:{}", free_port()),
            "nobody there",
        ),
        (
            format!("http://new.localhost:{}", other.port),
            "another server",
        ),
        ("http://routes.example.org".into(), "no https"),
        ("https://203.0.113.7".into(), "no name"),
        (s.url.clone(), "the same"),
        ("".into(), "nothing"),
    ] {
        let (status, v) = mara
            .browser
            .post("/api/admin/address", json!({"address": wrong}))
            .await;
        assert_eq!(status, 400, "{why}: {v}");
    }
    let sites: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM sites")
        .fetch_one(&s.db)
        .await
        .unwrap();
    assert_eq!(sites, 1);
    let tom = invited(&s, &mara, "Tom", "tom@example.org").await;
    for path in [
        "/api/admin/address",
        "/api/admin/address/remind",
        "/api/admin/address/switch-off",
    ] {
        assert_eq!(tom.browser.post(path, json!({})).await.0, 403);
    }
    // Nothing to switch off.
    assert_eq!(
        mara.browser
            .post("/api/admin/address/switch-off", json!({"confirm": true}))
            .await
            .0,
        400
    );
}

#[tokio::test]
async fn whoever_is_missing_gets_a_reminder() {
    let s = Server::start().await;
    let new = second_address(&s);
    let mara = first_admin(&s).await;
    invited(&s, &mara, "Tom", "tom@example.org").await;
    let mails = Mailbox::open().await;
    let settings = json!({"host": "127.0.0.1", "port": mails.port, "security": "none", "from": "routes@example.org"});
    mara.browser
        .send(Method::PUT, "/api/admin/mail", settings)
        .await;
    mara.browser
        .ok("/api/admin/address", json!({"address": new}))
        .await;
    let (there, _) = take_along(&mara, &new).await;
    let v = there.ok("/api/admin/address/remind", json!({})).await;
    assert_eq!(v["reminded"], 1);
    let mail = mails.wait("tom@example.org", "umgezogen").await;
    assert!(
        mail.text.contains(&s.url) && mail.text.contains(&new),
        "{}",
        mail.text
    );
    assert_eq!(
        there.post("/api/admin/address/remind", json!({})).await.0,
        429,
        "once a day is enough"
    );
}

#[tokio::test]
async fn an_address_changed_on_the_server_moves_the_same_way() {
    let mut s = Server::start().await;
    let new = second_address(&s);
    // Nobody has a passkey yet: a typing mistake is simply corrected.
    s.restart(&[("ROUTE_PLANNER_PUBLIC_URL", &new)]).await;
    let all: Vec<String> = sqlx::query_scalar("SELECT origin FROM sites")
        .fetch_all(&s.db)
        .await
        .unwrap();
    assert_eq!(all, std::slice::from_ref(&new));
    let old = s.url.clone();
    s.restart(&[("ROUTE_PLANNER_PUBLIC_URL", &old)]).await;
    let mut mara = first_admin(&s).await;
    s.restart(&[("ROUTE_PLANNER_PUBLIC_URL", &new)]).await;
    let (_, v) = s.browser().get("/api/server").await;
    assert_eq!(v["moved_to"], json!(new), "{v}");
    assert_eq!(
        mara.passkey.sign_in(&s.browser()).await.0,
        200,
        "the old passkey still works at the old address"
    );
    // And back again.
    s.restart(&[("ROUTE_PLANNER_PUBLIC_URL", &old)]).await;
    assert_eq!(
        s.browser().get("/api/server").await.1["moved_to"],
        Value::Null
    );
    // A move made in the app survives a restart with the old setting.
    mara.browser
        .ok("/api/admin/address", json!({"address": new}))
        .await;
    s.restart(&[]).await;
    assert_eq!(
        s.browser().get("/api/server").await.1["moved_to"],
        json!(new)
    );
}
