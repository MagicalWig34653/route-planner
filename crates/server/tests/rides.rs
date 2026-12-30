//! Riding together: an invitation by link that needs no account, everybody joins somewhere along the way. What the
//! service never gets is where somebody starts: a meeting point is a distance along the ride and nothing else.

mod common;
use common::assistant::Assistant;
use common::drawings::eastward;
use common::people::{Person, first_admin, invited, token_of};
use common::{Browser, Server};
use reqwest::Method;
use serde_json::{Value, json};
use std::collections::BTreeSet;

const END: f64 = 10.9;

async fn save(p: &Person, drawing: Value) -> u64 {
    p.browser.ok("/api/routes", drawing).await["id"]
        .as_u64()
        .unwrap()
}

/// Mara's ride over 29 km (29 km/h, one hour), and the link for the others.
async fn ride(s: &Server, mara: &Person, more: Value) -> (u64, String) {
    let long = save(mara, eastward("Zur Arbeit von zu Hause", END, 29)).await;
    let mut wish = json!({"name": "Sonntagsrunde", "starts_at": "2027-01-03T09:00", "route_id": long, "hide_ends": false});
    for (key, value) in more.as_object().unwrap() {
        wish[key] = value.clone();
    }
    let made = mara.browser.ok("/api/rides", wish).await;
    let link = made["link"].as_str().unwrap();
    assert!(link.starts_with(&format!("{}/ride#", s.url)), "{link}");
    (made["id"].as_u64().unwrap(), token_of(link))
}

async fn open(b: &Browser, token: &str, secret: Option<&str>) -> Value {
    let (status, v) = b
        .post("/api/ride/open", json!({"token": token, "secret": secret}))
        .await;
    assert_eq!(status, 200, "{v}");
    v
}

async fn join(b: &Browser, token: &str, name: &str, length: &str, at_m: u32) -> Value {
    b.ok(
        "/api/ride/join",
        json!({"token": token, "name": name, "length": length, "at_m": at_m}),
    )
    .await
}

fn keys(v: &Value) -> BTreeSet<&str> {
    v.as_object().unwrap().keys().map(String::as_str).collect()
}

#[tokio::test]
async fn the_same_join_sent_again_puts_nobody_on_the_list_twice() {
    let s = Server::start().await;
    let mara = first_admin(&s).await;
    let (_, token) = ride(&s, &mara, json!({})).await;
    let guest = s.browser();
    // The device makes its own secret, so that it has it even if the answer is lost.
    let secret = "a1".repeat(32);
    let wish = |at_m: u32| json!({"token": token, "name": "Jonas", "length": "long", "at_m": at_m, "secret": secret});

    let first = guest.ok("/api/ride/join", wish(10_000)).await;
    let again = guest.ok("/api/ride/join", wish(12_000)).await;

    assert_eq!(again["id"], first["id"]);
    assert_eq!(again["secret"], secret.as_str());
    // The answer already is the ride as it now is: no second request is needed to show it.
    assert_eq!(again["you"], first["id"]);
    assert_eq!(again["participants"].as_array().unwrap().len(), 2);
    assert_eq!(again["participants"][1]["at_m"], 12_000);
    let (status, _) = guest
        .post(
            "/api/ride/join",
            json!({"token": token, "name": "Kim", "length": "long", "at_m": 1, "secret": "short"}),
        )
        .await;
    assert_eq!(status, 400);
}

#[tokio::test]
async fn three_people_with_three_starts_each_get_their_meeting_point_and_nobody_elses_address() {
    let s = Server::start().await;
    let mara = first_admin(&s).await;
    let (_, token) = ride(&s, &mara, json!({})).await;

    // Nobody has an account. Each only says where along the ride they join.
    let guests = [("Elif", 7_250), ("Tom", 14_500), ("Jonas", 21_750)];
    let mut secrets = Vec::new();
    for (name, at_m) in guests {
        let b = s.browser();
        let seen = open(&b, &token, None).await;
        assert_eq!(seen["ride"]["name"], "Sonntagsrunde");
        assert_eq!(seen["ride"]["organizer"], "Mara");
        assert!(seen["you"].is_null());
        let joined = join(&b, &token, name, "long", at_m).await;
        secrets.push(joined["secret"].as_str().unwrap().to_owned());
    }
    for (i, (name, at_m)) in guests.iter().enumerate() {
        let seen = open(&s.browser(), &token, Some(&secrets[i])).await;
        let everybody = seen["participants"].as_array().unwrap();
        assert_eq!(everybody.len(), 4, "the organizer and three: {seen}");
        let own: Vec<&Value> = everybody.iter().filter(|p| p["is_you"] == true).collect();
        assert_eq!(own.len(), 1);
        assert_eq!(own[0]["name"], *name);
        assert_eq!(own[0]["id"], seen["you"]);
        assert_eq!(own[0]["at_m"], *at_m);
        // A quarter, half and three quarters of an hour after the start.
        let minute = 15 * (i + 1);
        assert_eq!(
            own[0]["time"],
            format!("2027-01-03T09:{minute:02}"),
            "{seen}"
        );
        assert_eq!(own[0]["at"][1], 51.84);
        for p in everybody {
            assert_eq!(
                keys(p),
                [
                    "id",
                    "name",
                    "length",
                    "at_m",
                    "at",
                    "time",
                    "is_you",
                    "is_organizer"
                ]
                .into(),
                "nothing but the meeting point"
            );
        }
        // Nothing of how Mara planned the route: no points, no places, no name of it, nobody's secret.
        let text = seen.to_string();
        for word in [
            "secret-home",
            "Heimatdorf",
            "Zur Arbeit",
            "points",
            "plan",
            "mara@",
        ] {
            assert!(!text.contains(word), "{word} in {text}");
        }
        for other in secrets.iter().filter(|o| **o != secrets[i]) {
            assert!(!text.contains(other.as_str()));
        }
    }

    // A start cannot even be handed over by mistake.
    for extra in [
        ("start", json!([10.6, 51.9])),
        ("lon", json!(10.6)),
        ("at", json!([10.6, 51.9])),
    ] {
        let mut wish = json!({"token": token, "name": "Nele", "length": "long", "at_m": 100});
        wish[extra.0] = extra.1;
        let (status, v) = s.browser().post("/api/ride/join", wish).await;
        assert_eq!(status, 400, "{v}");
    }
    let columns: Vec<String> = sqlx::query_scalar(
        "SELECT CAST(column_name AS CHAR) FROM information_schema.columns \
         WHERE table_schema = DATABASE() AND table_name = 'ride_participants'",
    )
    .fetch_all(&s.db)
    .await
    .unwrap();
    assert!(
        columns.iter().all(|c| !["lon", "lat", "start", "address"]
            .iter()
            .any(|w| c.contains(w))),
        "{columns:?}"
    );

    // The organizer sees the same, and no more.
    let (status, mine) = mara.browser.get("/api/rides").await;
    assert_eq!(status, 200, "{mine}");
    assert_eq!(mine["rides"][0]["people"], 4);
    let (_, one) = mara
        .browser
        .get(&format!("/api/rides/{}", mine["rides"][0]["id"]))
        .await;
    assert_eq!(one["participants"].as_array().unwrap().len(), 4);
    assert_eq!(one["link"], format!("{}/ride#{token}", s.url));
}

#[tokio::test]
async fn the_ends_of_the_route_stay_with_the_organizer_unless_they_say_otherwise() {
    let s = Server::start().await;
    let mara = first_admin(&s).await;
    let long = save(&mara, eastward("Von zu Hause", END, 29)).await;
    let made = mara
        .browser
        .ok(
            "/api/rides",
            json!({"name": "Runde", "starts_at": "2027-01-03T09:00", "route_id": long}),
        )
        .await;
    let token = token_of(made["link"].as_str().unwrap());
    let seen = open(&s.browser(), &token, None).await;
    let course = seen["ride"]["long"]["course"].as_array().unwrap();
    let metres_per_degree = common::drawings::METRES_PER_DEGREE_EAST;
    let home = END - 29_000.0 / metres_per_degree;
    for place in [&course[0], &course[course.len() - 1]] {
        let lon = place[0].as_f64().unwrap();
        assert!((lon - home).abs() * metres_per_degree > 495.0, "{lon}");
        assert!((lon - END).abs() * metres_per_degree > 495.0, "{lon}");
    }
    let length = seen["ride"]["long"]["length_m"].as_u64().unwrap();
    assert!((26_500..28_100).contains(&length), "{length}");
}

#[tokio::test]
async fn two_lengths_arrive_at_the_same_time() {
    let s = Server::start().await;
    let mara = first_admin(&s).await;
    // Half as long, the same end.
    let short = save(&mara, eastward("Kurz", END, 14)).await;
    let (_, token) = ride(&s, &mara, json!({"short_route_id": short})).await;
    let seen = open(&s.browser(), &token, None).await;
    let (long, short_way) = (&seen["ride"]["long"], &seen["ride"]["short"]);
    assert_eq!(long["starts_at"], "2027-01-03T09:00");
    assert_eq!(long["arrives_at"], "2027-01-03T10:00");
    assert_eq!(short_way["starts_at"], "2027-01-03T09:31");
    assert_eq!(short_way["arrives_at"], "2027-01-03T10:00");
    let joined = join(&s.browser(), &token, "Elif", "short", 0).await;
    let seen = open(&s.browser(), &token, joined["secret"].as_str()).await;
    let elif = seen["participants"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["is_you"] == true)
        .unwrap();
    assert_eq!(
        (&elif["length"], &elif["time"]),
        (&json!("short"), &json!("2027-01-03T09:31"))
    );
    // Somewhere else to end is another ride, not a shorter one.
    let elsewhere = save(&mara, eastward("Woanders", END + 0.2, 10)).await;
    let long = save(&mara, eastward("Lang", END, 29)).await;
    for (short, long) in [(elsewhere, long), (long, short)] {
        let (status, v) = mara
            .browser
            .post(
                "/api/rides",
                json!({"name": "R", "starts_at": "2027-01-03T09:00", "route_id": long, "short_route_id": short}),
            )
            .await;
        assert_eq!(status, 400, "{v}");
    }
}

#[tokio::test]
async fn only_the_link_lets_somebody_in_and_only_as_long_as_it_holds() {
    let s = Server::start().await;
    let mara = first_admin(&s).await;
    let tom = invited(&s, &mara, "Tom", "tom@example.org").await;
    let (id, token) = ride(&s, &mara, json!({})).await;
    let stranger = s.browser();
    let gone = |status: u16, v: &Value| assert_eq!(status, 404, "{v}");

    let (status, v) = stranger
        .post("/api/ride/open", json!({"token": "0".repeat(64)}))
        .await;
    gone(status.as_u16(), &v);
    for (path, wish) in [
        ("/api/rides", json!({})),
        (
            "/api/rides",
            json!({"name": "x", "starts_at": "2027-01-03T09:00", "route_id": 1}),
        ),
    ] {
        let method = if wish == json!({}) {
            Method::GET
        } else {
            Method::POST
        };
        let (status, v) = stranger.send(method, path, wish).await;
        assert_eq!(status, 401, "{v}");
    }
    // Another account has no hand in it.
    for (method, path) in [
        (Method::GET, format!("/api/rides/{id}")),
        (Method::DELETE, format!("/api/rides/{id}")),
        (Method::POST, format!("/api/rides/{id}/link")),
    ] {
        let (status, v) = tom.browser.send(method, &path, json!({})).await;
        gone(status.as_u16(), &v);
    }
    let (_, none) = tom.browser.get("/api/rides").await;
    assert_eq!(none, json!({"rides": []}));
    let theirs = save(&tom, eastward("Toms", END, 5)).await;
    let (status, v) = mara
        .browser
        .post(
            "/api/rides",
            json!({"name": "R", "starts_at": "2027-01-03T09:00", "route_id": theirs}),
        )
        .await;
    gone(status.as_u16(), &v);

    // Only the own meeting point can be changed, with the own secret.
    let elif = join(&s.browser(), &token, "Elif", "long", 1_000).await;
    let jonas = join(&s.browser(), &token, "Jonas", "long", 2_000).await;
    let secret = elif["secret"].as_str().unwrap();
    stranger
        .ok(
            "/api/ride/change",
            json!({"token": token, "secret": secret, "length": "long", "at_m": 3_000}),
        )
        .await;
    let seen = open(&stranger, &token, Some(secret)).await;
    let at: Vec<u64> = seen["participants"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["at_m"].as_u64().unwrap())
        .collect();
    assert_eq!(at, [0, 3_000, 2_000]);
    let (status, v) = stranger
        .post(
            "/api/ride/change",
            json!({"token": token, "secret": "0".repeat(43), "length": "long", "at_m": 1}),
        )
        .await;
    gone(status.as_u16(), &v);
    stranger
        .ok("/api/ride/leave", json!({"token": token, "secret": secret}))
        .await;
    assert_eq!(
        open(&stranger, &token, Some(secret)).await["you"],
        Value::Null
    );

    // Nonsense stays out.
    for wish in [
        json!({"token": token, "name": "", "length": "long", "at_m": 1}),
        json!({"token": token, "name": "a".repeat(41), "length": "long", "at_m": 1}),
        json!({"token": token, "name": "Nele", "length": "short", "at_m": 1}),
        json!({"token": token, "name": "Nele", "length": "long", "at_m": 40_000}),
    ] {
        let (status, v) = stranger.post("/api/ride/join", wish).await;
        assert_eq!(status, 400, "{v}");
    }
    // The organizer can take somebody off the list.
    let (status, v) = mara
        .browser
        .send(
            Method::DELETE,
            &format!("/api/rides/{id}/participants/{}", jonas["id"]),
            Value::Null,
        )
        .await;
    assert_eq!(status, 200, "{v}");
    assert_eq!(
        open(&stranger, &token, None).await["participants"]
            .as_array()
            .unwrap()
            .len(),
        1
    );

    // A new link, and the old one is over.
    let new = mara
        .browser
        .ok(&format!("/api/rides/{id}/link"), json!({}))
        .await;
    let fresh = token_of(new["link"].as_str().unwrap());
    let (status, v) = stranger
        .post("/api/ride/open", json!({"token": token}))
        .await;
    gone(status.as_u16(), &v);
    open(&stranger, &fresh, None).await;

    let (status, v) = mara
        .browser
        .send(Method::DELETE, &format!("/api/rides/{id}"), Value::Null)
        .await;
    assert_eq!(status, 200, "{v}");
    let (status, v) = stranger
        .post("/api/ride/open", json!({"token": fresh}))
        .await;
    gone(status.as_u16(), &v);
}

#[tokio::test]
async fn invitations_end_with_the_account_and_cannot_be_flooded() {
    let s = Server::start().await;
    let mara = first_admin(&s).await;
    let tom = invited(&s, &mara, "Tom", "tom@example.org").await;
    let (_, token) = ride(&s, &tom, json!({})).await;
    let stranger = s.browser().from("203.0.113.9");
    for i in 0..30 {
        join(&stranger, &token, &format!("Gast {i}"), "long", i).await;
    }
    let (status, v) = stranger
        .post(
            "/api/ride/join",
            json!({"token": token, "name": "Zu viel", "length": "long", "at_m": 1}),
        )
        .await;
    assert_eq!(status, 429, "{v}");
    // Also from many places a ride stays a ride and not a list of thousands.
    for i in 0..19 {
        join(
            &s.browser().from(&format!("198.51.100.{i}")),
            &token,
            "Gast",
            "long",
            1,
        )
        .await;
    }
    let (status, v) = s
        .browser()
        .from("198.51.100.200")
        .post(
            "/api/ride/join",
            json!({"token": token, "name": "Zu viel", "length": "long", "at_m": 1}),
        )
        .await;
    assert_eq!(status, 400, "{v}");
    let (_, users) = mara.browser.get("/api/admin/users").await;
    let tom_id = users["users"]
        .as_array()
        .unwrap()
        .iter()
        .find(|u| u["name"] == "Tom")
        .unwrap()["id"]
        .clone();
    let (status, v) = mara
        .browser
        .send(
            Method::PATCH,
            &format!("/api/admin/users/{tom_id}"),
            json!({"is_blocked": true}),
        )
        .await;
    assert_eq!(status, 200, "{v}");
    let (status, v) = stranger
        .post("/api/ride/open", json!({"token": token}))
        .await;
    assert_eq!(status, 404, "{v}");
}

#[tokio::test]
async fn an_assistant_arranges_a_ride_and_learns_no_address_either() {
    let s = Server::start().await;
    let mara = first_admin(&s).await;
    let route = save(&mara, eastward("Runde", END, 29)).await;
    let ai = Assistant::connect(&s, &mara, "write").await;
    let made = ai
        .call(
            "ride_create",
            json!({"name": "Sonntag", "starts_at": "2027-01-03T09:00", "route_id": route, "confirm": true}),
        )
        .await
        .unwrap();
    let token = token_of(made["link"].as_str().unwrap());
    join(&s.browser(), &token, "Elif", "long", 5_000).await;
    let all = ai.call("rides_list", json!({})).await.unwrap();
    assert_eq!(all["rides"][0]["id"], made["id"]);
    let read = ai
        .call("ride_read", json!({"id": made["id"]}))
        .await
        .unwrap();
    assert_eq!(read["participants"][1]["name"], "Elif");
    let text = read.to_string();
    for word in ["secret-home", "Heimatdorf", "course", "secret"] {
        assert!(!text.contains(word), "{word} in {text}");
    }
    let e = ai
        .call("ride_delete", json!({"id": made["id"]}))
        .await
        .unwrap_err();
    assert!(e.contains("confirm"), "{e}");
    ai.call("ride_delete", json!({"id": made["id"], "confirm": true}))
        .await
        .unwrap();
    let tom = invited(&s, &mara, "Tom", "tom@example.org").await;
    let other = Assistant::connect(&s, &tom, "read").await;
    assert!(!other.tools().await.contains(&"ride_create".into()));
    let e = other
        .call("ride_read", json!({"id": made["id"]}))
        .await
        .unwrap_err();
    assert_eq!(e, "Das gibt es hier nicht (mehr).");
}

#[tokio::test]
async fn the_circle_around_home_cannot_be_worked_out_from_the_course() {
    let s = Server::start().await;
    let mara = first_admin(&s).await;
    let metres_per_degree = common::drawings::METRES_PER_DEGREE_EAST;
    let home = END - 29_000.0 / metres_per_degree;
    // One way leaves home to the east, the other arrives there from the west.
    let east = save(&mara, eastward("Hin", END, 29)).await;
    let west = save(&mara, eastward("Her", home, 29)).await;
    let mut cuts = Vec::new();
    for (route, i) in [(east, 0), (east, 0), (west, 1)] {
        let wish = json!({"name": "Runde", "starts_at": "2027-01-03T09:00", "route_id": route});
        let made = mara.browser.ok("/api/rides", wish).await;
        let token = token_of(made["link"].as_str().unwrap());
        let seen = open(&s.browser(), &token, None).await;
        let course = seen["ride"]["long"]["course"].as_array().unwrap();
        let place = &course[i * (course.len() - 1)];
        cuts.push((place[0].as_f64().unwrap() - home).abs() * metres_per_degree);
    }
    assert!(cuts.iter().all(|m| (499.0..1300.0).contains(m)), "{cuts:?}");
    // The same home is always hidden the same way, so that many rides average to nothing.
    assert_eq!(cuts[0], cuts[1]);
    // But not by a circle around it.
    assert!((cuts[0] - cuts[2]).abs() > 20.0, "{cuts:?}");
}

#[tokio::test]
async fn names_cannot_hide_or_turn_around_letters_and_a_reading_assistant_gets_no_link() {
    let s = Server::start().await;
    let mara = first_admin(&s).await;
    let (id, token) = ride(&s, &mara, json!({})).await;
    for name in ["Ma\u{202e}ra", "Ma\u{200b}ra", "\u{2067}x"] {
        let wish = json!({"token": token, "name": name, "length": "long", "at_m": 100});
        let (status, v) = s.browser().post("/api/ride/join", wish).await;
        assert_eq!(status, 400, "{name:?}: {v}");
    }
    // The names guests and co-planners see from the other side are held to the same.
    let wish = json!({"name": "Sonntag\u{202e}", "starts_at": "2027-01-03T09:00", "route_id": save(&mara, eastward("Kurz", END, 29)).await});
    let (status, v) = mara.browser.post("/api/rides", wish).await;
    assert_eq!(status, 400, "{v}");
    let (status, v) = mara
        .browser
        .send(
            Method::PATCH,
            "/api/account",
            json!({"name": "Ma\u{202e}ra"}),
        )
        .await;
    assert_eq!(status, 400, "{v}");
    // Joined letters, as some scripts and pictures are written, stay.
    join(&s.browser(), &token, "Ma\u{200d}ra", "long", 100).await;
    let reader = Assistant::connect(&s, &mara, "read").await;
    let read = reader.call("ride_read", json!({"id": id})).await.unwrap();
    assert!(!read.to_string().contains(&token), "{read}");
    let writer = Assistant::connect(&s, &mara, "write").await;
    let route = save(&mara, eastward("Neu", END, 29)).await;
    let wish = json!({"name": "Sonntag", "starts_at": "2027-01-03T09:00", "route_id": route});
    let e = writer.call("ride_create", wish).await.unwrap_err();
    assert!(e.contains("confirm"), "{e}");
}

#[tokio::test]
async fn one_ride_takes_no_more_than_a_hundred_people_a_day_even_when_they_leave_again() {
    let s = Server::start().await;
    let mara = first_admin(&s).await;
    let (_, token) = ride(&s, &mara, json!({})).await;
    for i in 0..100 {
        let b = s.browser().from(&format!("198.51.100.{i}"));
        let secret = join(&b, &token, "Gast", "long", 1).await["secret"].clone();
        b.ok("/api/ride/leave", json!({"token": token, "secret": secret}))
            .await;
    }
    let wish = json!({"token": token, "name": "Zu viel", "length": "long", "at_m": 1});
    let (status, v) = s
        .browser()
        .from("203.0.113.9")
        .post("/api/ride/join", wish)
        .await;
    assert_eq!(status, 429, "{v}");
}
