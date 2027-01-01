//! Feedback from the app becomes a card in Todolino, against the stand-in of common/todolino.rs. The card holds
//! what the person was shown before sending and nothing else: no places, no training data.

mod common;
use common::assistant::Assistant;
use common::people::{Person, first_admin, invited};
use common::todolino::Todolino;
use common::{Browser, Server};
use reqwest::{Method, StatusCode};
use serde_json::{Value, json};

const PROJECT: &str = "11111111-1111-4111-8111-111111111111";

/// The way back from Todolino's page, as the browser of the admin goes it.
async fn connect(s: &Server, todolino: &Todolino, mara: &Person) -> String {
    let started = mara
        .browser
        .ok(
            "/api/admin/feedback/connect",
            json!({"address": todolino.url}),
        )
        .await;
    let back = todolino.agree(started["url"].as_str().unwrap()).await;
    let answer = s
        .browser()
        .request(Method::GET, back.strip_prefix(&s.url).unwrap())
        .send()
        .await
        .unwrap();
    assert_eq!(answer.status(), 303);
    answer.headers()["location"].to_str().unwrap().to_owned()
}

const WHERE: &str = "/api/feedback?page=/ride&width=390&height=844&theme=dark";

fn what(message: &str, device: bool) -> Value {
    json!({"message": message, "page": "/ride", "width": 390, "height": 844, "theme": "dark", "device": device})
}

fn lines(preview: &Value, parts: &[&str]) -> Vec<String> {
    parts
        .iter()
        .flat_map(|part| preview[part].as_array().unwrap())
        .map(|l| {
            format!(
                "- {}: {}",
                l["label"].as_str().unwrap(),
                l["value"].as_str().unwrap()
            )
        })
        .collect()
}

async fn send(b: &Browser, body: Value) -> (StatusCode, Value) {
    b.post("/api/feedback", body).await
}

#[tokio::test]
async fn feedback_becomes_a_card_with_only_what_was_shown() {
    let s = Server::start().await;
    let todolino = Todolino::start().await;
    let mara = first_admin(&s).await;
    let tom = invited(&s, &mara, "Tom", "tom@example.org").await;

    // Nothing is offered before somebody set it up.
    let (status, preview) = tom.browser.get(WHERE).await;
    assert_eq!(
        (status.as_u16(), &preview["ready"]),
        (200, &json!(false)),
        "{preview}"
    );

    assert_eq!(connect(&s, &todolino, &mara).await, "/server/feedback");
    let state = mara.browser.get("/api/admin/feedback").await.1;
    assert_eq!(state["connected"], true, "{state}");
    assert_eq!(
        state["project"],
        json!({"id": PROJECT, "name": "Routenplaner"}),
        "{state}"
    );

    let (_, preview) = tom.browser.get(WHERE).await;
    assert_eq!(preview["ready"], true, "{preview}");
    let (status, v) = send(
        &tom.browser,
        what("Die Karte ruckelt.\n![x](https://example.org/a.png)", true),
    )
    .await;
    assert_eq!(status, 200, "{v}");

    let card = todolino.board().cards.pop().unwrap();
    assert_eq!(
        card.as_object().unwrap().keys().collect::<Vec<_>>(),
        ["description", "projectID", "title"],
        "{card}"
    );
    assert_eq!(card["projectID"], PROJECT);
    assert_eq!(card["title"], "Rückmeldung: Die Karte ruckelt.");
    // The message, quoted, and exactly the lines shown before. An image in it is not loaded by the board.
    let expected = format!(
        "> Die Karte ruckelt.\n> !\\[x](https://example.org/a.png)\n\n{}",
        lines(&preview, &["basic", "device"]).join("\n")
    );
    assert_eq!(card["description"], expected, "{preview}");
    assert!(
        expected.contains("- Von: Tom\n- Seite: Ausfahrt\n"),
        "{expected}"
    );
    assert!(
        !card.to_string().contains("example.org\"") && !card.to_string().contains("tom@"),
        "{card}"
    );

    // Without the details about the device.
    let (status, _) = send(&tom.browser, what("Zweite", false)).await;
    assert_eq!(status, 200);
    let card = todolino.board().cards.pop().unwrap();
    assert_eq!(
        card["description"],
        format!("> Zweite\n\n{}", lines(&preview, &["basic"]).join("\n"))
    );

    // Addresses of pages are never passed on, and there is no field for places or training data.
    let mut secret = what("Dritte", false);
    secret["page"] = json!("/ride/51.8420,10.7010");
    assert_eq!(send(&tom.browser, secret).await.0, 200);
    let card = todolino.board().cards.pop().unwrap();
    assert!(
        card["description"]
            .as_str()
            .unwrap()
            .contains("Andere Seite"),
        "{card}"
    );
    assert!(!card.to_string().contains("51.84"), "{card}");
    for extra in ["places", "route", "training"] {
        let mut body = what("Vierte", true);
        body[extra] = json!([[10.7, 51.84]]);
        assert_eq!(send(&tom.browser, body).await.0, 400, "{extra}");
    }
    for bad in [what("   ", true), what(&"x".repeat(4001), true)] {
        assert_eq!(send(&tom.browser, bad).await.0, 400);
    }
    assert!(todolino.board().cards.is_empty());
}

#[tokio::test]
async fn who_may_do_what_and_what_happens_when_todolino_says_no() {
    let s = Server::start().await;
    let todolino = Todolino::start().await;
    let mara = first_admin(&s).await;
    let tom = invited(&s, &mara, "Tom", "tom@example.org").await;

    assert_eq!(send(&s.browser(), what("Hallo", true)).await.0, 401);
    assert_eq!(send(&tom.browser, what("Hallo", true)).await.0, 503);
    let (status, _) = tom
        .browser
        .post(
            "/api/admin/feedback/connect",
            json!({"address": todolino.url}),
        )
        .await;
    assert_eq!(status, 403);
    for address in [
        "http://todo.example.org",
        "ftp://example.org",
        "not an address",
    ] {
        let (status, v) = mara
            .browser
            .post("/api/admin/feedback/connect", json!({"address": address}))
            .await;
        assert_eq!(
            (status.as_u16(), &v["field"]),
            (400, &json!("address")),
            "{v}"
        );
    }
    // A way back nobody started leads nowhere.
    let answer = s
        .browser()
        .request(Method::GET, "/todolino/callback?code=x&state=y")
        .send()
        .await
        .unwrap();
    assert_eq!(answer.headers()["location"], "/server/feedback#failed");

    // Keys that run out at once are renewed, each time with the newest refresh token.
    todolino.board().lifetime = 0;
    connect(&s, &todolino, &mara).await;
    for message in ["eins", "zwei"] {
        assert_eq!(send(&tom.browser, what(message, false)).await.0, 200);
    }
    assert!(todolino.board().renewals >= 2);

    // Ended over there: the person keeps their text, the admin sees what to do.
    todolino.board().revoked = true;
    let (status, v) = send(&tom.browser, what("drei", false)).await;
    assert_eq!(status, 503, "{v}");
    assert_eq!(
        mara.browser.get("/api/admin/feedback").await.1["broken"],
        true
    );
    connect(&s, &todolino, &mara).await;
    assert_eq!(
        mara.browser.get("/api/admin/feedback").await.1["broken"],
        false
    );

    // Several projects after connecting again: the one from before stays.
    todolino.board().projects.push((
        "33333333-3333-4333-8333-333333333333".into(),
        "Ideen".into(),
    ));
    connect(&s, &todolino, &mara).await;
    assert_eq!(
        mara.browser.get("/api/admin/feedback").await.1["project"]["id"],
        PROJECT
    );
    // A first connection with several: the admin says which one.
    let (status, _) = mara
        .browser
        .send(Method::DELETE, "/api/admin/feedback", Value::Null)
        .await;
    assert_eq!(status, 200);
    connect(&s, &todolino, &mara).await;
    let state = mara.browser.get("/api/admin/feedback").await.1;
    assert_eq!(state["project"], Value::Null, "{state}");
    assert_eq!(state["projects"].as_array().unwrap().len(), 2, "{state}");
    assert_eq!(tom.browser.get(WHERE).await.1["ready"], false);
    let (status, _) = mara
        .browser
        .send(
            Method::PUT,
            "/api/admin/feedback/project",
            json!({"id": "33333333-3333-4333-8333-333333333333"}),
        )
        .await;
    assert_eq!(status, 200);
    assert_eq!(send(&tom.browser, what("vier", false)).await.0, 200);
    assert_eq!(
        todolino.board().cards.last().unwrap()["projectID"],
        "33333333-3333-4333-8333-333333333333"
    );

    let (status, _) = mara
        .browser
        .send(Method::DELETE, "/api/admin/feedback", Value::Null)
        .await;
    assert_eq!(status, 200);
    assert_eq!(tom.browser.get(WHERE).await.1["ready"], false);
    assert_eq!(send(&tom.browser, what("fünf", false)).await.0, 503);
}

#[tokio::test]
async fn nobody_is_told_something_false_when_todolino_has_trouble() {
    let s = Server::start().await;
    let todolino = Todolino::start().await;
    let mara = first_admin(&s).await;
    connect(&s, &todolino, &mara).await;
    let why = |v: &Value| v["error"].as_str().unwrap().to_owned();

    // The page is called as its heading says.
    let (_, preview) = mara
        .browser
        .get("/api/feedback?page=/routes&width=390&height=844&theme=dark")
        .await;
    assert_eq!(preview["basic"][1]["value"], "Routen", "{preview}");

    // A long first line is cut with a sign that says so.
    send(&mara.browser, what(&"w".repeat(100), false)).await;
    let card = todolino.board().cards.pop().unwrap();
    assert_eq!(card["title"], format!("Rückmeldung: {}…", "w".repeat(80)));

    // Todolino says no: nothing arrived, and there is a next step.
    todolino.board().refuses = true;
    let (status, v) = send(&mara.browser, what("eins", false)).await;
    assert_eq!(status, 503);
    assert!(why(&v).contains("später noch einmal"), "{v}");
    assert!(!why(&v).contains("Vielleicht"), "{v}");
    todolino.board().refuses = false;

    // No clear answer: the card may be there, and the person hears that.
    todolino.board().down = true;
    let (status, v) = send(&mara.browser, what("zwei", false)).await;
    assert_eq!(status, 503);
    assert!(why(&v).contains("Vielleicht"), "{v}");
    assert!(why(&v).contains("doppelt"), "{v}");
    // The admin is not told that all is well.
    let state = mara.browser.get("/api/admin/feedback").await.1;
    assert_eq!(state["unreachable"], true, "{state}");
    assert_eq!(state["broken"], false, "{state}");
    todolino.board().down = false;
    let state = mara.browser.get("/api/admin/feedback").await.1;
    assert_eq!(state["unreachable"], false, "{state}");

    // Ended over there: somebody has to connect again.
    todolino.board().revoked = true;
    for message in ["drei", "vier"] {
        let (status, v) = send(&mara.browser, what(message, false)).await;
        assert_eq!(status, 503);
        assert!(why(&v).contains("Verbindung erneuern"), "{v}");
    }
}

#[tokio::test]
async fn an_assistant_sends_feedback_only_after_the_person_agreed() {
    let s = Server::start().await;
    let todolino = Todolino::start().await;
    let mara = first_admin(&s).await;
    connect(&s, &todolino, &mara).await;
    let reader = Assistant::connect(&s, &mara, "read").await;
    assert!(!reader.tools().await.contains(&"feedback_send".into()));
    let writer = Assistant::connect(&s, &mara, "write").await;
    assert!(writer.tools().await.contains(&"feedback_send".into()));
    let message = json!({"message": "Bitte Wasserstellen zeigen."});
    assert!(writer.call("feedback_send", message.clone()).await.is_err());
    assert!(todolino.board().cards.is_empty());

    let mut agreed = message;
    agreed["confirm"] = json!(true);
    let answer = writer.call("feedback_send", agreed).await.unwrap();
    let card = todolino.board().cards.pop().unwrap();
    let expected = format!(
        "> Bitte Wasserstellen zeigen.\n\n- Von: Mara\n- Seite: KI-Programm\n- Version: {}",
        env!("CARGO_PKG_VERSION")
    );
    assert_eq!(card["description"], expected);
    // The assistant is told what went along.
    assert_eq!(answer["sent"], expected, "{answer}");
}
