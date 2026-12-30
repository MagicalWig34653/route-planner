//! Planning one route together: its owner hands a link to people with an account; whoever takes it may change the
//! route and sees the others. Nobody else gets to it, and the owner can end it.

mod common;
use common::Server;
use common::assistant::Assistant;
use common::drawings::loop_of;
use common::people::{Person, first_admin, invited, token_of};
use reqwest::Method;
use serde_json::{Value, json};

async fn save(p: &Person, drawing: Value) -> u64 {
    p.browser.ok("/api/routes", drawing).await["id"]
        .as_u64()
        .unwrap()
}

async fn share(s: &Server, owner: &Person, route: u64) -> String {
    let link = owner
        .browser
        .ok(&format!("/api/routes/{route}/share"), json!({}))
        .await;
    let link = link["link"].as_str().unwrap();
    assert!(link.starts_with(&format!("{}/together#", s.url)), "{link}");
    token_of(link)
}

fn changed(name: &str, version: u64) -> Value {
    let mut d = loop_of(name);
    d["version"] = json!(version);
    d
}

async fn live(p: &Person, route: u64, since: u64, at: Value) -> Value {
    p.browser
        .ok(
            &format!("/api/routes/{route}/live"),
            json!({"since": since, "at": at}),
        )
        .await
}

#[tokio::test]
async fn two_people_change_one_route_and_see_each_other() {
    let s = Server::start().await;
    let mara = first_admin(&s).await;
    let tom = invited(&s, &mara, "Tom", "tom@example.org").await;
    let route = save(&mara, loop_of("Runde")).await;
    let token = share(&s, &mara, route).await;
    // The same link again, not a new one that ends the first.
    assert_eq!(share(&s, &mara, route).await, token);
    assert_eq!(
        tom.browser
            .ok("/api/together/join", json!({"token": token}))
            .await["id"],
        route
    );

    let (_, his) = tom.browser.get("/api/routes").await;
    assert_eq!(his["routes"][0]["shared_by"], "Mara", "{his}");
    assert_eq!(his["routes"][0]["folder_id"], Value::Null);
    let (_, hers) = mara.browser.get("/api/routes").await;
    assert_eq!(hers["routes"][0]["shared_with"], json!(["Tom"]), "{hers}");

    let first = live(&mara, route, 1, Value::Null).await;
    assert_eq!(
        (&first["version"], &first["route"]),
        (&json!(1), &Value::Null)
    );
    let (status, v) = tom
        .browser
        .send(
            Method::PUT,
            &format!("/api/routes/{route}"),
            changed("Neue Runde", 1),
        )
        .await;
    assert_eq!(status, 200, "{v}");
    live(&tom, route, 2, json!([10.79, 51.85])).await;

    let seen = live(&mara, route, 1, Value::Null).await;
    assert_eq!(seen["version"], 2);
    assert_eq!(seen["route"]["plan"]["name"], "Neue Runde");
    assert_eq!(
        seen["others"],
        json!([{"name": "Tom", "at": [10.79, 51.85]}])
    );
    let (status, v) = mara
        .browser
        .send(
            Method::PUT,
            &format!("/api/routes/{route}"),
            changed("Zu spät", 1),
        )
        .await;
    assert_eq!(
        (status.as_u16(), v["code"].as_str()),
        (409, Some("changed_elsewhere"))
    );
}

#[tokio::test]
async fn whoever_plans_along_may_change_the_route_and_nothing_else() {
    let s = Server::start().await;
    let mara = first_admin(&s).await;
    let tom = invited(&s, &mara, "Tom", "tom@example.org").await;
    let eve = invited(&s, &mara, "Eve", "eve@example.org").await;
    let route = save(&mara, loop_of("Runde")).await;
    let private = save(&mara, loop_of("Privat")).await;
    let token = share(&s, &mara, route).await;

    let (status, v) = s
        .browser()
        .post("/api/together/join", json!({"token": token}))
        .await;
    assert_eq!(status, 401, "without an account: {v}");
    let (status, _) = eve
        .browser
        .post("/api/together/join", json!({"token": "0".repeat(64)}))
        .await;
    assert_eq!(status, 404);
    tom.browser
        .ok("/api/together/join", json!({"token": token}))
        .await;
    // What Tom takes along is his own.
    let export = tom
        .browser
        .request(Method::GET, "/api/account/export")
        .send()
        .await
        .unwrap();
    let zip =
        zip::ZipArchive::new(std::io::Cursor::new(export.bytes().await.unwrap().to_vec())).unwrap();
    assert_eq!(zip.len(), 1, "only the page about the account");

    let denied: [(&Person, Method, String, Value); 9] = [
        (
            &eve,
            Method::GET,
            format!("/api/routes/{route}"),
            Value::Null,
        ),
        (
            &eve,
            Method::PUT,
            format!("/api/routes/{route}"),
            changed("x", 1),
        ),
        (
            &eve,
            Method::POST,
            format!("/api/routes/{route}/live"),
            json!({"since": 1}),
        ),
        (
            &tom,
            Method::GET,
            format!("/api/routes/{private}"),
            Value::Null,
        ),
        (
            &tom,
            Method::DELETE,
            "/api/routes".into(),
            json!({"ids": [route]}),
        ),
        (
            &tom,
            Method::PATCH,
            "/api/routes".into(),
            json!({"ids": [route], "folder_id": null}),
        ),
        (
            &tom,
            Method::PATCH,
            format!("/api/routes/{route}"),
            json!({"name": "x"}),
        ),
        (
            &tom,
            Method::POST,
            format!("/api/routes/{route}/share"),
            json!({}),
        ),
        (
            &tom,
            Method::DELETE,
            format!("/api/routes/{route}/share"),
            Value::Null,
        ),
    ];
    for (who, method, path, body) in denied {
        let (status, v) = who.browser.send(method.clone(), &path, body).await;
        assert_eq!(status, 404, "{method} {path}: {v}");
    }
    // Nor does a folder come along with a change.
    let folder = tom
        .browser
        .ok("/api/folders", json!({"name": "Toms"}))
        .await["id"]
        .clone();
    let mut d = changed("x", 1);
    d["folder_id"] = folder;
    let (status, v) = tom
        .browser
        .send(Method::PUT, &format!("/api/routes/{route}"), d)
        .await;
    assert_eq!(status, 404, "{v}");

    // Ended by the owner: gone at once, and the old link with it.
    let (status, v) = mara
        .browser
        .send(
            Method::DELETE,
            &format!("/api/routes/{route}/share"),
            Value::Null,
        )
        .await;
    assert_eq!(status, 200, "{v}");
    let (status, _) = tom.browser.get(&format!("/api/routes/{route}")).await;
    assert_eq!(status, 404);
    let (status, _) = tom
        .browser
        .post("/api/together/join", json!({"token": token}))
        .await;
    assert_eq!(status, 404);
    let again = share(&s, &mara, route).await;
    assert_ne!(again, token);
    // And whoever plans along may go.
    tom.browser
        .ok("/api/together/join", json!({"token": again}))
        .await;
    tom.browser
        .ok("/api/together/leave", json!({"id": route}))
        .await;
    let (status, _) = tom.browser.get(&format!("/api/routes/{route}")).await;
    assert_eq!(status, 404);
}

#[tokio::test]
async fn an_assistant_opens_and_closes_planning_together_only_when_asked() {
    let s = Server::start().await;
    let mara = first_admin(&s).await;
    let tom = invited(&s, &mara, "Tom", "tom@example.org").await;
    let route = save(&mara, loop_of("Runde")).await;
    let ai = Assistant::connect(&s, &mara, "write").await;
    let e = ai
        .call("route_share", json!({"id": route}))
        .await
        .unwrap_err();
    assert!(e.contains("confirm"), "{e}");
    let made = ai
        .call("route_share", json!({"id": route, "confirm": true}))
        .await
        .unwrap();
    let token = token_of(made["link"].as_str().unwrap());
    tom.browser
        .ok("/api/together/join", json!({"token": token}))
        .await;
    let listed = ai.call("routes_list", json!({})).await.unwrap();
    assert_eq!(listed["routes"][0]["shared_with"], json!(["Tom"]));
    let e = ai
        .call("route_unshare", json!({"id": route}))
        .await
        .unwrap_err();
    assert!(e.contains("confirm"), "{e}");
    ai.call("route_unshare", json!({"id": route, "confirm": true}))
        .await
        .unwrap();
    let (status, _) = tom.browser.get(&format!("/api/routes/{route}")).await;
    assert_eq!(status, 404);
}

#[tokio::test]
async fn whoever_plans_along_cannot_hand_the_route_to_the_world_or_swap_the_opened_file() {
    let s = Server::start().await;
    let mara = first_admin(&s).await;
    let tom = invited(&s, &mara, "Tom", "tom@example.org").await;
    let file = r#"<?xml version="1.0"?><gpx version="1.1"><wpt lat="52.00" lon="9.0"><name>Zuhause</name></wpt></gpx>"#;
    let route = save(&mara, common::drawings::opened(file)).await;
    let token = share(&s, &mara, route).await;
    tom.browser
        .ok("/api/together/join", json!({"token": token}))
        .await;

    let (_, his) = tom.browser.get(&format!("/api/routes/{route}")).await;
    assert!(his["plan"].get("original").is_none(), "{his}");
    let mut forged = common::drawings::opened(r#"<gpx version="1.1">forged</gpx>"#);
    forged["version"] = json!(1);
    let (status, v) = tom
        .browser
        .send(Method::PUT, &format!("/api/routes/{route}"), forged)
        .await;
    assert_eq!(status, 200, "{v}");
    let (_, hers) = mara.browser.get(&format!("/api/routes/{route}")).await;
    assert_eq!(
        hers["plan"]["original"]["bytes"],
        common::drawings::opened(file)["plan"]["original"]["bytes"],
        "her file is still hers"
    );

    // Longer than the opened file of the test, so that a ride along it would be possible.
    let long = save(&mara, common::drawings::eastward("Lang", 10.9, 29)).await;
    let token = share(&s, &mara, long).await;
    tom.browser
        .ok("/api/together/join", json!({"token": token}))
        .await;
    let wish = json!({"name": "Fremd", "starts_at": "2027-01-03T09:00", "route_id": long, "hide_ends": false});
    let (status, v) = tom.browser.post("/api/rides", wish).await;
    assert_eq!(status, 403, "{v}");
    let ai = Assistant::connect(&s, &tom, "write").await;
    let e = ai
        .call("route_link", json!({"id": long}))
        .await
        .unwrap_err();
    assert!(e.contains("gehört"), "{e}");
}
