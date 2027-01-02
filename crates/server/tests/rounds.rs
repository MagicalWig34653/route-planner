//! "Runde finden" against the real program: rounds on real roads that passed the check, the wishes to the built-in AI
//! with their limit and costs, and who may do what, in the app and through assistants alike.

mod common;

use common::Server;
use common::assistant::Assistant;
use common::maps::roads;
use common::people::{Person, first_admin, invited};
use reqwest::Method;
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const START: [f64; 2] = [10.7905, 51.8425];

fn question(extra: Value) -> Value {
    let mut q = json!({"start": START, "bike": "road", "minutes": 120});
    for (name, value) in extra.as_object().unwrap() {
        q[name] = value.clone();
    }
    q
}

fn wish(text: &str) -> Value {
    json!({"text": text, "start": START, "bike": "road"})
}

async fn rounds(p: &Person, question: Value) -> Vec<Value> {
    let (status, v) = p.browser.post("/api/rounds", question).await;
    assert_eq!(status, 200, "{v}");
    v["rounds"].as_array().unwrap().clone()
}

/// What every proposed round has to hold, whatever was asked.
fn assert_rideable(round: &Value, bike: &str) {
    let s = &round["surfaces"];
    let of = |name: &str| s[name].as_u64().unwrap();
    if bike == "road" {
        assert!(of("gravel") + of("unknown") <= 100, "{s}");
        let length = round["distance_m"].as_u64().unwrap();
        assert!(of("rough") <= 500.max(length * 3 / 100) + 1, "{s} {length}");
    }
    assert_eq!(round["plan"]["closed"], true);
    assert_eq!(round["plan"]["bike"], bike);
    assert!(round["climb_m"].as_u64().unwrap() > 0, "{round}");
    for (_, line) in round["lines"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| (&l[0], &l[1]))
    {
        assert!(
            line["sections"]
                .as_array()
                .unwrap()
                .iter()
                .all(|s| s["steps"] == false)
        );
    }
}

#[tokio::test]
async fn two_hours_with_coffee_become_a_round_that_can_be_ridden() {
    let s = Server::start().await;
    roads(&s);
    assert_eq!(
        s.browser().post("/api/rounds", question(json!({}))).await.0,
        401,
        "nobody else makes the server calculate"
    );
    let mara = first_admin(&s).await;
    let found = rounds(&mara, question(json!({"stop": "cafe"}))).await;
    assert!(!found.is_empty() && found.len() <= 3);
    for round in &found {
        assert_rideable(round, "road");
        let minutes = round["minutes"].as_u64().unwrap();
        assert!((102..=138).contains(&minutes), "{minutes}");
        assert!((30_000..75_000).contains(&round["distance_m"].as_u64().unwrap()));
        assert_eq!(round["stop"]["kind"], "cafe");
        assert!(round["stop"].get("opening_hours").is_some());
        assert!(round["stop"]["closed_now"].is_boolean());
        // The point at the stop keeps its name and hours, so taking the round over loses neither.
        let stops: Vec<&Value> = round["plan"]["points"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|p| p.get("stop"))
            .collect();
        assert_eq!(stops.len(), 1, "{round}");
        let name = round["stop"]["name"].as_str().unwrap_or("Café");
        assert_eq!(stops[0]["name"], name);
    }
    // Taken over as it is, it is saved with the same figures as shown.
    let first = &found[0];
    let (status, saved) = mara
        .browser
        .post(
            "/api/routes",
            json!({"plan": first["plan"], "lines": first["lines"], "climb_m": first["climb_m"]}),
        )
        .await;
    assert!(status.is_success(), "{saved}");
    let (_, list) = mara.browser.get("/api/routes").await;
    let length = list["routes"][0]["length_m"].as_u64().unwrap();
    assert!(
        length.abs_diff(first["distance_m"].as_u64().unwrap()) <= 2,
        "{list}"
    );
    let (_, kept) = mara
        .browser
        .get(&format!("/api/routes/{}", saved["id"]))
        .await;
    assert_eq!(kept["plan"]["points"], first["plan"]["points"], "{kept}");

    // More distance, going the same way out.
    let longer = first["distance_m"].as_f64().unwrap() / 1000.0 * 1.3;
    let variant = rounds(
        &mara,
        json!({"start": START, "bike": "road", "km": longer, "stop": "cafe", "bearing": first["bearing"]}),
    )
    .await;
    assert!(variant[0]["distance_m"].as_u64() > first["distance_m"].as_u64());
    assert_rideable(&variant[0], "road");

    for wrong in [
        question(json!({"minutes": 5})),
        question(json!({"minutes": null})),
        question(json!({"km": 40})),
        question(json!({"start": [3.0, 56.0]})),
    ] {
        let (status, v) = mara.browser.post("/api/rounds", wrong.clone()).await;
        assert_eq!(status, 400, "{wrong} {v}");
    }
}

#[tokio::test]
async fn an_assistant_searches_the_same_way_and_saves_what_the_person_picked() {
    let s = Server::start().await;
    roads(&s);
    let mara = first_admin(&s).await;
    let reader = Assistant::connect(&s, &mara, "read").await;
    let writer = Assistant::connect(&s, &mara, "write").await;
    let asked = question(json!({"minutes": 60}));
    let by_hand = rounds(&mara, asked.clone()).await;
    let found = reader.call("rounds_find", asked).await.unwrap();
    let first = &found["rounds"][0];
    assert_eq!(
        first["distance_m"], by_hand[0]["distance_m"],
        "the same search"
    );
    assert_eq!(first["climb_m"], by_hand[0]["climb_m"]);
    assert!(first.get("lines").is_none(), "no flood of coordinates");

    let take = json!({"id": first["id"], "confirm": true});
    assert!(
        reader.call("rounds_take", take.clone()).await.is_err(),
        "only looking"
    );
    assert!(
        reader.call("rounds_wish", wish("1 Stunde")).await.is_err(),
        "costs wishes"
    );
    assert!(
        writer
            .call("rounds_take", json!({"id": first["id"]}))
            .await
            .unwrap_err()
            .contains("confirm")
    );
    // Somebody else's assistant does not get at it.
    let ben = invited(&s, &mara, "Ben", "ben@example.org").await;
    let other = Assistant::connect(&s, &ben, "write").await;
    assert!(other.call("rounds_take", take.clone()).await.is_err());
    let saved = writer.call("rounds_take", take).await.unwrap();
    assert_eq!(saved["length_m"], first["distance_m"]);
}

/// (API key, body)
type Asked = (Option<String>, Value);
/// (status, stop_reason, text)
type Answer = (u16, &'static str, String);

/// A stand-in for the provider that answers in the shape of the Messages API.
#[derive(Clone, Default)]
struct Provider {
    asked: Arc<Mutex<Vec<Asked>>>,
    /// What the next answers say.
    answer: Arc<Mutex<Answer>>,
    /// How long it thinks.
    delay: Arc<Mutex<Duration>>,
}

impl Provider {
    async fn start() -> (Self, String) {
        use axum::extract::State;
        use axum::http::{HeaderMap, StatusCode};
        let provider = Self::default();
        provider
            .says(json!({"minutes": 60, "km": null, "stop": "none", "bike": "keep", "places": []}));
        let app = axum::Router::new()
            .route(
                "/v1/messages",
                axum::routing::post(
                    async |State(p): State<Provider>, headers: HeaderMap, axum::Json(body): axum::Json<Value>| {
                        let key = headers.get("x-api-key").and_then(|k| k.to_str().ok()).map(str::to_owned);
                        p.asked.lock().unwrap().push((key, body));
                        let (status, stop_reason, text) = p.answer.lock().unwrap().clone();
                        let delay = *p.delay.lock().unwrap();
                        tokio::time::sleep(delay).await;
                        let answer = json!({
                            "model": "claude-opus-5-6", "stop_reason": stop_reason,
                            "content": [{"type": "thinking", "thinking": ""}, {"type": "text", "text": text}],
                            "usage": {"input_tokens": 700, "output_tokens": 60},
                        });
                        (StatusCode::from_u16(status).unwrap(), axum::Json(answer))
                    },
                ),
            )
            .with_state(provider.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        (provider, url)
    }

    fn says(&self, understood: Value) {
        *self.answer.lock().unwrap() = (200, "end_turn", understood.to_string());
    }
}

async fn month(admin: &Person) -> Value {
    let (status, v) = admin.browser.get("/api/admin/ai").await;
    assert_eq!(status, 200, "{v}");
    v["months"][0].clone()
}

#[tokio::test]
async fn each_account_has_its_wishes_per_month_and_each_wish_its_costs() {
    let (provider, url) = Provider::start().await;
    let s = Server::with(&[
        ("ROUTE_PLANNER_AI_KEY", "test-key"),
        ("ROUTE_PLANNER_AI_URL", &url),
    ])
    .await;
    roads(&s);
    let mara = first_admin(&s).await;
    let ben = invited(&s, &mara, "Ben", "ben@example.org").await;
    let ai = Assistant::connect(&s, &mara, "write").await;
    let (status, _) = mara
        .browser
        .send(Method::PUT, "/api/admin/ai", json!({"per_month": 3}))
        .await;
    assert_eq!(status, 200);

    let (status, v) = mara
        .browser
        .post("/api/wishes", wish("2 Stunden mit Kaffee"))
        .await;
    assert_eq!(status, 200, "{v}");
    assert_eq!(
        v["usage"],
        json!({"used": 1, "limit": 3, "is_standin": false})
    );
    // The figures are the route planner's, whatever the AI read into the wish.
    assert_rideable(&v["rounds"][0], "road");
    let (key, asked) = provider.asked.lock().unwrap()[0].clone();
    assert_eq!(key.as_deref(), Some("test-key"));
    assert_eq!(asked["model"], "claude-opus-5-6");
    let sent = asked["messages"][0]["content"].as_str().unwrap();
    assert!(
        sent.contains("2 Stunden mit Kaffee") && sent.contains("Silstedt"),
        "{sent}"
    );
    assert!(
        !sent.contains("10.79") && !sent.contains("51.84") && !sent.contains("mara@"),
        "{sent}"
    );

    // Through the assistant it is the same count and the same bill.
    let found = ai.call("rounds_wish", wish("1 Stunde")).await.unwrap();
    assert_eq!(found["wishes"]["used"], 2);
    // An answer that is no use was paid for all the same.
    *provider.answer.lock().unwrap() = (200, "refusal", String::new());
    assert_eq!(
        mara.browser
            .post("/api/wishes", wish("etwas anderes"))
            .await
            .0,
        400
    );
    let month_now = month(&mara).await;
    assert_eq!(month_now["wishes"], 3);
    assert_eq!(month_now["input_tokens"], 2100);
    // 700 tokens at 4 and 60 at 20 millionths of a dollar, three times.
    assert_eq!(month_now["cost_micro_usd"], 12_000);

    let (status, v) = mara.browser.post("/api/wishes", wish("noch eine")).await;
    assert_eq!((status.as_u16(), &v["code"]), (429, &json!("limit")), "{v}");
    let said = ai.call("rounds_wish", wish("noch eine")).await.unwrap_err();
    assert!(said.contains("aufgebraucht"), "{said}");
    assert_eq!(
        provider.asked.lock().unwrap().len(),
        3,
        "nothing more was asked"
    );
    // The search without the AI still works, and others have their own wishes.
    assert!(
        !rounds(&mara, question(json!({"minutes": 60})))
            .await
            .is_empty()
    );
    provider.says(json!({"minutes": 60, "km": null, "stop": "none", "bike": "keep", "places": []}));
    assert_eq!(
        ben.browser.post("/api/wishes", wish("1 Stunde")).await.0,
        200
    );

    // Nobody who could be charged for an answer that never came.
    *provider.answer.lock().unwrap() = (529, "end_turn", String::new());
    assert_eq!(
        ben.browser.post("/api/wishes", wish("1 Stunde")).await.0,
        503
    );
    assert_eq!(ben.browser.get("/api/wishes").await.1["used"], 1);
}

#[tokio::test]
async fn many_wishes_at_once_do_not_pass_the_limit() {
    let s = Server::start().await;
    roads(&s);
    let mara = first_admin(&s).await;
    mara.browser
        .send(Method::PUT, "/api/admin/ai", json!({"per_month": 1}))
        .await;
    let all = (0..5).map(|_| mara.browser.post("/api/wishes", wish("1 Stunde")));
    let answered = futures::future::join_all(all).await;
    assert_eq!(answered.iter().filter(|(s, _)| *s == 200).count(), 1);
    let (_, usage) = mara.browser.get("/api/wishes").await;
    assert_eq!(usage, json!({"used": 1, "limit": 1, "is_standin": true}));
    // The stand-in costs nothing.
    assert_eq!(month(&mara).await["cost_micro_usd"], 0);
}

#[tokio::test]
async fn only_admins_see_and_change_the_limit_and_never_through_an_assistant() {
    let s = Server::start().await;
    let mara = first_admin(&s).await;
    let ben = invited(&s, &mara, "Ben", "ben@example.org").await;
    let change = json!({"per_month": 500});
    assert_eq!(s.browser().get("/api/admin/ai").await.0, 401);
    assert_eq!(
        s.browser().post("/api/wishes", wish("1 Stunde")).await.0,
        401
    );
    assert_eq!(ben.browser.get("/api/admin/ai").await.0, 403);
    assert_eq!(
        ben.browser
            .send(Method::PUT, "/api/admin/ai", change.clone())
            .await
            .0,
        403
    );
    assert_eq!(
        mara.browser
            .send(Method::PUT, "/api/admin/ai", json!({"per_month": 5000}))
            .await
            .0,
        400
    );
    let admin = Assistant::connect(&s, &mara, "admin").await;
    let seen = admin.call("ai_usage", json!({})).await.unwrap();
    assert_eq!(seen["per_month"], 30);
    let tools = admin.tools().await;
    assert!(!tools.iter().any(|t| t.contains("limit")), "{tools:?}");
    // A ride across another page: changes need the header of the app.
    let foreign = reqwest::Client::new()
        .post(format!("{}/api/wishes", s.url))
        .header("origin", "https://elsewhere.example")
        .json(&wish("1 Stunde"))
        .send()
        .await
        .unwrap();
    assert_eq!(foreign.status(), 403);
}

#[tokio::test(flavor = "multi_thread")]
async fn somebody_who_leaves_while_the_ai_reads_still_shows_up_in_the_costs() {
    let (provider, url) = Provider::start().await;
    let s = Server::with(&[
        ("ROUTE_PLANNER_AI_KEY", "test-key"),
        ("ROUTE_PLANNER_AI_URL", &url),
    ])
    .await;
    roads(&s);
    let mara = first_admin(&s).await;
    *provider.delay.lock().unwrap() = Duration::from_secs(4);
    let gone = tokio::time::timeout(
        Duration::from_millis(2000),
        mara.browser.post("/api/wishes", wish("1 Stunde")),
    )
    .await;
    assert!(gone.is_err(), "left before the answer");
    tokio::time::sleep(Duration::from_secs(4)).await;
    let month_now = month(&mara).await;
    assert_eq!(month_now["wishes"], 1);
    assert_eq!(month_now["cost_micro_usd"], 4_000);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_start_nobody_chose_moves_into_the_village_next_to_it() {
    let s = Server::start().await;
    roads(&s);
    let mara = first_admin(&s).await;
    // Fields east of Reddeber: nothing for a road bike starts there.
    let field = json!({"start": [10.79, 51.875], "bike": "road", "minutes": 60});
    assert_eq!(mara.browser.post("/api/rounds", field.clone()).await.0, 400);
    let mut loose = field;
    loose["loose_start"] = json!(true);
    let found = rounds(&mara, loose).await;
    assert_ne!(found[0]["plan"]["points"][0]["at"], json!([10.79, 51.875]));
    assert_rideable(&found[0], "road");
}
