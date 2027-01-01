//! Who runs the server and what happens to data: everybody reads it, admins fill it in, gaps are named.

mod common;
use common::Server;
use common::assistant::Assistant;
use common::people::{first_admin, invited};
use reqwest::Method;
use serde_json::{Value, json};

const PUBLIC: &str = "/api/operator";
const ADMIN: &str = "/api/admin/operator";

fn filled() -> Value {
    json!({
        "name": "  Mara   Muster ", "address": "Hauptstraße 1, 38855 Wernigerode", "email": "mara@example.org",
        "access_log": "days", "access_log_days": 7, "server_host": "Beispiel Hosting, Deutschland",
        "mail_host": "", "storage_host": "", "feedback_host": "", "feedback_assistants": "", "feedback_kept": "",
        "admin_assistants": "", "outside_eu": "", "backup_days": 30, "source_url": "",
    })
}

fn with(name: &str, value: Value) -> Value {
    let mut all = filled();
    all[name] = value;
    all
}

#[tokio::test]
async fn everybody_reads_what_an_admin_filled_in() {
    let s = Server::start().await;
    let mara = first_admin(&s).await;

    // Before anything is filled in, the page says so, to people without an account as well.
    let (status, empty) = s.browser().get(PUBLIC).await;
    assert_eq!(status, 200, "{empty}");
    assert_eq!(empty["operator"]["name"], "", "{empty}");
    let always = json!([
        "name",
        "address",
        "email",
        "access_log",
        "server_host",
        "backup_days"
    ]);
    assert_eq!(empty["missing"], always, "{empty}");
    let (_, overview) = mara.browser.get("/api/admin/overview").await;
    assert_eq!(overview["operator_missing"], always, "{overview}");

    let (status, saved) = mara.browser.send(Method::PUT, ADMIN, filled()).await;
    assert_eq!(status, 200, "{saved}");
    let (_, read) = s.browser().get(PUBLIC).await;
    assert_eq!(read["operator"]["name"], "Mara Muster");
    assert_eq!(read["operator"]["access_log_days"], 7);
    assert_eq!(read["missing"], json!([]), "{read}");
    assert_eq!(read["version"], env!("CARGO_PKG_VERSION"));
    for fact in ["has_mail", "has_s3", "has_feedback", "has_admin_assistant"] {
        assert_eq!(read[fact], false, "{fact}: {read}");
    }

    // Changing it and leaving gaps is possible, the gaps are named again.
    mara.browser
        .send(Method::PUT, ADMIN, with("address", json!("")))
        .await;
    let (_, read) = s.browser().get(PUBLIC).await;
    assert_eq!(read["missing"], json!(["address"]), "{read}");
}

#[tokio::test]
async fn what_is_switched_on_needs_an_answer_too() {
    let s = Server::start().await;
    let mara = first_admin(&s).await;
    let all = json!({"mail_host": "Mailhaus, Deutschland", "admin_assistants": ""});
    let mut stored = filled();
    stored["mail_host"] = all["mail_host"].clone();
    mara.browser.send(Method::PUT, ADMIN, stored).await;
    // No mails are sent, so nobody reads about a provider. The admin finds the entry again.
    assert_eq!(s.browser().get(PUBLIC).await.1["operator"]["mail_host"], "");
    let (_, form) = mara.browser.get(ADMIN).await;
    assert_eq!(form["operator"]["mail_host"], "Mailhaus, Deutschland");

    for (name, value) in [
        (
            "mail",
            r#"{"host":"h","port":25,"security":"none","from":"a@example.org","user":""}"#,
        ),
        (
            "s3",
            r#"{"endpoint":"https://s3.example.org","region":"eu","bucket":"maps","access_key":"k"}"#,
        ),
        (
            "todolino",
            r#"{"address":"https://todo.example.org","project":{"id":"p","name":"P"}}"#,
        ),
    ] {
        sqlx::query("INSERT INTO server_settings (name, value) VALUES (?, ?)")
            .bind(name)
            .bind(value)
            .execute(&s.db)
            .await
            .unwrap();
    }
    let assistant = Assistant::connect(&s, &mara, "admin").await;
    let (_, read) = s.browser().get(PUBLIC).await;
    assert_eq!(read["operator"]["mail_host"], "Mailhaus, Deutschland");
    assert_eq!(
        read["missing"],
        json!([
            "storage_host",
            "feedback_host",
            "feedback_kept",
            "admin_assistants"
        ]),
        "{read}"
    );

    // Assistants read it, but only a person in the app says who is responsible.
    let told = assistant.call("operator_read", json!({})).await.unwrap();
    assert_eq!(told["operator"]["name"], "Mara Muster");
    assert!(
        !assistant
            .tools()
            .await
            .iter()
            .any(|t| t.starts_with("operator_") && t != "operator_read")
    );
}

#[tokio::test]
async fn wrong_entries_are_named_and_only_admins_write() {
    let s = Server::start().await;
    let mara = first_admin(&s).await;
    let tom = invited(&s, &mara, "Tom", "tom@example.org").await;
    for (name, value) in [
        ("name", json!("M".repeat(301))),
        ("name", json!("Mara\u{202e}Muster")),
        ("email", json!("mara")),
        ("access_log", json!("maybe")),
        ("access_log_days", Value::Null),
        ("access_log_days", json!(0)),
        ("backup_days", json!(4000)),
        ("source_url", json!("javascript:alert(1)")),
        ("source_url", json!("http://example.org")),
    ] {
        let (status, v) = mara
            .browser
            .send(Method::PUT, ADMIN, with(name, value.clone()))
            .await;
        assert_eq!(
            (status.as_u16(), &v["field"]),
            (400, &json!(name)),
            "{name} {value}: {v}"
        );
    }
    for method in [Method::GET, Method::PUT] {
        let body = if method == Method::GET {
            Value::Null
        } else {
            filled()
        };
        assert_eq!(
            s.browser()
                .send(method.clone(), ADMIN, body.clone())
                .await
                .0,
            401
        );
        assert_eq!(tom.browser.send(method, ADMIN, body).await.0, 403);
    }
    sqlx::query("UPDATE sessions SET confirmed_at = UTC_TIMESTAMP() - INTERVAL 16 MINUTE")
        .execute(&s.db)
        .await
        .unwrap();
    let (_, v) = mara.browser.send(Method::PUT, ADMIN, filled()).await;
    assert_eq!(v["code"], "confirm_identity");
    assert_eq!(s.browser().get(PUBLIC).await.1["operator"]["name"], "");
}

#[tokio::test]
async fn the_page_says_when_wishes_go_to_an_ai_outside() {
    let s = Server::start().await;
    assert_eq!(
        s.browser().get(PUBLIC).await.1["has_ai"],
        false,
        "the stand-in runs on this server"
    );
    let with_key = Server::with(&[("ROUTE_PLANNER_AI_KEY", "test-key")]).await;
    assert_eq!(with_key.browser().get(PUBLIC).await.1["has_ai"], true);
}
