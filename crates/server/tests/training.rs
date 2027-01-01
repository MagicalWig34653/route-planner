//! The training calendar: anybody plans for themselves, without a trainer, and an assistant reads and changes the same plan.

mod common;
use common::Server;
use common::assistant::Assistant;
use common::drawings::loop_of;
use common::people::{Person, first_admin, invited};
use reqwest::{Method, StatusCode};
use serde_json::{Value, json};

fn step(name: &str, minutes: u32, zone: u8) -> Value {
    json!({"name": name, "seconds": minutes * 60, "zone": zone})
}

/// 15 minutes in, three times 12 fast and 5 easy, 10 out.
fn intervals() -> Value {
    json!({
        "name": "3 × 12 Minuten zügig", "notes": "Beim dritten Mal ruhig bleiben.",
        "steps": [
            step("Einfahren", 15, 2),
            {"times": 3, "steps": [step("Zügig", 12, 4), step("Locker", 5, 1)]},
            step("Ausfahren", 10, 2),
        ],
    })
}

fn on(day: &str, mut workout: Value) -> Value {
    workout["day"] = json!(day);
    workout
}

async fn add(p: &Person, workout: Value) -> u64 {
    p.browser.ok("/api/training/workouts", workout).await["id"]
        .as_u64()
        .unwrap()
}

async fn between(p: &Person, from: &str, to: &str) -> Vec<Value> {
    let (status, v) = p
        .browser
        .get(&format!("/api/training?from={from}&to={to}"))
        .await;
    assert_eq!(status, 200, "{v}");
    v["workouts"].as_array().unwrap().clone()
}

/// "2027-01-04 Name", in the order of the plan.
fn lines(plan: &[Value]) -> Vec<String> {
    plan.iter()
        .map(|w| {
            format!(
                "{} {}",
                w["day"].as_str().unwrap(),
                w["name"].as_str().unwrap()
            )
        })
        .collect()
}

async fn patch(p: &Person, id: u64, body: Value) -> (StatusCode, Value) {
    p.browser
        .send(Method::PATCH, &format!("/api/training/workouts/{id}"), body)
        .await
}

#[tokio::test]
async fn somebody_without_a_trainer_plans_two_weeks() {
    let s = Server::start().await;
    let mara = first_admin(&s).await;
    let route = mara.browser.ok("/api/routes", loop_of("Harzrunde")).await["id"]
        .as_u64()
        .unwrap();

    let tuesday = add(&mara, on("2027-01-05", intervals())).await;
    // A ride along a route needs no steps: it takes as long as the route.
    add(
        &mara,
        json!({"day": "2027-01-09", "name": "Harzrunde", "route_id": route}),
    )
    .await;

    let week = between(&mara, "2027-01-04", "2027-01-10").await;
    assert_eq!(
        lines(&week),
        ["2027-01-05 3 × 12 Minuten zügig", "2027-01-09 Harzrunde"]
    );
    assert_eq!(week[0]["minutes"], 76);
    // Minutes times zone: 15·2 + 3·(12·4 + 5·1) + 10·2.
    assert_eq!(week[0]["load"], 209);
    assert_eq!(week[0]["steps"][1]["times"], 3);
    assert_eq!(week[0]["notes"], "Beim dritten Mal ruhig bleiben.");
    assert_eq!(week[1]["route"]["name"], "Harzrunde");
    assert_eq!(week[1]["minutes"], week[1]["route"]["minutes"]);
    assert_eq!(week[1]["load"], Value::Null);

    // The second week: the first one again, and one workout moved.
    let copied = mara
        .browser
        .ok(
            "/api/training/weeks/copy",
            json!({"from": "2027-01-04", "to": "2027-01-11"}),
        )
        .await;
    assert_eq!(copied["ids"].as_array().unwrap().len(), 2);
    let (status, v) = patch(&mara, tuesday, json!({"day": "2027-01-06"})).await;
    assert_eq!(status, 200, "{v}");
    let again = mara
        .browser
        .ok(
            &format!("/api/training/workouts/{tuesday}/copy"),
            json!({"days": ["2027-01-08", "2027-01-15"]}),
        )
        .await;
    assert_eq!(again["ids"].as_array().unwrap().len(), 2);
    let plan = between(&mara, "2027-01-04", "2027-01-17").await;
    assert_eq!(
        lines(&plan),
        [
            "2027-01-06 3 × 12 Minuten zügig",
            "2027-01-08 3 × 12 Minuten zügig",
            "2027-01-09 Harzrunde",
            "2027-01-12 3 × 12 Minuten zügig",
            "2027-01-15 3 × 12 Minuten zügig",
            "2027-01-16 Harzrunde",
        ]
    );
    assert_eq!(plan[5]["route"]["id"], route);

    // Without its route a ride stays in the plan.
    let (status, _) = mara
        .browser
        .send(Method::DELETE, "/api/routes", json!({"ids": [route]}))
        .await;
    assert_eq!(status, 200);
    let plan = between(&mara, "2027-01-09", "2027-01-09").await;
    assert_eq!(plan[0]["name"], "Harzrunde");
    assert_eq!(plan[0]["route"], Value::Null);
    assert_eq!(plan[0]["minutes"], Value::Null);

    let (status, _) = mara
        .browser
        .send(
            Method::DELETE,
            "/api/training/workouts",
            json!({"ids": again["ids"]}),
        )
        .await;
    assert_eq!(status, 200);
    assert_eq!(between(&mara, "2027-01-04", "2027-01-17").await.len(), 4);
}

#[tokio::test]
async fn templates_are_kept_apart_from_the_plan() {
    let s = Server::start().await;
    let mara = first_admin(&s).await;
    let id = add(&mara, on("2027-01-05", intervals())).await;
    let made = mara
        .browser
        .ok(
            &format!("/api/training/workouts/{id}/copy"),
            json!({"template": true}),
        )
        .await;
    let template = made["ids"][0].as_u64().unwrap();

    let (_, all) = mara.browser.get("/api/training/templates").await;
    assert_eq!(all["own"][0]["id"], template);
    assert_eq!(all["own"][0]["day"], Value::Null);
    assert_eq!(all["own"][0]["minutes"], 76);
    // Something to begin with, before anybody made one of their own.
    let starters = all["starters"].as_array().unwrap();
    assert!(starters.len() >= 5);
    for starter in starters {
        assert!(starter["minutes"].as_u64().unwrap() >= 20, "{starter}");
        // Each can be planned as it is.
        add(&mara, on("2027-02-01", starter.clone())).await;
    }

    // Planning from a template leaves the template where it is.
    mara.browser
        .ok(
            &format!("/api/training/workouts/{template}/copy"),
            json!({"days": ["2027-01-07"]}),
        )
        .await;
    assert_eq!(between(&mara, "2027-01-04", "2027-01-10").await.len(), 2);
    let (status, _) = patch(&mara, template, json!({"day": "2027-01-08"})).await;
    assert_eq!(status, 400, "a template has no day");
    let (_, all) = mara.browser.get("/api/training/templates").await;
    assert_eq!(all["own"].as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn two_devices_do_not_overwrite_each_other() {
    let s = Server::start().await;
    let mara = first_admin(&s).await;
    let id = add(&mara, on("2027-01-05", intervals())).await;
    let (status, v) = patch(&mara, id, json!({"version": 1, "name": "Kürzer"})).await;
    assert_eq!((status.as_u16(), &v["version"]), (200, &json!(2)));
    let (status, v) = patch(&mara, id, json!({"version": 1, "name": "Länger"})).await;
    assert_eq!(
        (status.as_u16(), &v["code"]),
        (409, &json!("changed_elsewhere"))
    );
    let (status, _) = patch(&mara, id, json!({"name": "Ohne Stand"})).await;
    assert_eq!(status, 400);
    // Moving does not get in the way of somebody who is changing the steps.
    patch(&mara, id, json!({"day": "2027-01-06"})).await;
    let (status, _) = patch(
        &mara,
        id,
        json!({"version": 2, "steps": [step("", 30, 1)], "notes": ""}),
    )
    .await;
    assert_eq!(status, 200);
    let (_, w) = mara
        .browser
        .get(&format!("/api/training/workouts/{id}"))
        .await;
    assert_eq!(
        (&w["name"], &w["day"], &w["minutes"], &w["notes"]),
        (
            &json!("Kürzer"),
            &json!("2027-01-06"),
            &json!(30),
            &json!("")
        )
    );
}

#[tokio::test]
async fn nonsense_is_turned_down_in_words() {
    let s = Server::start().await;
    let mara = first_admin(&s).await;
    let with = |steps: Value| json!({"day": "2027-01-05", "name": "x", "steps": steps});
    let many: Vec<Value> = (0..51).map(|_| step("", 1, 1)).collect();
    for body in [
        json!({"day": "2027-02-30", "name": "x", "steps": [step("", 10, 1)]}),
        json!({"day": "1999-01-01", "name": "x", "steps": [step("", 10, 1)]}),
        json!({"day": "2027-01-05", "name": " ", "steps": [step("", 10, 1)]}),
        json!({"day": "2027-01-05", "name": "x", "steps": [step("", 10, 1)], "notes": "a".repeat(2001)}),
        // Neither steps nor a route: nothing to ride.
        with(json!([])),
        with(json!([step("", 10, 0)])),
        with(json!([step("", 10, 6)])),
        with(json!([step("", 0, 1)])),
        with(json!([step("", 25 * 60, 1)])),
        with(json!([{"times": 1, "steps": [step("", 1, 1)]}])),
        with(json!([{"times": 51, "steps": [step("", 1, 1)]}])),
        with(json!([{"times": 2, "steps": []}])),
        with(json!([{"times": 2, "steps": [{"times": 2, "steps": [step("", 1, 1)]}]}])),
        with(json!(many)),
    ] {
        let (status, v) = mara
            .browser
            .post("/api/training/workouts", body.clone())
            .await;
        assert_eq!(status, 400, "{body}: {v}");
        assert!(v["error"].as_str().unwrap().len() > 10);
    }
    for query in [
        "",
        "?from=2027-01-04",
        "?from=2027-01-10&to=2027-01-04",
        "?from=2027-01-01&to=2028-01-01",
        "?from=heute&to=morgen",
    ] {
        let (status, v) = mara.browser.get(&format!("/api/training{query}")).await;
        assert_eq!(status, 400, "{query}: {v}");
    }
}

#[tokio::test]
async fn nobody_gets_to_the_training_of_somebody_else() {
    let s = Server::start().await;
    let mara = first_admin(&s).await;
    let tom = invited(&s, &mara, "Tom", "tom@example.org").await;
    let his = add(&tom, on("2027-01-05", intervals())).await;
    let route = tom.browser.ok("/api/routes", loop_of("Toms")).await["id"].clone();
    let path = format!("/api/training/workouts/{his}");
    assert_eq!(mara.browser.get(&path).await.0, 404);
    assert_eq!(patch(&mara, his, json!({"day": "2027-01-06"})).await.0, 404);
    for (path, body) in [
        (format!("{path}/copy"), json!({"days": ["2027-01-06"]})),
        // Neither does a workout lead to somebody else's route.
        (
            "/api/training/workouts".into(),
            json!({"day": "2027-01-05", "name": "x", "route_id": route}),
        ),
    ] {
        assert_eq!(mara.browser.post(&path, body).await.0, 404, "{path}");
    }
    let own = add(&mara, on("2027-01-05", intervals())).await;
    let (status, _) = mara
        .browser
        .send(
            Method::DELETE,
            "/api/training/workouts",
            json!({"ids": [own, his]}),
        )
        .await;
    assert_eq!(status, 404);
    assert_eq!(between(&mara, "2027-01-01", "2027-01-31").await.len(), 1);
    assert_eq!(between(&tom, "2027-01-01", "2027-01-31").await.len(), 1);
    assert_eq!(s.browser().get("/api/training/templates").await.0, 401);

    // Whoever plans along with a route may ride it; when that ends, only the name is left.
    let shared = tom
        .browser
        .ok(&format!("/api/routes/{route}/share"), json!({}))
        .await;
    let token = shared["link"].as_str().unwrap().split('#').nth(1).unwrap();
    mara.browser
        .ok("/api/together/join", json!({"token": token}))
        .await;
    add(
        &mara,
        json!({"day": "2027-01-06", "name": "Mit Tom", "route_id": route}),
    )
    .await;
    assert_eq!(
        between(&mara, "2027-01-06", "2027-01-06").await[0]["route"]["shared_by"],
        "Tom"
    );
    tom.browser
        .send(
            Method::DELETE,
            &format!("/api/routes/{route}/share"),
            json!({}),
        )
        .await;
    assert_eq!(
        between(&mara, "2027-01-06", "2027-01-06").await[0]["route"],
        Value::Null
    );
}

#[tokio::test]
async fn an_assistant_reads_and_changes_the_plan() {
    let s = Server::start().await;
    let mara = first_admin(&s).await;
    let route = mara.browser.ok("/api/routes", loop_of("Harzrunde")).await["id"].clone();
    let tuesday = add(&mara, on("2027-01-05", intervals())).await;
    add(
        &mara,
        json!({"day": "2027-01-09", "name": "Harzrunde", "route_id": route}),
    )
    .await;

    // Looking is allowed to everybody let in, changing is not.
    let reader = Assistant::connect(&s, &mara, "read").await;
    let two_weeks = json!({"from": "2027-01-04", "to": "2027-01-17"});
    let seen = reader
        .call("training_read", two_weeks.clone())
        .await
        .unwrap();
    let seen = seen["workouts"].as_array().unwrap();
    assert_eq!(seen[0]["steps"][1]["steps"][0]["zone"], 4);
    assert_eq!(seen[1]["route"]["name"], "Harzrunde");
    assert!(seen[1]["route"]["outline"].is_null(), "no flood of numbers");
    assert!(
        !reader.call("training_templates", json!({})).await.unwrap()["starters"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    for tool in [
        "workout_create",
        "workout_change",
        "workout_copy",
        "week_copy",
        "workouts_delete",
    ] {
        assert!(!reader.tools().await.contains(&tool.into()), "{tool}");
        assert!(reader.call(tool, json!({"id": tuesday})).await.is_err());
    }

    let ai = Assistant::connect(&s, &mara, "write").await;
    let made = ai
        .call(
            "workout_create",
            json!({"day": "2027-01-07", "name": "Lockere Runde", "steps": [step("", 60, 2)], "route_id": route}),
        )
        .await
        .unwrap();
    ai.call(
        "workout_change",
        json!({"id": tuesday, "version": seen[0]["version"], "day": "2027-01-06",
            "name": "2 × 12 Minuten zügig",
            "steps": [step("Einfahren", 15, 2), {"times": 2, "steps": [step("Zügig", 12, 4), step("Locker", 5, 1)]}]}),
    )
    .await
    .unwrap();
    ai.call(
        "week_copy",
        json!({"from": "2027-01-04", "to": "2027-01-11"}),
    )
    .await
    .unwrap();
    ai.call(
        "workout_copy",
        json!({"id": made["id"], "days": ["2027-01-17"]}),
    )
    .await
    .unwrap();
    // The person sees it in the calendar.
    let plan = between(&mara, "2027-01-04", "2027-01-17").await;
    assert_eq!(
        lines(&plan),
        [
            "2027-01-06 2 × 12 Minuten zügig",
            "2027-01-07 Lockere Runde",
            "2027-01-09 Harzrunde",
            "2027-01-13 2 × 12 Minuten zügig",
            "2027-01-14 Lockere Runde",
            "2027-01-16 Harzrunde",
            "2027-01-17 Lockere Runde",
        ]
    );
    assert_eq!(plan[0]["minutes"], 49);
    // Deleting only after asking.
    assert!(
        ai.call("workouts_delete", json!({"ids": [made["id"]]}))
            .await
            .unwrap_err()
            .contains("Frage zuerst")
    );
    ai.call(
        "workouts_delete",
        json!({"ids": [made["id"]], "confirm": true}),
    )
    .await
    .unwrap();
    assert_eq!(between(&mara, "2027-01-04", "2027-01-17").await.len(), 6);
    // A template: the same without a day.
    ai.call(
        "workout_create",
        json!({"day": null, "name": "Für später", "steps": [step("", 45, 2)]}),
    )
    .await
    .unwrap();
    let (_, all) = mara.browser.get("/api/training/templates").await;
    assert_eq!(all["own"][0]["name"], "Für später");
}

#[tokio::test]
async fn the_plan_is_part_of_what_can_be_taken_along_and_goes_with_the_account() {
    let s = Server::start().await;
    let mara = first_admin(&s).await;
    let tom = invited(&s, &mara, "Tom", "tom@example.org").await;
    add(&tom, on("2027-01-05", intervals())).await;
    let zip = tom
        .browser
        .request(Method::GET, "/api/account/export")
        .send()
        .await
        .unwrap()
        .bytes()
        .await
        .unwrap();
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(zip)).unwrap();
    let text = std::io::read_to_string(zip.by_name("Training.txt").unwrap()).unwrap();
    for part in [
        "05.01.2027",
        "3 × 12 Minuten zügig",
        "3-mal",
        "12 Min, Bereich 4",
        "ruhig bleiben",
    ] {
        assert!(text.contains(part), "{part} in {text}");
    }
    let (status, v) = tom
        .browser
        .send(Method::DELETE, "/api/account", json!({"confirm": true}))
        .await;
    assert_eq!(status, 200, "{v}");
    let left: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM workouts")
        .fetch_one(&s.db)
        .await
        .unwrap();
    assert_eq!(left, 0);
}

#[tokio::test]
async fn the_same_request_twice_makes_it_once() {
    let s = Server::start().await;
    let mara = first_admin(&s).await;
    let tom = invited(&s, &mara, "Tom", "tom@example.org").await;
    let mut workout = on("2027-01-05", intervals());
    workout["request"] = json!("a-1");
    let id = add(&mara, workout.clone()).await;
    // Both at once, as when somebody taps again while the first is still on its way.
    let (one, two) = tokio::join!(
        mara.browser.ok("/api/training/workouts", workout.clone()),
        mara.browser.ok("/api/training/workouts", workout.clone())
    );
    for answer in [one, two] {
        assert_eq!(
            (&answer["id"], &answer["again"]),
            (&json!(id), &json!(true))
        );
    }
    // Somebody else may have the same mark.
    assert_ne!(add(&tom, workout).await, id);

    let copy = format!("/api/training/workouts/{id}/copy");
    let days = json!({"days": ["2027-01-06", "2027-01-07"], "request": "a-2"});
    let made = mara.browser.ok(&copy, days.clone()).await;
    assert_eq!(mara.browser.ok(&copy, days).await, made);
    let week = json!({"from": "2027-01-04", "to": "2027-01-11", "request": "a-3"});
    let path = "/api/training/weeks/copy";
    let made = mara.browser.ok(path, week.clone()).await;
    assert_eq!(made["ids"].as_array().unwrap().len(), 3);
    assert_eq!(mara.browser.ok(path, week).await, made);
    assert_eq!(between(&mara, "2027-01-04", "2027-01-17").await.len(), 6);

    // Without a mark each one counts, and a mark is short.
    add(&mara, on("2027-01-20", intervals())).await;
    add(&mara, on("2027-01-20", intervals())).await;
    assert_eq!(between(&mara, "2027-01-20", "2027-01-20").await.len(), 2);
    let mut workout = on("2027-01-21", intervals());
    workout["request"] = json!("x".repeat(65));
    let (status, _) = mara.browser.post("/api/training/workouts", workout).await;
    assert_eq!(status, 400);
}
