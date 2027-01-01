//! Accounts: first admin, invitations, passkeys, passwords with a second factor, unusual sign-ins, sessions.

mod common;
use common::mailbox::Mailbox;
use common::passkey::Passkey;
use common::people::{Person, finish_with_passkey, first_admin, invited, join, token_of, totp};
use common::{Browser, Server};
use reqwest::Method;
use serde_json::{Value, json};

const GB: &str = "81.2.69.142";
const SE: &str = "89.160.20.112";
const PASSWORD: &str = "a long enough password";

fn countries() -> String {
    format!(
        "{}/tests/fixtures/countries.mmdb",
        env!("CARGO_MANIFEST_DIR")
    )
}

async fn server_with_countries() -> Server {
    Server::with(&[("ROUTE_PLANNER_COUNTRIES", &countries())]).await
}

async fn connect_mail(admin: &Browser, mails: &Mailbox) {
    let settings = json!({"host": "127.0.0.1", "port": mails.port, "security": "none", "from": "routes@example.org"});
    let (status, v) = admin.send(Method::PUT, "/api/admin/mail", settings).await;
    assert_eq!(status, 200, "{v}");
}

/// An account with password and authenticator app; returns the browser and the app's secret.
async fn with_password(
    s: &Server,
    admin: &Person,
    mails: &Mailbox,
    email: &str,
    ip: &str,
) -> (Browser, String, Vec<String>) {
    let b = s.browser().from(ip);
    let invitation = admin
        .browser
        .ok("/api/admin/invitations", json!({"email": email}))
        .await;
    assert_eq!(invitation["sent"], true, "{invitation}");
    let link = mails.wait(email, "/invite#").await.link();
    let flow = b
        .ok(
            "/api/register/start",
            json!({"token": token_of(&link), "name": "Tom", "email": email}),
        )
        .await;
    assert_eq!(
        flow["mail_code"], false,
        "the invitation already reached this address"
    );
    let start = b
        .ok(
            "/api/register/password",
            json!({"flow": flow["flow"], "password": PASSWORD}),
        )
        .await;
    let secret = start["totp"]["secret"].as_str().unwrap().to_string();
    assert!(
        start["totp"]["uri"]
            .as_str()
            .unwrap()
            .starts_with("otpauth://totp/")
    );
    assert!(start["totp"]["qr_svg"].as_str().unwrap().contains("<svg"));
    let done = b
        .ok(
            "/api/register/password/confirm",
            json!({"flow": flow["flow"], "code": totp(&secret, 0)}),
        )
        .await;
    let codes = done["recovery_codes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c.as_str().unwrap().into())
        .collect();
    (b, secret, codes)
}

/// The code used at registration counts as spent, so tests go one step ahead each time.
async fn password_step(b: &Browser, email: &str, password: &str) -> (reqwest::StatusCode, Value) {
    b.post(
        "/api/login/password",
        json!({"email": email, "password": password}),
    )
    .await
}

#[tokio::test]
async fn the_first_admin_comes_through_the_link_of_the_server() {
    let s = Server::start().await;
    let (ok, out) = s.cli(&["admin-link"]);
    assert!(ok, "{out}");
    let link = out
        .lines()
        .find(|l| l.contains("/setup#"))
        .unwrap()
        .trim()
        .to_string();
    assert!(link.starts_with(&s.url), "{link}");
    let b = s.browser();
    let v = b
        .ok("/api/links/check", json!({"token": token_of(&link)}))
        .await;
    assert_eq!(v["kind"], "first_admin");
    assert_eq!(v["password_allowed"], false);
    let flow = b
        .ok(
            "/api/register/start",
            json!({"token": token_of(&link), "name": "Mara", "email": "Mara@Example.org "}),
        )
        .await;
    // Admins have no password.
    let (status, _) = b
        .post(
            "/api/register/password",
            json!({"flow": flow["flow"], "password": PASSWORD}),
        )
        .await;
    assert_eq!(status, 403);
    let mut mara = finish_with_passkey(b, &flow["flow"]).await;
    assert!(
        mara.recovery_codes.is_empty(),
        "admins sign in with a passkey only"
    );
    let (_, me) = mara.browser.get("/api/me").await;
    assert_eq!(
        me["user"],
        json!({"name": "Mara", "email": "mara@example.org", "is_admin": true})
    );
    // Used up, and there is an admin now.
    let (status, _) = s
        .browser()
        .post("/api/links/check", json!({"token": token_of(&link)}))
        .await;
    assert_eq!(status, 404);
    let (ok, out) = s.cli(&["admin-link"]);
    assert!(!ok && out.contains("--email"), "{out}");
    let fresh = s.browser();
    assert_eq!(mara.passkey.sign_in(&fresh).await.0, 200);
    assert_eq!(fresh.get("/api/me").await.1["user"]["name"], "Mara");
}

#[tokio::test]
async fn admin_links_run_out_and_only_the_newest_counts() {
    let s = Server::start().await;
    let link = |out: String| token_of(out.lines().find(|l| l.contains("/setup#")).unwrap());
    let old = link(s.cli(&["admin-link"]).1);
    let new = link(s.cli(&["admin-link"]).1);
    let b = s.browser();
    assert_eq!(
        b.post("/api/links/check", json!({"token": old})).await.0,
        404
    );
    assert_eq!(
        b.post("/api/links/check", json!({"token": new})).await.0,
        200
    );
    let minutes: i64 = sqlx::query_scalar(
        "SELECT MAX(TIMESTAMPDIFF(MINUTE, UTC_TIMESTAMP(), expires_at)) FROM invitations",
    )
    .fetch_one(&s.db)
    .await
    .unwrap();
    assert!((58..=60).contains(&minutes), "{minutes}");
    sqlx::query("UPDATE invitations SET expires_at = UTC_TIMESTAMP() - INTERVAL 1 SECOND")
        .execute(&s.db)
        .await
        .unwrap();
    assert_eq!(
        b.post("/api/links/check", json!({"token": new})).await.0,
        404
    );
    assert_eq!(
        b.post(
            "/api/register/start",
            json!({"token": new, "name": "x", "email": "x@example.org"})
        )
        .await
        .0,
        404
    );
}

#[tokio::test]
async fn two_people_cannot_both_become_the_first_admin() {
    let s = Server::start().await;
    let token = token_of(
        s.cli(&["admin-link"])
            .1
            .lines()
            .find(|l| l.contains("/setup#"))
            .unwrap(),
    );
    let (a, b) = (s.browser(), s.browser());
    let fa = a
        .ok(
            "/api/register/start",
            json!({"token": token, "name": "A", "email": "a@example.org"}),
        )
        .await;
    let fb = b
        .ok(
            "/api/register/start",
            json!({"token": token, "name": "B", "email": "b@example.org"}),
        )
        .await;
    finish_with_passkey(a, &fa["flow"]).await;
    let (status, _) = b
        .post("/api/register/passkey/options", json!({"flow": fb["flow"]}))
        .await;
    assert_eq!(status, 404);
    let users: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM users")
        .fetch_one(&s.db)
        .await
        .unwrap();
    assert_eq!(users, 1);
}

#[tokio::test]
async fn an_admin_who_lost_every_passkey_gets_a_link_from_the_server() {
    let s = Server::start().await;
    first_admin(&s).await;
    assert!(!s.cli(&["admin-link", "--email", "nobody@example.org"]).0);
    let (ok, out) = s.cli(&["admin-link", "--email", "mara@example.org"]);
    assert!(ok, "{out}");
    let token = token_of(out.lines().find(|l| l.contains("/setup#")).unwrap());
    let b = s.browser();
    assert_eq!(
        b.ok("/api/links/check", json!({"token": token})).await["kind"],
        "setup"
    );
    let flow = b.ok("/api/register/start", json!({"token": token})).await;
    let back = finish_with_passkey(b, &flow["flow"]).await;
    assert_eq!(
        back.browser.get("/api/me").await.1["user"]["is_admin"],
        true
    );
    let users: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM users")
        .fetch_one(&s.db)
        .await
        .unwrap();
    assert_eq!(users, 1);
}

#[tokio::test]
async fn passkeys_need_the_check_of_the_device_and_this_address() {
    let s = Server::start().await;
    let mut mara = first_admin(&s).await;
    let b = s.browser();
    // Without face, finger or code it would be one factor only.
    let mut lazy = mara.passkey.clone();
    lazy.verifies = false;
    assert_eq!(lazy.sign_in(&b).await.0, 400);
    // Collected at another address.
    let start = b.ok("/api/login/passkey/options", json!({})).await;
    let credential = mara
        .passkey
        .answer(&start["options"], "https://evil.example");
    let body = json!({"flow": start["flow"], "credential": credential});
    assert_eq!(b.post("/api/login/passkey", body).await.0, 400);
    // A challenge works once, also after a failure, and only for its own flow.
    let start = b.ok("/api/login/passkey/options", json!({})).await;
    let credential = mara.passkey.answer(&start["options"], &b.origin);
    let body = json!({"flow": start["flow"], "credential": credential});
    assert_eq!(b.post("/api/login/passkey", body.clone()).await.0, 200);
    assert_eq!(s.browser().post("/api/login/passkey", body).await.0, 400);
    let (one, two) = (
        b.ok("/api/login/passkey/options", json!({})).await,
        b.ok("/api/login/passkey/options", json!({})).await,
    );
    let credential = mara.passkey.answer(&one["options"], &b.origin);
    assert_eq!(
        b.post(
            "/api/login/passkey",
            json!({"flow": two["flow"], "credential": credential})
        )
        .await
        .0,
        400
    );
    // A copied key is behind.
    assert_eq!(mara.passkey.copied().sign_in(&s.browser()).await.0, 400);
    // Somebody else's key with Mara's name on it.
    let tom = invited(&s, &mara, "Tom", "tom@example.org").await;
    let mut forged = tom.passkey.clone();
    forged.user_handle = mara.passkey.user_handle.clone();
    assert_eq!(forged.sign_in(&s.browser()).await.0, 400);
}

#[tokio::test]
async fn creating_a_passkey_needs_the_check_of_the_device_too() {
    let s = Server::start().await;
    let token = token_of(
        s.cli(&["admin-link"])
            .1
            .lines()
            .find(|l| l.contains("/setup#"))
            .unwrap(),
    );
    let b = s.browser();
    let flow = b
        .ok(
            "/api/register/start",
            json!({"token": token, "name": "A", "email": "a@example.org"}),
        )
        .await;
    let start = b
        .ok(
            "/api/register/passkey/options",
            json!({"flow": flow["flow"]}),
        )
        .await;
    let (_, credential) = Passkey::create_with(&start["options"], &b.origin, false);
    assert_eq!(
        b.post(
            "/api/register/passkey",
            json!({"flow": flow["flow"], "credential": credential})
        )
        .await
        .0,
        400
    );
    // The link is still good for a second try.
    finish_with_passkey(b, &flow["flow"]).await;
}

#[tokio::test]
async fn invitations_work_once_and_can_be_taken_back() {
    let s = Server::start().await;
    let mara = first_admin(&s).await;
    let one = mara.browser.ok("/api/admin/invitations", json!({})).await;
    let two = mara
        .browser
        .ok(
            "/api/admin/invitations",
            json!({"email": "jonas@example.org"}),
        )
        .await;
    assert_eq!(
        two["sent"], false,
        "no mail server yet: the link is handed over by hand"
    );
    let token = token_of(one["link"].as_str().unwrap());
    let v = s
        .browser()
        .ok("/api/links/check", json!({"token": token}))
        .await;
    assert_eq!(
        (&v["kind"], &v["invited_by"]),
        (&json!("invite"), &json!("Mara"))
    );
    assert_eq!(v["password_allowed"], false, "without mails only passkeys");
    let tom = join(s.browser(), &token, "Tom", "tom@example.org").await;
    assert_eq!(tom.recovery_codes.len(), 10);
    assert_eq!(
        tom.browser.get("/api/me").await.1["user"]["is_admin"],
        false
    );
    assert_eq!(
        s.browser()
            .post("/api/links/check", json!({"token": token}))
            .await
            .0,
        404
    );
    let (_, list) = mara.browser.get("/api/admin/invitations").await;
    assert_eq!(list["invitations"].as_array().unwrap().len(), 1, "{list}");
    let id = &list["invitations"][0]["id"];
    assert_eq!(
        mara.browser
            .send(
                Method::DELETE,
                &format!("/api/admin/invitations/{id}"),
                Value::Null
            )
            .await
            .0,
        200
    );
    let token = token_of(two["link"].as_str().unwrap());
    assert_eq!(
        s.browser()
            .post("/api/links/check", json!({"token": token}))
            .await
            .0,
        404
    );
    // The same address twice.
    let three = mara.browser.ok("/api/admin/invitations", json!({})).await;
    let token = token_of(three["link"].as_str().unwrap());
    let (status, v) = s
        .browser()
        .post(
            "/api/register/start",
            json!({"token": token, "name": "T", "email": "TOM@example.org"}),
        )
        .await;
    assert_eq!(
        (status.as_u16(), &v["field"]),
        (400, &json!("email")),
        "{v}"
    );
}

#[tokio::test]
async fn admin_pages_are_closed_to_everybody_else() {
    let s = Server::start().await;
    let mara = first_admin(&s).await;
    let tom = invited(&s, &mara, "Tom", "tom@example.org").await;
    for (method, path) in [
        (Method::GET, "/api/admin/overview"),
        (Method::GET, "/api/admin/users"),
        (Method::PATCH, "/api/admin/users/1"),
        (Method::DELETE, "/api/admin/users/1"),
        (Method::POST, "/api/admin/users/1/setup-link"),
        (Method::GET, "/api/admin/invitations"),
        (Method::POST, "/api/admin/invitations"),
        (Method::DELETE, "/api/admin/invitations/1"),
        (Method::GET, "/api/admin/settings"),
        (Method::PUT, "/api/admin/settings"),
        (Method::GET, "/api/admin/mail"),
        (Method::PUT, "/api/admin/mail"),
        (Method::POST, "/api/admin/mail/test"),
        (Method::GET, "/api/admin/operator"),
        (Method::PUT, "/api/admin/operator"),
        (Method::GET, "/api/admin/unknown"),
    ] {
        let body = if method == Method::GET {
            Value::Null
        } else {
            json!({})
        };
        assert_eq!(
            s.browser().send(method.clone(), path, body.clone()).await.0,
            401,
            "{method} {path}"
        );
        assert_eq!(
            tom.browser.send(method.clone(), path, body).await.0,
            403,
            "{method} {path}"
        );
    }
}

#[tokio::test]
async fn a_password_only_works_with_the_second_factor() {
    let s = server_with_countries().await;
    let mara = first_admin(&s).await;
    let mails = Mailbox::open().await;
    connect_mail(&mara.browser, &mails).await;
    let (_, secret, codes) = with_password(&s, &mara, &mails, "tom@example.org", GB).await;
    let b = s.browser().from(GB);
    let (status, _) = password_step(&b, "tom@example.org", "wrong").await;
    assert_eq!(status, 400);
    let (status, wrong) = password_step(&b, "nobody@example.org", PASSWORD).await;
    assert_eq!(status, 400);
    assert_eq!(
        wrong["error"],
        password_step(&b, "tom@example.org", "wrong").await.1["error"],
        "does not tell who has an account"
    );
    let (status, v) = password_step(&b, " Tom@example.org", PASSWORD).await;
    assert_eq!(status, 200);
    assert_eq!(
        b.get("/api/me").await.0,
        401,
        "the password alone opens nothing"
    );
    let flow = &v["flow"];
    assert_eq!(
        b.post("/api/login/code", json!({"flow": flow, "code": "000000"}))
            .await
            .0,
        400
    );
    let code = totp(&secret, 1);
    let (status, v) = b
        .post("/api/login/code", json!({"flow": flow, "code": code}))
        .await;
    assert_eq!((status.as_u16(), &v["done"]), (200, &json!(true)), "{v}");
    assert_eq!(b.get("/api/me").await.1["user"]["email"], "tom@example.org");
    // The same code a second time, for instance read over the shoulder.
    let c = s.browser().from(GB);
    let v = password_step(&c, "tom@example.org", PASSWORD).await.1;
    assert_eq!(
        c.post("/api/login/code", json!({"flow": v["flow"], "code": code}))
            .await
            .0,
        400
    );
    // A recovery code instead, once.
    let recovery = codes[0].to_lowercase().replace('-', " ");
    assert_eq!(
        c.post(
            "/api/login/code",
            json!({"flow": v["flow"], "code": recovery})
        )
        .await
        .0,
        200
    );
    mails.wait("tom@example.org", "Ersatzcode").await;
    let v = password_step(&c, "tom@example.org", PASSWORD).await.1;
    assert_eq!(
        c.post(
            "/api/login/code",
            json!({"flow": v["flow"], "code": codes[0]})
        )
        .await
        .0,
        400
    );
}

#[tokio::test]
async fn codes_cannot_be_tried_out() {
    let s = server_with_countries().await;
    let mara = first_admin(&s).await;
    let mails = Mailbox::open().await;
    connect_mail(&mara.browser, &mails).await;
    let (_, secret, _) = with_password(&s, &mara, &mails, "tom@example.org", GB).await;
    let b = s.browser().from(GB);
    let v = password_step(&b, "tom@example.org", PASSWORD).await.1;
    for _ in 0..5 {
        assert_eq!(
            b.post(
                "/api/login/code",
                json!({"flow": v["flow"], "code": "000000"})
            )
            .await
            .0,
            400
        );
    }
    let right = json!({"flow": v["flow"], "code": totp(&secret, 1)});
    assert_eq!(
        b.post("/api/login/code", right).await.0,
        400,
        "the flow is over after five tries"
    );
    // Many senders who know the password share one limit per account.
    let mut refused = false;
    for i in 0..30 {
        let c = s.browser().from(&format!("81.2.69.{}", 144 + i % 40));
        let (status, v) = password_step(&c, "tom@example.org", PASSWORD).await;
        assert_eq!(status, 200);
        refused |=
            c.post(
                "/api/login/code",
                json!({"flow": v["flow"], "code": "000000"}),
            )
            .await
            .0 == 429;
    }
    assert!(refused);
}

#[tokio::test]
async fn a_new_country_needs_a_code_by_mail() {
    let s = server_with_countries().await;
    let mara = first_admin(&s).await;
    let mails = Mailbox::open().await;
    connect_mail(&mara.browser, &mails).await;
    let (_, secret, _) = with_password(&s, &mara, &mails, "tom@example.org", GB).await;
    mails.clear();
    let b = s.browser().from(SE);
    let v = password_step(&b, "tom@example.org", PASSWORD).await.1;
    assert_eq!(
        mails.count("tom@example.org"),
        0,
        "nobody fills the mailbox with the password alone"
    );
    let (status, v2) = b
        .post(
            "/api/login/code",
            json!({"flow": v["flow"], "code": totp(&secret, 1)}),
        )
        .await;
    assert_eq!(status, 200);
    assert_eq!(
        v2["mail"],
        json!({"to": "t…@example.org", "reason": "country", "country": "SE"}),
        "{v2}"
    );
    assert_eq!(b.get("/api/me").await.0, 401);
    let mail = mails.wait("tom@example.org", "Schweden").await;
    assert!(
        mail.text.contains("/reset#"),
        "a way to change the password: {}",
        mail.text
    );
    assert!(mail.text.contains(" Uhr "), "when it was: {}", mail.text);
    let wrong = if mail.code() == "123456" {
        "123457"
    } else {
        "123456"
    };
    assert_eq!(
        b.post(
            "/api/login/mail-code",
            json!({"flow": v["flow"], "code": wrong})
        )
        .await
        .0,
        400
    );
    assert_eq!(
        b.post(
            "/api/login/mail-code",
            json!({"flow": v["flow"], "code": mail.code()})
        )
        .await
        .0,
        200
    );
    assert_eq!(b.get("/api/me").await.0, 200);
    // From now on Sweden is known.
    sqlx::query("UPDATE password_logins SET last_step = 0")
        .execute(&s.db)
        .await
        .unwrap();
    let b = s.browser().from(SE);
    let v = password_step(&b, "tom@example.org", PASSWORD).await.1;
    let (_, v) = b
        .post(
            "/api/login/code",
            json!({"flow": v["flow"], "code": totp(&secret, 0)}),
        )
        .await;
    assert_eq!(v["done"], true, "{v}");
    // Only the country is kept.
    let kept: Vec<String> =
        sqlx::query_scalar("SELECT country FROM known_countries ORDER BY country")
            .fetch_all(&s.db)
            .await
            .unwrap();
    assert!(
        kept.contains(&"GB".into()) && kept.contains(&"SE".into()),
        "{kept:?}"
    );
}

#[tokio::test]
async fn the_mail_code_ends_after_five_tries_or_ten_minutes_and_can_be_sent_again() {
    let s = server_with_countries().await;
    let mara = first_admin(&s).await;
    let mails = Mailbox::open().await;
    connect_mail(&mara.browser, &mails).await;
    let (_, secret, _) = with_password(&s, &mara, &mails, "tom@example.org", GB).await;
    let b = s.browser().from(SE);
    let v = password_step(&b, "tom@example.org", PASSWORD).await.1;
    b.ok(
        "/api/login/code",
        json!({"flow": v["flow"], "code": totp(&secret, 1)}),
    )
    .await;
    let first = mails.wait("tom@example.org", "Schweden").await.code();
    mails.clear();
    b.ok("/api/login/mail-code/resend", json!({"flow": v["flow"]}))
        .await;
    let second = mails.wait("tom@example.org", "Schweden").await.code();
    if first != second {
        assert_eq!(
            b.post(
                "/api/login/mail-code",
                json!({"flow": v["flow"], "code": first})
            )
            .await
            .0,
            400
        );
    }
    for _ in 0..3 {
        b.ok("/api/login/mail-code/resend", json!({"flow": v["flow"]}))
            .await;
    }
    assert_eq!(
        b.post("/api/login/mail-code/resend", json!({"flow": v["flow"]}))
            .await
            .0,
        429
    );
    let mut last = 0;
    for _ in 0..6 {
        last = b
            .post(
                "/api/login/mail-code",
                json!({"flow": v["flow"], "code": "000001"}),
            )
            .await
            .0
            .as_u16();
    }
    assert_eq!(last, 400);
    let minutes: i64 = sqlx::query_scalar("SELECT COALESCE(MAX(TIMESTAMPDIFF(MINUTE, UTC_TIMESTAMP(), expires_at)), 0) FROM flows WHERE kind = 'mail'")
        .fetch_one(&s.db).await.unwrap();
    assert!(minutes <= 10);
    assert_eq!(b.get("/api/me").await.0, 401);
}

#[tokio::test]
async fn wrong_passwords_slow_down_but_never_lock_the_owner_out() {
    let s = server_with_countries().await;
    let mara = first_admin(&s).await;
    let mails = Mailbox::open().await;
    connect_mail(&mara.browser, &mails).await;
    let (_, secret, _) = with_password(&s, &mara, &mails, "tom@example.org", GB).await;
    let attacker = s.browser().from("81.2.69.160");
    let mut seen = Vec::new();
    for _ in 0..8 {
        seen.push(
            password_step(&attacker, "tom@example.org", "wrong")
                .await
                .0
                .as_u16(),
        );
    }
    assert_eq!(seen[..5], [400; 5]);
    assert!(seen[5..].contains(&429), "{seen:?}");
    // The owner sits elsewhere and gets in at once, with one more code by mail.
    mails.clear();
    let b = s.browser().from(GB);
    let (status, v) = password_step(&b, "tom@example.org", PASSWORD).await;
    assert_eq!(status, 200, "{v}");
    let v2 = b
        .ok(
            "/api/login/code",
            json!({"flow": v["flow"], "code": totp(&secret, 1)}),
        )
        .await;
    assert_eq!(v2["mail"]["reason"], "failures", "{v2}");
    let code = mails.wait("tom@example.org", "falsch").await.code();
    b.ok(
        "/api/login/mail-code",
        json!({"flow": v["flow"], "code": code}),
    )
    .await;
    assert_eq!(b.get("/api/me").await.0, 200);
}

#[tokio::test]
async fn a_passkey_from_a_new_country_only_sends_a_note() {
    let s = server_with_countries().await;
    let mut mara = first_admin(&s).await;
    let mails = Mailbox::open().await;
    connect_mail(&mara.browser, &mails).await;
    let abroad = s.browser().from(SE);
    assert_eq!(mara.passkey.sign_in(&abroad).await.0, 200);
    mails.wait("mara@example.org", "Schweden").await;
    mails.clear();
    assert_eq!(mara.passkey.sign_in(&s.browser().from(SE)).await.0, 200);
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    assert_eq!(mails.count("mara@example.org"), 0, "known now");
}

#[tokio::test]
async fn a_recovery_code_replaces_a_lost_passkey_once() {
    let s = Server::start().await;
    let mara = first_admin(&s).await;
    let tom = invited(&s, &mara, "Tom", "tom@example.org").await;
    let b = s.browser();
    let body = |code: &str| json!({"email": "tom@example.org", "code": code});
    assert_eq!(
        b.post("/api/login/recovery", body("AAAA-BBBB-CCCC"))
            .await
            .0,
        400
    );
    assert_eq!(
        b.post(
            "/api/login/recovery",
            json!({"email": "mara@example.org", "code": tom.recovery_codes[0]})
        )
        .await
        .0,
        400
    );
    assert_eq!(
        b.post("/api/login/recovery", body(&tom.recovery_codes[0]))
            .await
            .0,
        200
    );
    let (_, me) = b.get("/api/me").await;
    assert_eq!(me["recovery_codes_left"], 9);
    assert_eq!(
        s.browser()
            .post("/api/login/recovery", body(&tom.recovery_codes[0]))
            .await
            .0,
        400
    );
    // The new passkey goes in right away.
    let start = b.ok("/api/account/passkeys/options", json!({})).await;
    let (mut key, credential) = Passkey::create(&start["options"], &b.origin);
    b.ok(
        "/api/account/passkeys",
        json!({"flow": start["flow"], "credential": credential, "name": "Neues Handy"}),
    )
    .await;
    assert_eq!(key.sign_in(&s.browser()).await.0, 200);
    // Guessing is limited per sender.
    let c = s.browser().from("203.0.113.50");
    let mut last = 0;
    for _ in 0..12 {
        last = c
            .post("/api/login/recovery", body("AAAA-BBBB-CCCC"))
            .await
            .0
            .as_u16();
    }
    assert_eq!(last, 429);
}

#[tokio::test]
async fn new_recovery_codes_replace_the_old_ones() {
    let s = Server::start().await;
    let mara = first_admin(&s).await;
    let tom = invited(&s, &mara, "Tom", "tom@example.org").await;
    let v = tom
        .browser
        .ok("/api/account/recovery-codes", json!({}))
        .await;
    assert_eq!(v["recovery_codes"].as_array().unwrap().len(), 10);
    let old = json!({"email": "tom@example.org", "code": tom.recovery_codes[3]});
    assert_eq!(s.browser().post("/api/login/recovery", old).await.0, 400);
    let kept: Vec<String> = sqlx::query_scalar("SELECT code_hash FROM recovery_codes")
        .fetch_all(&s.db)
        .await
        .unwrap();
    assert!(
        !kept
            .iter()
            .any(|k| k.contains(v["recovery_codes"][0].as_str().unwrap()))
    );
    assert_eq!(
        mara.browser
            .post("/api/account/recovery-codes", json!({}))
            .await
            .0,
        403,
        "not for admins"
    );
}

#[tokio::test]
async fn important_changes_ask_again_who_it_is() {
    let s = Server::start().await;
    let mut mara = first_admin(&s).await;
    sqlx::query("UPDATE sessions SET confirmed_at = UTC_TIMESTAMP() - INTERVAL 16 MINUTE")
        .execute(&s.db)
        .await
        .unwrap();
    let b = mara.browser.clone();
    for (method, path, body) in [
        (Method::POST, "/api/account/passkeys/options", json!({})),
        (Method::DELETE, "/api/account/passkeys/1", Value::Null),
        (Method::DELETE, "/api/account", json!({"confirm": true})),
        (
            Method::PUT,
            "/api/admin/mail",
            json!({"host": "h", "port": 25, "security": "none", "from": "a@example.org"}),
        ),
        (
            Method::PATCH,
            "/api/admin/users/1",
            json!({"is_admin": true}),
        ),
        (Method::POST, "/api/admin/users/1/setup-link", json!({})),
        (
            Method::DELETE,
            "/api/admin/users/1",
            json!({"confirm": true}),
        ),
    ] {
        let (status, v) = b.send(method.clone(), path, body).await;
        assert_eq!(
            (status.as_u16(), &v["code"]),
            (403, &json!("confirm_identity")),
            "{method} {path} {v}"
        );
    }
    let start = b
        .ok("/api/account/confirm/passkey/options", json!({}))
        .await;
    let credential = mara.passkey.answer(&start["options"], &b.origin);
    b.ok(
        "/api/account/confirm/passkey",
        json!({"flow": start["flow"], "credential": credential}),
    )
    .await;
    b.ok("/api/account/passkeys/options", json!({})).await;
}

#[tokio::test]
async fn somebody_elses_passkey_confirms_nothing() {
    let s = Server::start().await;
    let mara = first_admin(&s).await;
    let mut tom = invited(&s, &mara, "Tom", "tom@example.org").await;
    let b = &mara.browser;
    let start = b
        .ok("/api/account/confirm/passkey/options", json!({}))
        .await;
    let credential = tom.passkey.answer(&start["options"], &b.origin);
    assert_eq!(
        b.post(
            "/api/account/confirm/passkey",
            json!({"flow": start["flow"], "credential": credential})
        )
        .await
        .0,
        400
    );
}

#[tokio::test]
async fn passkeys_can_be_named_and_removed_but_not_the_last_way_in() {
    let s = Server::start().await;
    let mara = first_admin(&s).await;
    let tom = invited(&s, &mara, "Tom", "tom@example.org").await;
    let b = &tom.browser;
    let (_, v) = b.get("/api/account/security").await;
    let id = v["passkeys"][0]["id"].as_u64().unwrap();
    assert_eq!(
        b.send(
            Method::PATCH,
            &format!("/api/account/passkeys/{id}"),
            json!({"name": "Handy"})
        )
        .await
        .0,
        200
    );
    let (status, _) = b
        .send(
            Method::DELETE,
            &format!("/api/account/passkeys/{id}"),
            Value::Null,
        )
        .await;
    assert_eq!(status, 400, "the last way in");
    let start = b.ok("/api/account/passkeys/options", json!({})).await;
    let (_, credential) = Passkey::create(&start["options"], &b.origin);
    b.ok(
        "/api/account/passkeys",
        json!({"flow": start["flow"], "credential": credential, "name": "Rechner"}),
    )
    .await;
    assert_eq!(
        b.send(
            Method::DELETE,
            &format!("/api/account/passkeys/{id}"),
            Value::Null
        )
        .await
        .0,
        200
    );
    let (_, v) = b.get("/api/account/security").await;
    assert_eq!(v["passkeys"].as_array().unwrap().len(), 1);
    assert_eq!(v["passkeys"][0]["name"], "Rechner");
    // Nobody reaches into another account.
    let theirs = v["passkeys"][0]["id"].as_u64().unwrap();
    assert_eq!(
        mara.browser
            .send(
                Method::PATCH,
                &format!("/api/account/passkeys/{theirs}"),
                json!({"name": "x"})
            )
            .await
            .0,
        404
    );
    assert_eq!(
        mara.browser
            .send(
                Method::DELETE,
                &format!("/api/account/passkeys/{theirs}"),
                Value::Null
            )
            .await
            .0,
        404
    );
}

#[tokio::test]
async fn sessions_end_when_told_and_when_somebody_is_blocked() {
    let s = Server::start().await;
    let mara = first_admin(&s).await;
    let mut tom = invited(&s, &mara, "Tom", "tom@example.org").await;
    let second = s.browser();
    tom.passkey.sign_in(&second).await;
    let (_, v) = tom.browser.get("/api/account/security").await;
    assert_eq!(v["sessions"].as_array().unwrap().len(), 2);
    tom.browser
        .ok("/api/account/sessions/end-others", json!({}))
        .await;
    assert_eq!(second.get("/api/me").await.0, 401);
    assert_eq!(tom.browser.get("/api/me").await.0, 200);
    tom.browser.ok("/api/logout", json!({})).await;
    assert_eq!(tom.browser.get("/api/me").await.0, 401);
    tom.passkey.sign_in(&second).await;
    let (_, users) = mara.browser.get("/api/admin/users").await;
    let id = users["users"]
        .as_array()
        .unwrap()
        .iter()
        .find(|u| u["name"] == "Tom")
        .unwrap()["id"]
        .clone();
    assert_eq!(
        mara.browser
            .send(
                Method::PATCH,
                &format!("/api/admin/users/{id}"),
                json!({"is_blocked": true})
            )
            .await
            .0,
        200
    );
    assert_eq!(second.get("/api/me").await.0, 401);
    assert_eq!(tom.passkey.sign_in(&second).await.0, 400);
    let code = json!({"email": "tom@example.org", "code": tom.recovery_codes[0]});
    assert_eq!(second.post("/api/login/recovery", code).await.0, 400);
}

#[tokio::test]
async fn the_cookie_is_out_of_reach_for_scripts_and_other_sites() {
    let s = Server::start().await;
    let mut mara = first_admin(&s).await;
    let b = s.browser();
    let start = b.ok("/api/login/passkey/options", json!({})).await;
    let credential = mara.passkey.answer(&start["options"], &b.origin);
    let r = b
        .request(Method::POST, "/api/login/passkey")
        .json(&json!({"flow": start["flow"], "credential": credential}))
        .send()
        .await
        .unwrap();
    let cookie = r.headers()["set-cookie"].to_str().unwrap().to_string();
    for part in ["HttpOnly", "SameSite=Strict", "Path=/"] {
        assert!(cookie.contains(part), "{cookie}");
    }
    let stored: Vec<String> = sqlx::query_scalar("SELECT token_hash FROM sessions")
        .fetch_all(&s.db)
        .await
        .unwrap();
    let value = cookie.split(['=', ';']).nth(1).unwrap();
    assert!(!stored.iter().any(|h| h == value));
    for origin in [
        "https://evil.example",
        "null",
        "http://localhost",
        "http://localhost:1",
    ] {
        let r = mara
            .browser
            .request(Method::POST, "/api/logout")
            .headers(
                [("origin".parse().unwrap(), origin.parse().unwrap())]
                    .into_iter()
                    .collect(),
            )
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 403, "{origin}");
    }
    assert_eq!(mara.browser.get("/api/me").await.0, 200);
}

#[tokio::test]
async fn admins_have_a_passkey_and_no_password() {
    let s = server_with_countries().await;
    let mara = first_admin(&s).await;
    let mails = Mailbox::open().await;
    connect_mail(&mara.browser, &mails).await;
    let (tom, _, _) = with_password(&s, &mara, &mails, "tom@example.org", GB).await;
    let (_, users) = mara.browser.get("/api/admin/users").await;
    let id = users["users"]
        .as_array()
        .unwrap()
        .iter()
        .find(|u| u["name"] == "Tom")
        .unwrap()["id"]
        .clone();
    let path = format!("/api/admin/users/{id}");
    assert_eq!(
        mara.browser
            .send(Method::PATCH, &path, json!({"is_admin": true}))
            .await
            .0,
        400,
        "needs a passkey first"
    );
    let start = tom.ok("/api/account/passkeys/options", json!({})).await;
    let (mut passkey, credential) = Passkey::create(&start["options"], &tom.origin);
    tom.ok(
        "/api/account/passkeys",
        json!({"flow": start["flow"], "credential": credential, "name": "Handy"}),
    )
    .await;
    assert_eq!(
        mara.browser
            .send(Method::PATCH, &path, json!({"is_admin": true}))
            .await
            .0,
        200
    );
    assert_eq!(
        password_step(&s.browser().from(GB), "tom@example.org", PASSWORD)
            .await
            .0,
        400
    );
    assert_eq!(tom.get("/api/me").await.0, 401, "signed in by password");
    passkey.sign_in(&tom).await;
    assert_eq!(
        tom.post("/api/account/password", json!({"password": PASSWORD}))
            .await
            .0,
        403
    );
    // One admin has to remain.
    let me = users["users"]
        .as_array()
        .unwrap()
        .iter()
        .find(|u| u["name"] == "Mara")
        .unwrap()["id"]
        .clone();
    assert_eq!(
        mara.browser
            .send(Method::PATCH, &path, json!({"is_admin": false}))
            .await
            .0,
        200
    );
    for body in [json!({"is_admin": false}), json!({"is_blocked": true})] {
        assert_eq!(
            mara.browser
                .send(Method::PATCH, &format!("/api/admin/users/{me}"), body)
                .await
                .0,
            400
        );
    }
    assert_eq!(
        mara.browser
            .send(Method::DELETE, "/api/account", json!({"confirm": true}))
            .await
            .0,
        400
    );
}

#[tokio::test]
async fn a_forgotten_password_is_reset_by_mail_and_the_second_factor_stays() {
    let s = server_with_countries().await;
    let mara = first_admin(&s).await;
    let mails = Mailbox::open().await;
    connect_mail(&mara.browser, &mails).await;
    let (old, secret, _) = with_password(&s, &mara, &mails, "tom@example.org", GB).await;
    let b = s.browser().from(GB);
    let known = b
        .ok("/api/password-reset", json!({"email": "tom@example.org"}))
        .await;
    let unknown = b
        .ok(
            "/api/password-reset",
            json!({"email": "nobody@example.org"}),
        )
        .await;
    let admin = b
        .ok("/api/password-reset", json!({"email": "mara@example.org"}))
        .await;
    assert!(known == unknown && known == admin);
    let token = token_of(&mails.wait("tom@example.org", "/reset#").await.link());
    assert_eq!(
        b.post(
            "/api/password-reset/finish",
            json!({"token": token, "password": "short"})
        )
        .await
        .0,
        400
    );
    b.ok(
        "/api/password-reset/finish",
        json!({"token": token, "password": "another long password"}),
    )
    .await;
    assert_eq!(
        b.post(
            "/api/password-reset/finish",
            json!({"token": token, "password": "another long password"})
        )
        .await
        .0,
        404
    );
    assert_eq!(
        old.get("/api/me").await.0,
        401,
        "all devices are signed out"
    );
    assert_eq!(
        b.get("/api/me").await.0,
        401,
        "no sign-in without the second factor"
    );
    assert_eq!(password_step(&b, "tom@example.org", PASSWORD).await.0, 400);
    let v = password_step(&b, "tom@example.org", "another long password")
        .await
        .1;
    b.ok(
        "/api/login/code",
        json!({"flow": v["flow"], "code": totp(&secret, 1)}),
    )
    .await;
    assert_eq!(mails.count("nobody@example.org"), 0);
    for i in 0..12 {
        let last = b
            .post("/api/password-reset", json!({"email": "tom@example.org"}))
            .await
            .0;
        assert!(last == 200 || i > 3);
    }
    assert!(
        mails.count("tom@example.org") < 12,
        "nobody can flood a mailbox"
    );
}

#[tokio::test]
async fn open_registration_confirms_the_address() {
    let s = Server::start().await;
    let mara = first_admin(&s).await;
    let b = s.browser();
    let ask = json!({"email": "lea@example.org"});
    assert_eq!(
        b.post("/api/register/request", ask.clone()).await.0,
        403,
        "invitation only by default"
    );
    let open = json!({"registration": "open"});
    assert_eq!(
        mara.browser
            .send(Method::PUT, "/api/admin/settings", open.clone())
            .await
            .0,
        400,
        "needs mails"
    );
    let mails = Mailbox::open().await;
    connect_mail(&mara.browser, &mails).await;
    assert_eq!(
        mara.browser
            .send(Method::PUT, "/api/admin/settings", open)
            .await
            .0,
        200
    );
    assert_eq!(b.get("/api/server").await.1["registration"], "open");
    let new = b.ok("/api/register/request", ask).await;
    let known = b
        .ok(
            "/api/register/request",
            json!({"email": "mara@example.org"}),
        )
        .await;
    assert_eq!(new, known, "does not tell who has an account");
    mails.wait("mara@example.org", "schon ein Konto").await;
    let token = token_of(&mails.wait("lea@example.org", "/invite#").await.link());
    // The link stands for this address and no other.
    let (status, _) = b
        .post(
            "/api/register/start",
            json!({"token": token, "name": "Lea", "email": "other@example.org"}),
        )
        .await;
    assert_eq!(status, 400);
    let lea = join(b, &token, "Lea", "lea@example.org").await;
    assert_eq!(lea.browser.get("/api/me").await.1["user"]["name"], "Lea");
}

#[tokio::test]
async fn another_address_than_the_invited_one_is_confirmed_by_code() {
    let s = Server::start().await;
    let mara = first_admin(&s).await;
    let mails = Mailbox::open().await;
    connect_mail(&mara.browser, &mails).await;
    let v = mara.browser.ok("/api/admin/invitations", json!({})).await;
    let token = token_of(v["link"].as_str().unwrap());
    let b = s.browser();
    let flow = b
        .ok(
            "/api/register/start",
            json!({"token": token, "name": "Tom", "email": "tom@example.org"}),
        )
        .await;
    assert_eq!(flow["mail_code"], true);
    let options = json!({"flow": flow["flow"]});
    assert_eq!(
        b.post("/api/register/passkey/options", options.clone())
            .await
            .0,
        400,
        "first the code"
    );
    let code = mails.wait("tom@example.org", "Code").await.code();
    b.ok(
        "/api/register/mail-code",
        json!({"flow": flow["flow"], "code": code}),
    )
    .await;
    finish_with_passkey(b, &flow["flow"]).await;
}

#[tokio::test]
async fn an_account_can_be_changed_and_deleted_by_its_owner() {
    let s = Server::start().await;
    let mara = first_admin(&s).await;
    let tom = invited(&s, &mara, "Tom", "tom@example.org").await;
    let mails = Mailbox::open().await;
    connect_mail(&mara.browser, &mails).await;
    let b = &tom.browser;
    assert_eq!(
        b.send(Method::PATCH, "/api/account", json!({"name": "Thomas"}))
            .await
            .0,
        200
    );
    assert_eq!(b.get("/api/me").await.1["user"]["name"], "Thomas");
    assert_eq!(
        b.send(Method::PATCH, "/api/account", json!({"name": "  "}))
            .await
            .0,
        400
    );
    assert_eq!(
        b.send(Method::DELETE, "/api/account", json!({})).await.0,
        400,
        "asks first"
    );
    assert_eq!(
        b.send(Method::DELETE, "/api/account", json!({"confirm": true}))
            .await
            .0,
        200
    );
    assert_eq!(b.get("/api/me").await.0, 401);
    // The mail says what is gone and what stays: links for bike computers are not deleted with the account.
    let mail = mails.wait("tom@example.org", "wurden gelöscht").await.text;
    for sentence in [
        "dein Konto beim Routenplaner, deine Routen und deine Ausfahrten wurden gelöscht.",
        "Links für den Radcomputer gelten noch bis zu 30 Tage.",
    ] {
        assert!(mail.contains(sentence), "{mail}");
    }
    for table in ["passkeys", "sessions", "recovery_codes", "known_countries"] {
        let left: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!("SELECT COUNT(*) FROM {table} t JOIN users u ON u.id = t.user_id WHERE u.name = 'Thomas'")))
            .fetch_one(&s.db).await.unwrap();
        assert_eq!(left, 0, "{table}");
    }
}

#[tokio::test]
async fn an_admin_helps_somebody_back_in_without_getting_in() {
    let s = Server::start().await;
    let mara = first_admin(&s).await;
    let tom = invited(&s, &mara, "Tom", "tom@example.org").await;
    let (_, users) = mara.browser.get("/api/admin/users").await;
    let id = users["users"]
        .as_array()
        .unwrap()
        .iter()
        .find(|u| u["name"] == "Tom")
        .unwrap()["id"]
        .clone();
    let v = mara
        .browser
        .ok(&format!("/api/admin/users/{id}/setup-link"), json!({}))
        .await;
    assert!(
        v["link"].as_str().is_some(),
        "no mail server: handed over by hand"
    );
    let mails = Mailbox::open().await;
    connect_mail(&mara.browser, &mails).await;
    let v = mara
        .browser
        .ok(&format!("/api/admin/users/{id}/setup-link"), json!({}))
        .await;
    assert_eq!(v["sent"], true);
    assert!(
        v.get("link").is_none_or(Value::is_null),
        "goes to its owner only: {v}"
    );
    let token = token_of(&mails.wait("tom@example.org", "/setup#").await.link());
    let b = s.browser();
    let flow = b.ok("/api/register/start", json!({"token": token})).await;
    let back = finish_with_passkey(b, &flow["flow"]).await;
    assert_eq!(back.recovery_codes.len(), 10);
    assert_eq!(
        back.browser.get("/api/me").await.1["user"]["email"],
        "tom@example.org"
    );
    assert_eq!(
        tom.browser.get("/api/me").await.0,
        401,
        "old devices are signed out"
    );
}

#[tokio::test]
async fn mail_settings_keep_their_password_secret() {
    let s = Server::start().await;
    let mara = first_admin(&s).await;
    let mails = Mailbox::open().await;
    let settings = json!({"host": "127.0.0.1", "port": mails.port, "security": "none", "from": "routes@example.org", "user": "", "password": "geheim-123"});
    assert_eq!(
        mara.browser
            .send(Method::PUT, "/api/admin/mail", settings)
            .await
            .0,
        200
    );
    let (_, v) = mara.browser.get("/api/admin/mail").await;
    assert_eq!(v["has_password"], true);
    assert!(!v.to_string().contains("geheim"));
    let sealed: Vec<u8> =
        sqlx::query_scalar("SELECT sealed FROM server_settings WHERE name = 'mail_password'")
            .fetch_one(&s.db)
            .await
            .unwrap();
    assert!(!String::from_utf8_lossy(&sealed).contains("geheim"));
    mara.browser.ok("/api/admin/mail/test", json!({})).await;
    mails.wait("mara@example.org", "Testmail").await;
    // Another server does not get the stored password by accident.
    let moved = json!({"host": "localhost", "port": mails.port, "security": "none", "from": "routes@example.org"});
    assert_eq!(
        mara.browser
            .send(Method::PUT, "/api/admin/mail", moved)
            .await
            .0,
        200
    );
    assert_eq!(
        mara.browser.get("/api/admin/mail").await.1["has_password"],
        false
    );
    let broken =
        json!({"host": "127.0.0.1", "port": 1, "security": "none", "from": "routes@example.org"});
    assert_eq!(
        mara.browser
            .send(Method::PUT, "/api/admin/mail", broken)
            .await
            .0,
        200
    );
    let (status, v) = mara.browser.post("/api/admin/mail/test", json!({})).await;
    assert_eq!(status, 503, "{v}");
}

#[tokio::test]
async fn the_overview_shows_numbers_but_no_places() {
    let s = server_with_countries().await;
    let mut mara = first_admin(&s).await;
    let b = s.browser().from(GB);
    mara.passkey.sign_in(&b).await;
    let (_, v) = b.get("/api/admin/overview").await;
    assert_eq!(v["accounts"]["total"], 1);
    assert_eq!(v["your_country"], "GB", "{v}");
    assert!(
        v["traffic"].is_array() && v["storage"]["database_bytes"].as_u64().unwrap() > 0,
        "{v}"
    );
    assert_eq!(v["version"], env!("CARGO_PKG_VERSION"));
}
