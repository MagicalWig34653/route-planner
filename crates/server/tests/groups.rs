//! Groups with leaders: three ways in, tours proposed from a meeting point and seen by the group only once a leader
//! approved them, folders. Nobody but their members learns more of a group than name, description and size.

mod common;
use common::Server;
use common::assistant::Assistant;
use common::drawings::{METRES_PER_DEGREE_EAST, eastward};
use common::people::{Person, first_admin, invited, token_of};
use reqwest::Method;
use serde_json::{Value, json};

async fn group(leader: &Person, join: &str) -> u64 {
    leader
        .browser
        .ok(
            "/api/groups",
            json!({"name": "Feierabendrunde", "description": "Dienstags um sechs.", "join": join}),
        )
        .await["id"]
        .as_u64()
        .unwrap()
}

async fn show(p: &Person, group: u64) -> Value {
    let (status, v) = p.browser.get(&format!("/api/groups/{group}")).await;
    assert_eq!(status, 200, "{v}");
    v
}

async fn status(p: &Person, method: Method, path: &str, body: Value) -> (u16, Value) {
    let (status, v) = p.browser.send(method, path, body).await;
    (status.as_u16(), v)
}

async fn enter(p: &Person, group: u64) -> Value {
    p.browser
        .ok(&format!("/api/groups/{group}/join"), json!({}))
        .await
}

fn id_of(v: &Value, name: &str) -> u64 {
    v["people"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == name)
        .unwrap_or_else(|| panic!("{name} is not in {v}"))["id"]
        .as_u64()
        .unwrap()
}

/// Mara leads, Tom is a member, Eve has an account and is not in the group.
async fn club(s: &Server, join: &str) -> (Person, Person, Person, u64) {
    let mara = first_admin(s).await;
    let tom = invited(s, &mara, "Tom", "tom@example.org").await;
    let eve = invited(s, &mara, "Eve", "eve@example.org").await;
    let id = group(&mara, join).await;
    if join == "open" {
        enter(&tom, id).await;
    }
    (mara, tom, eve, id)
}

/// Eight kilometres from home east to a café, and the request to propose it from 3 km on.
async fn proposal(p: &Person) -> Value {
    let route = p
        .browser
        .ok("/api/routes", eastward("Zur Mühle", 10.9, 8))
        .await["id"]
        .clone();
    json!({"route_id": route, "name": "Zur Mühle", "meeting_point": "Bahnhof Drübeck", "at_m": 3000})
}

async fn propose(p: &Person, group: u64) -> u64 {
    let wish = proposal(p).await;
    p.browser
        .ok(&format!("/api/groups/{group}/tours"), wish)
        .await["id"]
        .as_u64()
        .unwrap()
}

fn tours(v: &Value) -> Vec<(u64, String)> {
    v["tours"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| {
            (
                t["id"].as_u64().unwrap(),
                t["state"].as_str().unwrap().into(),
            )
        })
        .collect()
}

#[tokio::test]
async fn whoever_is_not_in_a_group_learns_name_description_and_size_only() {
    let s = Server::start().await;
    let (mara, tom, eve, id) = club(&s, "open").await;
    let tour = propose(&tom, id).await;
    mara.browser
        .ok(&format!("/api/tours/{tour}/approve"), json!({}))
        .await;
    let seen = show(&eve, id).await;
    assert_eq!(
        seen,
        json!({"id": id, "name": "Feierabendrunde", "description": "Dienstags um sechs.", "join": "open",
            "members": 2, "role": null, "requested": false})
    );
    let (_, list) = eve.browser.get("/api/groups").await;
    assert_eq!(list["mine"], json!([]), "{list}");
    assert_eq!(
        list["others"],
        json!([{"id": id, "name": "Feierabendrunde", "description": "Dienstags um sechs.", "join": "open",
            "members": 2, "requested": false}])
    );
    let (code, v) = status(
        &eve,
        Method::GET,
        &format!("/api/tours/{tour}"),
        Value::Null,
    )
    .await;
    assert_eq!(code, 404, "{v}");
    let (code, v) = s.browser().get("/api/groups").await;
    assert_eq!(code, 401, "without an account: {v}");
    let (code, v) = s.browser().get(&format!("/api/groups/{id}")).await;
    assert_eq!(code, 401, "without an account: {v}");
}

#[tokio::test]
async fn an_open_group_takes_whoever_asks_at_once() {
    let s = Server::start().await;
    let (mara, _tom, eve, id) = club(&s, "open").await;
    assert_eq!(enter(&eve, id).await, json!({"state": "member"}));
    assert_eq!(enter(&eve, id).await, json!({"state": "member"}));
    let seen = show(&mara, id).await;
    assert_eq!(
        (&seen["members"], &seen["role"]),
        (&json!(3), &json!("leader"))
    );
    assert_eq!(show(&eve, id).await["role"], "member");
}

#[tokio::test]
async fn a_group_on_request_takes_people_once_a_leader_agreed() {
    let s = Server::start().await;
    let (mara, tom, eve, id) = club(&s, "request").await;
    assert_eq!(enter(&tom, id).await, json!({"state": "requested"}));
    assert_eq!(enter(&eve, id).await, json!({"state": "requested"}));
    let waiting = show(&tom, id).await;
    assert_eq!(
        (&waiting["role"], &waiting["requested"], &waiting["members"]),
        (&Value::Null, &json!(true), &json!(1))
    );
    assert!(waiting.get("people").is_none(), "{waiting}");
    let requests = show(&mara, id).await["requests"].clone();
    assert_eq!(requests.as_array().unwrap().len(), 2, "{requests}");
    let (tom_id, eve_id) = (requests[0]["id"].clone(), requests[1]["id"].clone());
    mara.browser
        .ok(
            &format!("/api/groups/{id}/requests/{tom_id}"),
            json!({"accept": true}),
        )
        .await;
    mara.browser
        .ok(
            &format!("/api/groups/{id}/requests/{eve_id}"),
            json!({"accept": false}),
        )
        .await;
    assert_eq!(show(&tom, id).await["role"], "member");
    let refused = show(&eve, id).await;
    assert_eq!(
        (&refused["role"], &refused["requested"]),
        (&Value::Null, &json!(false))
    );
    // Only a leader answers, and a member does not even see who asks.
    assert!(show(&tom, id).await.get("requests").is_none());
    enter(&eve, id).await;
    let (code, v) = status(
        &tom,
        Method::POST,
        &format!("/api/groups/{id}/requests/{eve_id}"),
        json!({"accept": true}),
    )
    .await;
    assert_eq!(code, 403, "{v}");
    // Whoever asked can take it back.
    eve.browser
        .ok(&format!("/api/groups/{id}/leave"), json!({}))
        .await;
    assert_eq!(show(&mara, id).await["requests"], json!([]));
}

#[tokio::test]
async fn an_invite_only_group_takes_people_only_through_its_link() {
    let s = Server::start().await;
    let (mara, tom, eve, id) = club(&s, "invite").await;
    let (code, v) = status(
        &tom,
        Method::POST,
        &format!("/api/groups/{id}/join"),
        json!({}),
    )
    .await;
    assert_eq!(code, 404, "an invite group is not there to outsiders: {v}");
    let path = format!("/api/groups/{id}/link");
    let link = mara.browser.ok(&path, json!({})).await["link"].clone();
    assert!(
        link.as_str()
            .unwrap()
            .starts_with(&format!("{}/group#join=", s.url)),
        "{link}"
    );
    // The same link again, not a new one that ends the first.
    assert_eq!(mara.browser.ok(&path, json!({})).await["link"], link);
    let token = token_of(link.as_str().unwrap()).replace("join=", "");
    let preview = tom
        .browser
        .ok("/api/group-link/open", json!({"token": token}))
        .await;
    assert_eq!(
        preview,
        json!({"id": id, "name": "Feierabendrunde", "description": "Dienstags um sechs.", "join": "invite",
            "members": 1, "role": null, "requested": false})
    );
    assert_eq!(
        tom.browser
            .ok("/api/group-link/join", json!({"token": token}))
            .await["id"],
        id
    );
    assert_eq!(show(&tom, id).await["role"], "member");
    // A member may not make or end links.
    let (code, v) = status(&tom, Method::POST, &path, json!({})).await;
    assert_eq!(code, 403, "{v}");
    let (code, v) = status(&mara, Method::DELETE, &path, Value::Null).await;
    assert_eq!(code, 200, "{v}");
    let (code, v) = status(
        &eve,
        Method::POST,
        "/api/group-link/join",
        json!({"token": token}),
    )
    .await;
    assert_eq!(code, 404, "{v}");
    let again = mara.browser.ok(&path, json!({})).await["link"].clone();
    assert_ne!(again, link);
}

#[tokio::test]
async fn the_last_leader_cannot_just_go() {
    let s = Server::start().await;
    let (mara, tom, _eve, id) = club(&s, "open").await;
    let people = show(&mara, id).await;
    let (mara_id, tom_id) = (id_of(&people, "Mara"), id_of(&people, "Tom"));
    let leave = format!("/api/groups/{id}/leave");
    let own = format!("/api/groups/{id}/members/{mara_id}");
    for (method, path, body) in [
        (Method::POST, &leave, json!({})),
        (Method::PATCH, &own, json!({"role": "member"})),
        (Method::DELETE, &own, Value::Null),
    ] {
        let (code, v) = status(&mara, method, path, body).await;
        assert_eq!(code, 400, "{v}");
        assert!(
            v["error"].as_str().unwrap().contains("Verantwortung"),
            "{v}"
        );
    }
    // Nor by giving up the account while others are in the group. (Mara is also the only admin.)
    let tom_leads = format!("/api/groups/{id}/members/{tom_id}");
    let (code, v) = status(&mara, Method::PATCH, &tom_leads, json!({"role": "leader"})).await;
    assert_eq!(code, 200, "{v}");
    let (code, v) = status(&mara, Method::POST, &leave, json!({})).await;
    assert_eq!(code, 200, "{v}");
    assert_eq!(show(&mara, id).await["role"], Value::Null);
    let (code, v) = status(
        &tom,
        Method::DELETE,
        "/api/account",
        json!({"confirm": true}),
    )
    .await;
    assert_eq!(
        code, 200,
        "alone in the group, it goes with the account: {v}"
    );
    let (code, v) = status(
        &mara,
        Method::GET,
        &format!("/api/groups/{id}"),
        Value::Null,
    )
    .await;
    assert_eq!(code, 404, "{v}");
}

#[tokio::test]
async fn an_account_that_leads_others_alone_is_not_deleted_and_an_admin_hands_the_lead_on() {
    let s = Server::start().await;
    let mara = first_admin(&s).await;
    let tom = invited(&s, &mara, "Tom", "tom@example.org").await;
    let eve = invited(&s, &mara, "Eve", "eve@example.org").await;
    let id = group(&tom, "open").await;
    enter(&eve, id).await;
    let (code, v) = status(
        &tom,
        Method::DELETE,
        "/api/account",
        json!({"confirm": true}),
    )
    .await;
    assert_eq!(code, 400, "{v}");
    assert!(
        v["error"].as_str().unwrap().contains("Feierabendrunde"),
        "{v}"
    );
    let tom_id = id_of(&show(&tom, id).await, "Tom");
    let (code, v) = status(
        &mara,
        Method::DELETE,
        &format!("/api/admin/users/{tom_id}"),
        json!({"confirm": true}),
    )
    .await;
    assert_eq!(code, 200, "{v}");
    assert_eq!(show(&eve, id).await["role"], "leader");
}

#[tokio::test]
async fn a_tour_is_seen_by_its_proposer_and_the_leaders_until_it_is_approved() {
    let s = Server::start().await;
    let (mara, tom, eve, id) = club(&s, "open").await;
    enter(&eve, id).await;
    let tour = propose(&tom, id).await;
    let path = format!("/api/tours/{tour}");
    assert_eq!(tours(&show(&tom, id).await), [(tour, "proposed".into())]);
    assert_eq!(tours(&show(&mara, id).await), [(tour, "proposed".into())]);
    assert_eq!(tours(&show(&eve, id).await), []);
    for (method, wanted) in [(Method::GET, path.clone()), (Method::DELETE, path.clone())] {
        let (code, v) = status(&eve, method, &wanted, Value::Null).await;
        assert_eq!(code, 404, "{v}");
    }
    // Nobody approves their own tour without leading.
    let (code, v) = status(&tom, Method::POST, &format!("{path}/approve"), json!({})).await;
    assert_eq!(code, 403, "{v}");
    let (code, v) = status(&eve, Method::POST, &format!("{path}/approve"), json!({})).await;
    assert_eq!(code, 404, "{v}");
    let (_, list) = mara.browser.get("/api/groups").await;
    assert_eq!(list["mine"][0]["waiting"], 1, "{list}");

    mara.browser.ok(&format!("{path}/approve"), json!({})).await;
    assert_eq!(tours(&show(&eve, id).await), [(tour, "approved".into())]);
    let (code, v) = status(&eve, Method::GET, &path, Value::Null).await;
    assert_eq!(code, 200, "{v}");
    assert_eq!(
        (v["name"].as_str(), v["by"].as_str()),
        (Some("Zur Mühle"), Some("Tom"))
    );
    assert_eq!(v["meeting_point"], "Bahnhof Drübeck");
}

#[tokio::test]
async fn the_copy_begins_at_the_meeting_point_and_nothing_of_the_way_from_home_is_kept() {
    let s = Server::start().await;
    let (mara, tom, _eve, id) = club(&s, "open").await;
    let tour = propose(&tom, id).await;
    let (_, v) = status(
        &mara,
        Method::GET,
        &format!("/api/tours/{tour}"),
        Value::Null,
    )
    .await;
    let course = v["course"].as_array().unwrap();
    let home = 10.9 - 8000.0 / METRES_PER_DEGREE_EAST;
    let east_of_home = |p: &Value| (p[0].as_f64().unwrap() - home) * METRES_PER_DEGREE_EAST;
    let first = east_of_home(&course[0]);
    assert!((2900.0..3100.0).contains(&first), "{first}");
    assert!(course.iter().all(|p| east_of_home(p) > 2900.0), "{v}");
    let length = v["length_m"].as_u64().unwrap();
    assert!(
        (3500..5000).contains(&length),
        "3 km in, the end hidden: {length}"
    );
    // Nothing of the route itself is in what the group keeps or hands out.
    for word in ["secret-home", "Heimatdorf", "route_id"] {
        assert!(!v.to_string().contains(word), "{v}");
    }
    let packed: Vec<u8> = sqlx::query_scalar("SELECT course FROM group_tours")
        .fetch_one(&s.db)
        .await
        .unwrap();
    let mut plain = String::new();
    std::io::Read::read_to_string(&mut flate2::read::GzDecoder::new(&packed[..]), &mut plain)
        .unwrap();
    let kept: Vec<(f64, f64)> = serde_json::from_str(&plain).unwrap();
    assert!(
        kept.iter()
            .all(|p| (p.0 - home) * METRES_PER_DEGREE_EAST > 2900.0)
    );
    // The route changes; the tour stays as it was approved.
    let gone = tom.browser.get("/api/routes").await.1["routes"][0]["id"].clone();
    let (code, v) = status(&tom, Method::DELETE, "/api/routes", json!({"ids": [gone]})).await;
    assert_eq!(code, 200, "{v}");
    assert_eq!(tours(&show(&tom, id).await), [(tour, "proposed".into())]);
}

#[tokio::test]
async fn a_tour_needs_a_meeting_point_away_from_home_on_an_own_route() {
    let s = Server::start().await;
    let (mara, tom, eve, id) = club(&s, "open").await;
    let path = format!("/api/groups/{id}/tours");
    let good = proposal(&tom).await;
    let with = |key: &str, value: Value| {
        let mut wish = good.clone();
        wish[key] = value;
        wish
    };
    for (wish, field) in [
        (with("at_m", json!(0)), "at_m"),
        (with("at_m", json!(400)), "at_m"),
        (with("at_m", json!(20_000)), "at_m"),
        (with("at_m", json!(7900)), "at_m"),
        (with("meeting_point", json!("")), "meeting_point"),
        (with("name", json!("Runde\u{202e}")), "name"),
    ] {
        let (code, v) = status(&tom, Method::POST, &path, wish).await;
        assert_eq!((code, v["field"].as_str()), (400, Some(field)), "{v}");
    }
    let mara_route = proposal(&mara).await["route_id"].clone();
    let (code, v) = status(&tom, Method::POST, &path, with("route_id", mara_route)).await;
    assert_eq!(code, 404, "somebody else's route: {v}");
    let (code, v) = status(&eve, Method::POST, &path, proposal(&eve).await).await;
    assert_eq!(code, 404, "not a member: {v}");
    // A place beside the course works as well as a distance along it.
    let mut near = good.clone();
    near.as_object_mut().unwrap().remove("at_m");
    near["at"] = json!([10.9 - 5000.0 / METRES_PER_DEGREE_EAST, 51.8401]);
    let (code, v) = status(&tom, Method::POST, &path, near).await;
    assert_eq!(code, 200, "{v}");
}

#[tokio::test]
async fn a_returned_tour_carries_the_reason_for_its_proposer() {
    let s = Server::start().await;
    let (mara, tom, eve, id) = club(&s, "open").await;
    enter(&eve, id).await;
    let tour = propose(&tom, id).await;
    let back = format!("/api/tours/{tour}/return");
    let (code, v) = status(&mara, Method::POST, &back, json!({"reason": "  "})).await;
    assert_eq!((code, v["field"].as_str()), (400, Some("reason")), "{v}");
    mara.browser
        .ok(&back, json!({"reason": "Die Brücke ist gesperrt."}))
        .await;
    let seen = show(&tom, id).await;
    assert_eq!(seen["tours"][0]["state"], "returned");
    assert_eq!(seen["tours"][0]["reason"], "Die Brücke ist gesperrt.");
    assert_eq!(tours(&show(&eve, id).await), []);
    // Only what waits is answered.
    let (code, v) = status(
        &mara,
        Method::POST,
        &format!("/api/tours/{tour}/approve"),
        json!({}),
    )
    .await;
    assert_eq!(code, 400, "{v}");
    let (code, v) = status(
        &tom,
        Method::DELETE,
        &format!("/api/tours/{tour}"),
        Value::Null,
    )
    .await;
    assert_eq!(code, 200, "{v}");
    assert_eq!(tours(&show(&tom, id).await), []);
}

#[tokio::test]
async fn whoever_leaves_loses_sight_and_takes_only_what_was_still_open() {
    let s = Server::start().await;
    let (mara, tom, _eve, id) = club(&s, "open").await;
    let approved = propose(&tom, id).await;
    mara.browser
        .ok(&format!("/api/tours/{approved}/approve"), json!({}))
        .await;
    propose(&tom, id).await;
    tom.browser
        .ok(&format!("/api/groups/{id}/leave"), json!({}))
        .await;
    assert_eq!(
        tours(&show(&mara, id).await),
        [(approved, "approved".into())]
    );
    for method in [Method::GET, Method::DELETE] {
        let (code, v) = status(&tom, method, &format!("/api/tours/{approved}"), Value::Null).await;
        assert_eq!(code, 404, "{v}");
    }
}

#[tokio::test]
async fn leaders_sort_approved_tours_into_folders_of_the_group() {
    let s = Server::start().await;
    let (mara, tom, _eve, id) = club(&s, "open").await;
    let folders = format!("/api/groups/{id}/folders");
    let (code, v) = status(&tom, Method::POST, &folders, json!({"name": "Winter"})).await;
    assert_eq!(code, 403, "{v}");
    let winter = mara.browser.ok(&folders, json!({"name": "Winter"})).await["id"].clone();
    let (code, v) = status(&mara, Method::POST, &folders, json!({"name": "Winter"})).await;
    assert_eq!((code, v["field"].as_str()), (400, Some("name")), "{v}");
    let tour = propose(&tom, id).await;
    mara.browser
        .ok(
            &format!("/api/tours/{tour}/approve"),
            json!({"folder_id": winter}),
        )
        .await;
    assert_eq!(show(&tom, id).await["tours"][0]["folder_id"], winter);
    // A folder of another group takes nothing.
    let other = group(&mara, "open").await;
    let foreign = mara
        .browser
        .ok(
            &format!("/api/groups/{other}/folders"),
            json!({"name": "Fremd"}),
        )
        .await["id"]
        .clone();
    let path = format!("/api/tours/{tour}");
    let (code, v) = status(&mara, Method::PATCH, &path, json!({"folder_id": foreign})).await;
    assert_eq!(code, 404, "{v}");
    let (code, v) = status(&tom, Method::PATCH, &path, json!({"folder_id": null})).await;
    assert_eq!(code, 403, "{v}");
    let (code, v) = status(
        &mara,
        Method::PATCH,
        &format!("{folders}/{winter}"),
        json!({"name": "Herbst"}),
    )
    .await;
    assert_eq!(code, 200, "{v}");
    let (code, v) = status(
        &mara,
        Method::DELETE,
        &format!("{folders}/{winter}"),
        Value::Null,
    )
    .await;
    assert_eq!(code, 200, "{v}");
    let seen = show(&tom, id).await;
    assert_eq!(
        (&seen["folders"], &seen["tours"][0]["folder_id"]),
        (&json!([]), &Value::Null)
    );
}

#[tokio::test]
async fn only_leaders_change_or_end_a_group() {
    let s = Server::start().await;
    let (mara, tom, eve, id) = club(&s, "open").await;
    let path = format!("/api/groups/{id}");
    let mara_id = id_of(&show(&mara, id).await, "Mara");
    for (who, wanted) in [(&tom, 403), (&eve, 404)] {
        for (method, path, body) in [
            (Method::PATCH, path.clone(), json!({"name": "Meins"})),
            (Method::DELETE, path.clone(), Value::Null),
            (
                Method::DELETE,
                format!("{path}/members/{mara_id}"),
                Value::Null,
            ),
        ] {
            let (code, v) = status(who, method, &path, body).await;
            assert_eq!(code, wanted, "{v}");
        }
    }
    let (code, v) = status(&mara, Method::PATCH, &path, json!({"join": "invite"})).await;
    assert_eq!(code, 200, "{v}");
    assert_eq!(show(&tom, id).await["join"], "invite");
    let (code, v) = status(&eve, Method::GET, &path, Value::Null).await;
    assert_eq!(code, 404, "{v}");
    let (code, v) = status(&mara, Method::DELETE, &path, Value::Null).await;
    assert_eq!(code, 200, "{v}");
    let (code, v) = status(&tom, Method::GET, &path, Value::Null).await;
    assert_eq!(code, 404, "{v}");
}

#[tokio::test]
async fn an_assistant_does_the_same_with_the_rights_of_the_account_and_asks_first() {
    let s = Server::start().await;
    let (mara, tom, _eve, id) = club(&s, "open").await;
    let hers = Assistant::connect(&s, &mara, "write").await;
    let his = Assistant::connect(&s, &tom, "write").await;
    let reading = Assistant::connect(&s, &mara, "read").await;
    let names = reading.tools().await;
    assert!(
        names.contains(&"groups_list".to_string()) && names.contains(&"group_read".to_string())
    );
    assert!(!names.contains(&"tour_approve".to_string()), "{names:?}");

    let mut wish = proposal(&tom).await;
    wish["id"] = json!(id);
    let asked = his.call("tour_propose", wish.clone()).await.unwrap_err();
    assert!(asked.contains("confirm"), "{asked}");
    wish["confirm"] = json!(true);
    let tour = his.call("tour_propose", wish).await.unwrap()["id"].clone();
    let seen = hers.call("group_read", json!({"id": id})).await.unwrap();
    assert_eq!(seen["tours"][0]["state"], "proposed", "{seen}");
    let (mine, other) = (
        hers.call("tour_read", json!({"id": tour})).await.unwrap(),
        reading,
    );
    assert!(
        mine.get("course").is_none(),
        "no flood of coordinates: {mine}"
    );
    let denied = other
        .call("tour_approve", json!({"id": tour, "confirm": true}))
        .await
        .unwrap_err();
    assert!(denied.contains("nicht erlaubt"), "{denied}");
    let denied = his
        .call("tour_approve", json!({"id": tour, "confirm": true}))
        .await
        .unwrap_err();
    assert!(denied.contains("verantwortlich"), "{denied}");

    for (tool, mut arguments) in [
        ("tour_approve", json!({"id": tour})),
        ("tour_delete", json!({"id": tour})),
        ("group_delete", json!({"id": id})),
        ("group_leave", json!({"id": id})),
    ] {
        let asked = hers.call(tool, arguments.clone()).await.unwrap_err();
        assert!(asked.contains("confirm"), "{tool}: {asked}");
        arguments["confirm"] = json!(false);
        assert!(hers.call(tool, arguments).await.is_err());
    }
    hers.call("tour_approve", json!({"id": tour, "confirm": true}))
        .await
        .unwrap();
    assert_eq!(show(&tom, id).await["tours"][0]["state"], "approved");

    let folder = hers
        .call("group_folder_create", json!({"id": id, "name": "Winter"}))
        .await
        .unwrap()["id"]
        .clone();
    hers.call("tour_file", json!({"id": tour, "folder_id": folder}))
        .await
        .unwrap();
    hers.call(
        "group_folder_change",
        json!({"id": id, "folder": folder, "name": "Herbst"}),
    )
    .await
    .unwrap();
    hers.call(
        "group_folder_delete",
        json!({"id": id, "folder": folder, "confirm": true}),
    )
    .await
    .unwrap();
    let link = hers
        .call("group_link", json!({"id": id, "confirm": true}))
        .await
        .unwrap();
    assert!(
        link["link"].as_str().unwrap().contains("/group#join="),
        "{link}"
    );
    hers.call("group_link_end", json!({"id": id, "confirm": true}))
        .await
        .unwrap();
    let made = hers
        .call(
            "group_create",
            json!({"name": "Neu", "description": "", "join": "request", "confirm": true}),
        )
        .await
        .unwrap()["id"]
        .clone();
    his.call("group_join", json!({"id": made, "confirm": true}))
        .await
        .unwrap();
    let requests = hers.call("group_read", json!({"id": made})).await.unwrap()["requests"].clone();
    hers.call(
        "group_answer",
        json!({"id": made, "user": requests[0]["id"], "accept": true, "confirm": true}),
    )
    .await
    .unwrap();
    hers.call(
        "group_change",
        json!({"id": made, "name": "Neuer", "confirm": true}),
    )
    .await
    .unwrap();
    hers.call(
        "group_role",
        json!({"id": made, "user": requests[0]["id"], "role": "leader", "confirm": true}),
    )
    .await
    .unwrap();
    hers.call(
        "group_remove",
        json!({"id": made, "user": requests[0]["id"], "confirm": true}),
    )
    .await
    .unwrap();
    hers.call("group_delete", json!({"id": made, "confirm": true}))
        .await
        .unwrap();
    let list = hers.call("groups_list", json!({})).await.unwrap();
    assert_eq!(list["mine"].as_array().unwrap().len(), 1, "{list}");
    let second = propose(&tom, id).await;
    hers.call(
        "tour_return",
        json!({"id": second, "reason": "Doppelt.", "confirm": true}),
    )
    .await
    .unwrap();
    hers.call("tour_delete", json!({"id": second, "confirm": true}))
        .await
        .unwrap();
}

#[tokio::test]
async fn a_blocked_person_drops_out_of_sight() {
    let s = Server::start().await;
    let (mara, tom, _eve, id) = club(&s, "open").await;
    let tour = propose(&tom, id).await;
    mara.browser
        .ok(&format!("/api/tours/{tour}/approve"), json!({}))
        .await;
    let tom_id = id_of(&show(&mara, id).await, "Tom");
    let (code, v) = status(
        &mara,
        Method::PATCH,
        &format!("/api/admin/users/{tom_id}"),
        json!({"is_blocked": true}),
    )
    .await;
    assert_eq!(code, 200, "{v}");
    let seen = show(&mara, id).await;
    assert_eq!((&seen["members"], tours(&seen)), (&json!(1), vec![]));
}

/// Both at once, over and over: one of them is answered, the other told why not.
#[tokio::test]
async fn two_leaders_at_once_do_not_undo_each_other() {
    let s = Server::start().await;
    let (mara, tom, _eve, id) = club(&s, "open").await;
    let tom_id = id_of(&show(&mara, id).await, "Tom");
    mara.browser
        .send(
            Method::PATCH,
            &format!("/api/groups/{id}/members/{tom_id}"),
            json!({"role": "leader"}),
        )
        .await;
    let wish = proposal(&tom).await;
    for _ in 0..12 {
        let tour = tom
            .browser
            .ok(&format!("/api/groups/{id}/tours"), wish.clone())
            .await["id"]
            .clone();
        let (approve, back) = (
            format!("/api/tours/{tour}/approve"),
            format!("/api/tours/{tour}/return"),
        );
        let (a, b) = tokio::join!(
            status(&mara, Method::POST, &approve, json!({})),
            status(&tom, Method::POST, &back, json!({"reason": "Nein."})),
        );
        let mut codes = [a.0, b.0];
        codes.sort_unstable();
        assert_eq!(codes, [200, 400], "{a:?} {b:?}");
    }
}

#[tokio::test]
async fn two_leaders_leaving_at_once_never_leave_the_group_without_one() {
    let s = Server::start().await;
    let (mara, tom, eve, id) = club(&s, "open").await;
    enter(&eve, id).await;
    let tom_id = id_of(&show(&mara, id).await, "Tom");
    let leave = format!("/api/groups/{id}/leave");
    for round in 0..8 {
        mara.browser
            .send(
                Method::PATCH,
                &format!("/api/groups/{id}/members/{tom_id}"),
                json!({"role": "leader"}),
            )
            .await;
        let (a, b) = tokio::join!(
            status(&mara, Method::POST, &leave, json!({})),
            status(&tom, Method::POST, &leave, json!({})),
        );
        let mut codes = [a.0, b.0];
        codes.sort_unstable();
        assert_eq!(codes, [200, 400], "round {round}: {a:?} {b:?}");
        // Whoever left comes back and leads again, so that both lead for the next round.
        let (gone, stayed) = if a.0 == 200 {
            (&mara, &tom)
        } else {
            (&tom, &mara)
        };
        enter(gone, id).await;
        let back = id_of(
            &show(gone, id).await,
            if a.0 == 200 { "Mara" } else { "Tom" },
        );
        stayed
            .browser
            .send(
                Method::PATCH,
                &format!("/api/groups/{id}/members/{back}"),
                json!({"role": "leader"}),
            )
            .await;
    }
}

#[tokio::test]
async fn blocking_the_only_leader_hands_the_group_on() {
    let s = Server::start().await;
    let mara = first_admin(&s).await;
    let tom = invited(&s, &mara, "Tom", "tom@example.org").await;
    let eve = invited(&s, &mara, "Eve", "eve@example.org").await;
    let id = group(&tom, "open").await;
    enter(&eve, id).await;
    let tom_id = id_of(&show(&tom, id).await, "Tom");
    let (code, v) = status(
        &mara,
        Method::PATCH,
        &format!("/api/admin/users/{tom_id}"),
        json!({"is_blocked": true}),
    )
    .await;
    assert_eq!(code, 200, "{v}");
    assert_eq!(show(&eve, id).await["role"], "leader");
}

#[tokio::test]
async fn nobody_joins_a_group_whose_only_leader_is_blocked() {
    let s = Server::start().await;
    let mara = first_admin(&s).await;
    let tom = invited(&s, &mara, "Tom", "tom@example.org").await;
    let eve = invited(&s, &mara, "Eve", "eve@example.org").await;
    let id = group(&tom, "open").await;
    let users = mara.browser.get("/api/admin/users").await.1.to_string();
    assert!(users.contains("Tom"), "{users}");
    let tom_id: u64 = sqlx::query_scalar("SELECT id FROM users WHERE name = 'Tom'")
        .fetch_one(&s.db)
        .await
        .unwrap();
    let block = format!("/api/admin/users/{tom_id}");
    let (code, v) = status(&mara, Method::PATCH, &block, json!({"is_blocked": true})).await;
    assert_eq!(code, 200, "{v}");
    let (code, v) = status(
        &eve,
        Method::POST,
        &format!("/api/groups/{id}/join"),
        json!({}),
    )
    .await;
    assert_eq!(code, 400, "{v}");
}

#[tokio::test]
async fn an_assistant_asks_before_it_publishes_words_to_others() {
    let s = Server::start().await;
    let (mara, tom, _eve, id) = club(&s, "open").await;
    let hers = Assistant::connect(&s, &mara, "write").await;
    let group = json!({"name": "Neu", "description": "Hallo", "join": "open"});
    let asked = hers.call("group_create", group).await.unwrap_err();
    assert!(asked.contains("confirm"), "{asked}");
    let tour = propose(&tom, id).await;
    let back = json!({"id": tour, "reason": "Doppelt."});
    let asked = hers.call("tour_return", back).await.unwrap_err();
    assert!(asked.contains("confirm"), "{asked}");
}

#[tokio::test]
async fn an_invite_only_group_is_not_found_by_outsiders() {
    let s = Server::start().await;
    let (mara, _tom, eve, id) = club(&s, "invite").await;
    let (_, list) = eve.browser.get("/api/groups").await;
    assert_eq!(list["others"], json!([]), "{list}");
    let (code, v) = eve.browser.get(&format!("/api/groups/{id}")).await;
    assert_eq!(code, 404, "{v}");
    // Nor does anything else tell that there is one.
    let (code, v) = status(
        &eve,
        Method::POST,
        &format!("/api/groups/{id}/leave"),
        json!({}),
    )
    .await;
    assert_eq!(code, 404, "{v}");
    let (_, list) = mara.browser.get("/api/groups").await;
    assert_eq!(list["mine"][0]["id"], id, "{list}");
}

#[tokio::test]
async fn an_approved_tour_stays_until_its_new_version_is_approved() {
    let s = Server::start().await;
    let (mara, tom, _eve, id) = club(&s, "open").await;
    let first = propose(&tom, id).await;
    mara.browser
        .ok(&format!("/api/tours/{first}/approve"), json!({}))
        .await;
    let mut wish = proposal(&tom).await;
    wish["name"] = json!("Zur Mühle, neu");
    wish["replaces"] = json!(first);
    // Only the own tour of this group gets a new version.
    let mut hers = proposal(&mara).await;
    hers["replaces"] = json!(first);
    let (code, v) = status(
        &mara,
        Method::POST,
        &format!("/api/groups/{id}/tours"),
        hers,
    )
    .await;
    assert_eq!(code, 404, "{v}");
    let second = tom
        .browser
        .ok(&format!("/api/groups/{id}/tours"), wish)
        .await["id"]
        .as_u64()
        .unwrap();
    let (_, old) = tom.browser.get(&format!("/api/tours/{first}")).await;
    assert_eq!(
        (&old["name"], &old["state"]),
        (&json!("Zur Mühle"), &json!("approved"))
    );
    assert_eq!(old["next_version"], second, "{old}");
    let (_, new) = mara.browser.get(&format!("/api/tours/{second}")).await;
    assert_eq!(new["replaces"], first, "{new}");
    let approved = mara
        .browser
        .ok(&format!("/api/tours/{second}/approve"), json!({}))
        .await;
    assert_eq!(approved["id"], first);
    assert_eq!(tours(&show(&tom, id).await), [(first, "approved".into())]);
    let (_, now) = tom.browser.get(&format!("/api/tours/{first}")).await;
    assert_eq!(now["name"], "Zur Mühle, neu");
}

#[tokio::test]
async fn a_returned_proposal_goes_when_it_is_proposed_again() {
    let s = Server::start().await;
    let (mara, tom, _eve, id) = club(&s, "open").await;
    let first = propose(&tom, id).await;
    mara.browser
        .ok(
            &format!("/api/tours/{first}/return"),
            json!({"reason": "Zu kurz."}),
        )
        .await;
    let mut wish = proposal(&tom).await;
    wish["replaces"] = json!(first);
    let second = tom
        .browser
        .ok(&format!("/api/groups/{id}/tours"), wish)
        .await["id"]
        .as_u64()
        .unwrap();
    assert_eq!(tours(&show(&tom, id).await), [(second, "proposed".into())]);
}

#[tokio::test]
async fn the_tours_of_all_own_groups_are_listed_with_their_line_and_surfaces() {
    let s = Server::start().await;
    let (mara, tom, eve, id) = club(&s, "open").await;
    let tour = propose(&tom, id).await;
    let (_, mine) = tom.browser.get("/api/tours").await;
    let first = &mine["tours"][0];
    assert_eq!(
        (&first["id"], &first["group_id"], &first["group"]),
        (&json!(tour), &json!(id), &json!("Feierabendrunde"))
    );
    assert!(first["outline"].as_array().unwrap().len() >= 2, "{first}");
    assert!(first["shares"]["asphalt"].is_number(), "{first}");
    let (_, theirs) = eve.browser.get("/api/tours").await;
    assert_eq!(theirs["tours"], json!([]));
    assert_eq!(
        mara.browser.get("/api/tours").await.1["tours"][0]["id"],
        tour
    );
    let assistant = Assistant::connect(&s, &tom, "read").await;
    let listed = assistant.call("tours_list", json!({})).await.unwrap();
    assert_eq!(listed["tours"][0]["id"], tour, "{listed}");
    assert!(listed["tours"][0].get("outline").is_none(), "{listed}");
    let seen = assistant
        .call("group_read", json!({"id": id}))
        .await
        .unwrap();
    assert!(seen["tours"][0].get("outline").is_none(), "{seen}");
}
