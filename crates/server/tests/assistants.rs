//! Assistants: how they get in, what they may do, and how they are put out again.

mod common;
use common::Server;
use common::assistant::{Assistant, RETURN_TO, agree, part, register, token, wish};
use common::drawings::{loop_of, opened};
use common::people::{Person, first_admin, invited, token_of};
use reqwest::Method;
use serde_json::{Value, json};

async fn connections(p: &Person) -> Vec<Value> {
    let (status, v) = p.browser.get("/api/connections").await;
    assert_eq!(status, 200, "{v}");
    v["connections"].as_array().unwrap().clone()
}

async fn client(s: &Server) -> String {
    let (_, v) = register(
        &s.url,
        json!({"client_name": "Claude", "redirect_uris": [RETURN_TO]}),
    )
    .await;
    v["client_id"].as_str().unwrap().into()
}

#[tokio::test]
async fn an_assistant_finds_its_way_in_from_the_address_alone() {
    let s = Server::start().await;
    let mara = first_admin(&s).await;
    let r = reqwest::Client::new()
        .post(format!("{}/mcp", s.url))
        .json(&json!({"jsonrpc": "2.0", "id": 1, "method": "initialize"}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 401);
    let hint = r.headers()["www-authenticate"].to_str().unwrap().to_owned();
    let at = hint
        .split("resource_metadata=\"")
        .nth(1)
        .and_then(|h| h.split('"').next())
        .unwrap()
        .to_owned();
    let meta =
        async |url: String| -> Value { reqwest::get(url).await.unwrap().json().await.unwrap() };
    let resource = meta(at).await;
    assert_eq!(resource["resource"], json!(format!("{}/mcp", s.url)));
    assert_eq!(resource["authorization_servers"], json!([s.url]));
    let server = meta(format!("{}/.well-known/oauth-authorization-server", s.url)).await;
    assert_eq!(server["issuer"], json!(s.url));
    assert_eq!(server["code_challenge_methods_supported"], json!(["S256"]));
    for (field, path) in [
        ("registration_endpoint", "/oauth/register"),
        ("token_endpoint", "/oauth/token"),
        ("authorization_endpoint", "/oauth/authorize"),
    ] {
        assert_eq!(server[field], json!(format!("{}{path}", s.url)));
    }
    let page = reqwest::get(format!("{}/oauth/authorize?client_id=x", s.url))
        .await
        .unwrap();
    assert!(page.text().await.unwrap().contains("<title>app</title>"));

    let claude = Assistant::connect(&s, &mara, "read").await;
    let (_, v) = claude
        .send(json!({"jsonrpc": "2.0", "id": "a", "method": "initialize",
            "params": {"protocolVersion": "2025-06-18", "capabilities": {}}}))
        .await;
    assert_eq!(v["id"], "a");
    assert_eq!(v["result"]["protocolVersion"], "2025-06-18");
    assert_eq!(v["result"]["serverInfo"]["name"], "route-planner");
    let (status, _) = claude
        .send(json!({"jsonrpc": "2.0", "method": "notifications/initialized"}))
        .await;
    assert_eq!(status, 202);
    let (_, v) = claude
        .send(json!({"jsonrpc": "2.0", "id": 2, "method": "nonsense"}))
        .await;
    assert_eq!(v["error"]["code"], -32601);
    let get = reqwest::Client::new()
        .get(format!("{}/mcp", s.url))
        .bearer_auth(&claude.access)
        .send()
        .await
        .unwrap();
    assert_eq!(get.status(), 405);

    let shown = connections(&mara).await;
    assert_eq!(shown.len(), 1);
    assert_eq!(
        (&shown[0]["name"], &shown[0]["access"]),
        (&json!("Claude"), &json!("read"))
    );
    assert!(shown[0]["last_used_at"].is_string(), "{shown:?}");
}

#[tokio::test]
async fn an_assistant_asks_about_routes_and_sorts_them() {
    let s = Server::start().await;
    let mara = first_admin(&s).await;
    let b = &mara.browser;
    let folder = b.ok("/api/folders", json!({"name": "Harz"})).await["id"].clone();
    let mut d = loop_of("Hasseröder Runde");
    d["folder_id"] = folder.clone();
    let id = b.ok("/api/routes", d).await["id"].clone();
    let other = b.ok("/api/routes", opened("<gpx ><trkpt/></gpx>")).await["id"].clone();
    let ai = Assistant::connect(&s, &mara, "write").await;

    let me = ai.call("account_read", json!({})).await.unwrap();
    assert_eq!(me["user"]["name"], "Mara");
    let all = ai.call("routes_list", json!({})).await.unwrap();
    assert_eq!(all["routes"].as_array().unwrap().len(), 2, "{all}");
    assert_eq!(all["folders"], json!([{"id": folder, "name": "Harz"}]));
    assert!(all["routes"][0].get("outline").is_none(), "short: {all}");
    let found = ai
        .call("routes_list", json!({"text": "hasserode"}))
        .await
        .unwrap();
    assert_eq!(found["routes"][0]["id"], id, "by place: {found}");
    assert_eq!(found["routes"].as_array().unwrap().len(), 1);
    let found = ai
        .call("routes_list", json!({"folder_id": folder}))
        .await
        .unwrap();
    assert_eq!(found["routes"].as_array().unwrap().len(), 1);

    let route = ai.call("route_read", json!({"id": id})).await.unwrap();
    assert_eq!(
        (&route["length_m"], &route["climb_m"]),
        (&json!(2000), &json!(11))
    );
    assert_eq!(route["big_road_m"], 1000);
    assert_eq!(
        (&route["lowest_m"], &route["highest_m"]),
        (&json!(240.5), &json!(251.0))
    );
    assert_eq!(route["points"][0], json!([10.78, 51.84]));
    assert!(route.get("lines").is_none(), "no flood of coordinates");
    let gpx = ai.call("route_gpx", json!({"id": id})).await.unwrap();
    assert!(
        gpx.as_str()
            .unwrap()
            .contains("<name>Hasseröder Runde</name>")
    );

    ai.call("route_change", json!({"id": id, "name": "Abendrunde"}))
        .await
        .unwrap();
    let new = ai
        .call("folder_create", json!({"name": "Kurz"}))
        .await
        .unwrap()["id"]
        .clone();
    ai.call("routes_file", json!({"ids": [id, other], "folder_id": new}))
        .await
        .unwrap();
    ai.call("folder_change", json!({"id": new, "name": "Feierabend"}))
        .await
        .unwrap();
    let (_, seen) = b.get("/api/routes").await;
    assert!(
        seen["routes"]
            .as_array()
            .unwrap()
            .iter()
            .all(|r| r["folder_id"] == new),
        "{seen}"
    );
    assert!(seen.to_string().contains("Abendrunde") && seen.to_string().contains("Feierabend"));

    let link = ai.call("route_link", json!({"id": id})).await.unwrap();
    let file = reqwest::get(link["url"].as_str().unwrap()).await.unwrap();
    assert!(file.text().await.unwrap().contains("Abendrunde"));

    for (tool, arguments) in [
        ("routes_delete", json!({"ids": [id]})),
        ("folder_delete", json!({"id": new})),
    ] {
        let e = ai.call(tool, arguments.clone()).await.unwrap_err();
        assert!(e.contains("confirm"), "{tool} asks first: {e}");
        let mut sure = arguments;
        sure["confirm"] = json!(true);
        ai.call(tool, sure).await.unwrap();
    }
    let left = ai.call("routes_list", json!({})).await.unwrap();
    assert_eq!(left["routes"].as_array().unwrap().len(), 1);
    let e = ai.call("route_read", json!({"id": id})).await.unwrap_err();
    assert_eq!(e, "Das gibt es hier nicht (mehr).");
    let e = ai
        .call("route_read", json!({"id": "1/../2"}))
        .await
        .unwrap_err();
    assert!(e.contains("id"), "{e}");
}

#[tokio::test]
async fn an_assistant_may_only_what_its_person_allowed() {
    let s = Server::start().await;
    let mara = first_admin(&s).await;
    let mut tom = invited(&s, &mara, "Tom", "tom@example.org").await;
    let hers = mara.browser.ok("/api/routes", loop_of("Maras")).await["id"].clone();
    let his = tom.browser.ok("/api/routes", loop_of("Toms")).await["id"].clone();

    let reader = Assistant::connect(&s, &tom, "read").await;
    let tools = reader.tools().await;
    assert!(tools.contains(&"route_read".into()));
    for no in [
        "route_change",
        "routes_delete",
        "route_link",
        "invite",
        "users_list",
    ] {
        assert!(!tools.contains(&no.into()), "{no}");
        let e = reader
            .call(
                no,
                json!({"id": his, "ids": [his], "name": "x", "confirm": true}),
            )
            .await
            .unwrap_err();
        assert!(e.contains("erlaubt"), "{no}: {e}");
    }
    // Only one's own, even for an assistant of an admin.
    let writer = Assistant::connect(&s, &mara, "admin").await;
    assert!(
        reader
            .call("route_read", json!({"id": hers}))
            .await
            .is_err()
    );
    for (tool, arguments) in [
        ("route_read", json!({"id": his})),
        ("route_gpx", json!({"id": his})),
        ("route_link", json!({"id": his})),
        ("route_change", json!({"id": his, "name": "x"})),
        ("routes_delete", json!({"ids": [his], "confirm": true})),
        ("routes_file", json!({"ids": [his], "folder_id": null})),
    ] {
        assert_eq!(
            writer.call(tool, arguments).await.unwrap_err(),
            "Das gibt es hier nicht (mehr).",
            "{tool}"
        );
    }

    // Running the server: only admins can hand that on, and only as long as they are admins.
    let w = wish(&s.url, &client(&s).await);
    let (status, _) = tom
        .browser
        .post(
            "/api/connections",
            json!({"request": w.request, "access": "admin"}),
        )
        .await;
    assert_eq!(status, 403);
    assert_eq!(
        writer.call("server_overview", json!({})).await.unwrap()["accounts"]["total"],
        2
    );
    assert!(
        writer.call("users_list", json!({})).await.unwrap()["users"]
            .as_array()
            .unwrap()
            .len()
            == 2
    );
    let link = writer
        .call("invite", json!({"confirm": true}))
        .await
        .unwrap()["link"]
        .clone();
    assert!(link.as_str().unwrap().contains("/invite#"));
    let open = writer.call("invitations_list", json!({})).await.unwrap();
    let invitation = open["invitations"][0]["id"].clone();
    writer
        .call(
            "invitation_take_back",
            json!({"id": invitation, "confirm": true}),
        )
        .await
        .unwrap();
    // Nothing that lets somebody else in for good, or that carries secrets.
    let tools = writer.tools().await;
    assert!(
        !tools.iter().any(|t| [
            "password",
            "passkey",
            "secret",
            "setup_link",
            "user_change",
            "user_delete"
        ]
        .iter()
        .any(|no| t.contains(no))),
        "{tools:?}"
    );
    let id: u64 = sqlx::query_scalar("SELECT id FROM users WHERE name = 'Tom'")
        .fetch_one(&s.db)
        .await
        .unwrap();
    mara.browser
        .send(
            Method::PATCH,
            &format!("/api/admin/users/{id}"),
            json!({"is_admin": true}),
        )
        .await;
    tom.passkey.sign_in(&tom.browser).await;
    let (_, users) = tom.browser.get("/api/admin/users").await;
    let marked: u64 = sqlx::query_scalar("SELECT id FROM users WHERE name = 'Mara'")
        .fetch_one(&s.db)
        .await
        .unwrap();
    let (status, v) = tom
        .browser
        .send(
            Method::PATCH,
            &format!("/api/admin/users/{marked}"),
            json!({"is_admin": false}),
        )
        .await;
    assert_eq!(status, 200, "{v} {users}");
    assert!(writer.call("server_overview", json!({})).await.is_err());
    assert!(!writer.tools().await.contains(&"invite".into()));
    assert_eq!(
        connections(&mara).await[0]["access"],
        "write",
        "and it does not come back"
    );
}

/// The test area as whole files: kept as ranges of a large file, which are mostly holes here.
fn roads(s: &Server) {
    let part = std::fs::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../app/tests/data/roads/E10_N50.rd5.part"
    ))
    .unwrap();
    let start = 4 + u32::from_le_bytes(part[..4].try_into().unwrap()) as usize;
    let header: Value = serde_json::from_slice(&part[4..start]).unwrap();
    std::fs::create_dir_all(s.dir.join("data/roads")).unwrap();
    let file = std::fs::File::create(s.dir.join("data/roads/E10_N50.rd5")).unwrap();
    file.set_len(header["size"].as_u64().unwrap()).unwrap();
    let mut at = start;
    for range in header["ranges"].as_array().unwrap() {
        let length = range[1].as_u64().unwrap() as usize;
        std::os::unix::fs::FileExt::write_all_at(
            &file,
            &part[at..at + length],
            range[0].as_u64().unwrap(),
        )
        .unwrap();
        at += length;
    }
    std::fs::create_dir_all(s.dir.join("data/terrain")).unwrap();
    std::fs::copy(
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../app/tests/data/terrain/terrain.pmtiles"
        ),
        s.dir.join("data/terrain/terrain.pmtiles"),
    )
    .unwrap();
}

#[tokio::test]
async fn an_assistant_plans_a_route_on_real_roads() {
    let s = Server::start().await;
    roads(&s);
    let mara = first_admin(&s).await;
    let ai = Assistant::connect(&s, &mara, "write").await;
    let wish = json!({
        "name": "Nach Silstedt", "bike": "gravel", "closed": true,
        "points": [{"lon": 10.7905, "lat": 51.8425, "name": "Wernigerode"}, {"lon": 10.83, "lat": 51.86, "name": "Silstedt"}],
    });
    let planned = ai.call("route_plan", wish.clone()).await.unwrap();
    let length = planned["length_m"].as_u64().unwrap();
    assert!(
        (6_000..14_000).contains(&length),
        "there and back: {planned}"
    );
    assert_eq!(planned["places"], json!(["Wernigerode", "Silstedt"]));
    let climb = planned["climb_m"].as_u64().unwrap();
    assert!((20..60).contains(&climb), "{planned}");
    let (_, full) = mara
        .browser
        .get(&format!("/api/routes/{}", planned["id"]))
        .await;
    assert_eq!(full["plan"]["closed"], true);
    assert_eq!(full["plan"]["legs"][1]["kind"], "routed");
    assert!(full["lines"][0][1]["coordinates"].as_array().unwrap().len() > 20);
    let e = |field: &str, value: Value| {
        let mut w = wish.clone();
        w[field] = value;
        ai.call("route_plan", w)
    };
    let sea = e(
        "points",
        json!([{"lon": 10.79, "lat": 51.84}, {"lon": 3.0, "lat": 56.0}]),
    )
    .await;
    assert!(sea.unwrap_err().contains("km"), "too far");
    let nowhere = e(
        "points",
        json!([{"lon": 10.79, "lat": 51.84}, {"lon": 10.2, "lat": 51.5}]),
    )
    .await;
    assert!(nowhere.is_err());
    let unmapped = e(
        "points",
        json!([{"lon": 15.1, "lat": 51.84}, {"lon": 15.2, "lat": 51.9}]),
    )
    .await;
    assert!(unmapped.unwrap_err().contains("Karte"));
    assert!(e("bike", json!("unicycle")).await.is_err());
    assert_eq!(
        ai.call("routes_list", json!({})).await.unwrap()["routes"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    let reader = Assistant::connect(&s, &mara, "read").await;
    assert!(reader.call("route_plan", wish).await.is_err());
}

#[tokio::test]
async fn long_stretches_are_planned_here_for_people_with_an_account() {
    let s = Server::start().await;
    roads(&s);
    let leg = json!({"from": [10.68, 51.864], "to": [10.91, 51.87], "bike": "road", "avoidBigRoads": true});
    let (status, _) = s.browser().post("/api/legs", leg.clone()).await;
    assert_eq!(status, 401, "nobody else makes the server calculate");
    let mara = first_admin(&s).await;
    let (status, line) = mara.browser.post("/api/legs", leg.clone()).await;
    assert_eq!(status, 200, "{line}");
    assert!(line["coordinates"].as_array().unwrap().len() > 100);
    assert_eq!(line["sections"][0]["start"], 0);
    // One at a time, so that nobody takes the turns of everybody else.
    let all = (0..4).map(|_| mara.browser.post("/api/legs", leg.clone()));
    let status = futures::future::join_all(all).await;
    assert!(status.iter().any(|(s, _)| *s == 200) && status.iter().any(|(s, _)| *s == 503));
    assert_eq!(mara.browser.post("/api/legs", leg).await.0, 200);
}

#[tokio::test]
async fn a_code_is_good_for_one_assistant_once() {
    let s = Server::start().await;
    let mara = first_admin(&s).await;
    let id = client(&s).await;
    let other = client(&s).await;
    let redeem = async |code: &str, client: &str, uri: &str, verifier: &str| {
        token(
            &s.url,
            &[
                ("grant_type", "authorization_code"),
                ("client_id", client),
                ("code", code),
                ("redirect_uri", uri),
                ("code_verifier", verifier),
            ],
        )
        .await
    };
    for spoiled in 0..4 {
        let w = wish(&s.url, &id);
        let code = agree(&mara, &w, "read").await;
        let wrong = "a".repeat(48);
        let (client, uri, verifier) = match spoiled {
            0 => (other.as_str(), RETURN_TO, w.verifier.as_str()),
            1 => (id.as_str(), "https://evil.example/", w.verifier.as_str()),
            2 => (id.as_str(), RETURN_TO, wrong.as_str()),
            _ => {
                sqlx::query(
                    "UPDATE oauth_codes SET expires_at = UTC_TIMESTAMP() - INTERVAL 1 SECOND",
                )
                .execute(&s.db)
                .await
                .unwrap();
                (id.as_str(), RETURN_TO, w.verifier.as_str())
            }
        };
        let (status, v) = redeem(&code, client, uri, verifier).await;
        assert_eq!(
            (status, &v["error"]),
            (400, &json!("invalid_grant")),
            "{spoiled}"
        );
        let (status, _) = redeem(&code, &id, RETURN_TO, &w.verifier).await;
        assert_eq!(status, 400, "used up by the wrong try as well: {spoiled}");
    }
    let w = wish(&s.url, &id);
    let code = agree(&mara, &w, "read").await;
    let (status, _) = redeem(&code, &id, RETURN_TO, &w.verifier).await;
    assert_eq!(status, 200);
    let (status, _) = redeem(&code, &id, RETURN_TO, &w.verifier).await;
    assert_eq!(status, 400);
    // The same assistant again takes the place of its older connection.
    let w = wish(&s.url, &id);
    let code = agree(&mara, &w, "write").await;
    assert_eq!(redeem(&code, &id, RETURN_TO, &w.verifier).await.0, 200);
    let shown = connections(&mara).await;
    assert_eq!(shown.len(), 1);
    assert_eq!(shown[0]["access"], "write");
}

#[tokio::test]
async fn keys_are_renewed_and_a_copied_one_ends_the_connection() {
    let s = Server::start().await;
    let mara = first_admin(&s).await;
    let mut ai = Assistant::connect(&s, &mara, "read").await;
    let (old_access, old_refresh) = (ai.access.clone(), ai.refresh.clone());
    assert_eq!(ai.renew().await.0, 200);
    assert!(ai.is_in().await);
    let new = std::mem::replace(&mut ai.access, old_access);
    assert!(!ai.is_in().await, "the old key is worth nothing");
    ai.access = new;
    // Keys last an hour.
    sqlx::query("UPDATE connections SET access_expires_at = UTC_TIMESTAMP() - INTERVAL 1 SECOND")
        .execute(&s.db)
        .await
        .unwrap();
    assert!(!ai.is_in().await);
    assert_eq!(ai.renew().await.0, 200);
    assert_eq!(ai.renew().await.0, 200);
    // Somebody shows the one before: it was copied.
    ai.refresh = old_refresh;
    assert_eq!(ai.renew().await.0, 400);
    assert!(!ai.is_in().await);
    assert!(connections(&mara).await.is_empty());
}

#[tokio::test]
async fn whoever_takes_care_of_the_account_puts_assistants_out() {
    let s = Server::start().await;
    let mara = first_admin(&s).await;
    let tom = invited(&s, &mara, "Tom", "tom@example.org").await;
    let ai = Assistant::connect(&s, &tom, "write").await;
    let id = connections(&tom).await[0]["id"].clone();
    // Not by somebody else.
    let at = format!("/api/connections/{id}");
    assert_eq!(
        mara.browser.send(Method::DELETE, &at, Value::Null).await.0,
        404
    );
    assert!(ai.is_in().await);
    assert_eq!(
        tom.browser.send(Method::DELETE, &at, Value::Null).await.0,
        200
    );
    assert!(!ai.is_in().await);

    let user: u64 = sqlx::query_scalar("SELECT id FROM users WHERE name = 'Tom'")
        .fetch_one(&s.db)
        .await
        .unwrap();
    let mut ai = Assistant::connect(&s, &tom, "write").await;
    let person = format!("/api/admin/users/{user}");
    let b = &mara.browser;
    b.send(Method::PATCH, &person, json!({"is_blocked": true}))
        .await;
    assert!(!ai.is_in().await, "blocked");
    assert_eq!(ai.renew().await.0, 400);
    b.send(Method::PATCH, &person, json!({"is_blocked": false}))
        .await;
    // The sign-in is set up anew because the old one got into wrong hands: whatever was connected is out.
    let link = b.ok(&format!("{person}/setup-link"), json!({})).await["link"].clone();
    let tom = common::people::join(s.browser(), &token_of(link.as_str().unwrap()), "", "").await;
    assert!(!ai.is_in().await);
    assert!(connections(&tom).await.is_empty());
    let ai = Assistant::connect(&s, &tom, "write").await;
    let (status, _) = tom
        .browser
        .send(Method::DELETE, "/api/account", json!({"confirm": true}))
        .await;
    assert_eq!(status, 200);
    assert!(!ai.is_in().await);
}

#[tokio::test]
async fn nobody_is_talked_into_a_connection() {
    let s = Server::start().await;
    let mara = first_admin(&s).await;
    // Only addresses that belong to somebody: https, or a program on the own computer.
    for uri in [
        "http://assistant.example/callback",
        "javascript:alert(1)",
        "https://user:pw@assistant.example/",
        "https://assistant.example/#x",
        "data:text/html,x",
        "",
    ] {
        let (status, v) =
            register(&s.url, json!({"client_name": "x", "redirect_uris": [uri]})).await;
        assert_eq!(
            (status, &v["error"]),
            (400, &json!("invalid_redirect_uri")),
            "{uri}"
        );
    }
    let (_, v) = register(
        &s.url,
        json!({"client_name": "Cla\u{202e}ude\n", "redirect_uris": ["http://127.0.0.1:1/cb"]}),
    )
    .await;
    assert_eq!(v["client_name"], "Claude");
    let local = v["client_id"].as_str().unwrap().to_owned();

    let id = client(&s).await;
    let check = async |request: &Value| {
        mara.browser
            .post("/api/connections/check", json!({"request": request}))
            .await
    };
    let good = wish(&s.url, &id).request;
    let (_, v) = check(&good).await;
    assert_eq!(
        v,
        json!({"name": "Claude", "returns_to": "assistant.example", "access": ["read", "write", "admin"]})
    );
    let mut port = wish(&s.url, &local).request;
    port["redirect_uri"] = json!("http://127.0.0.1:53211/cb");
    assert_eq!(check(&port).await.1["returns_to"], "deinem Computer");
    let spoil = |field: &str, value: Value| {
        let mut r = good.clone();
        r[field] = value;
        r
    };
    // To a stranger nothing is sent, not even an error.
    for (field, value) in [
        ("client_id", json!("nobody")),
        ("redirect_uri", json!("https://evil.example/")),
        (
            "redirect_uri",
            json!("https://assistant.example/callback/../x"),
        ),
    ] {
        let (status, v) = check(&spoil(field, value)).await;
        assert_eq!(status, 400, "{field}");
        assert!(v["go_to"].is_null(), "{v}");
    }
    // A known one neither: the person did not agree to go there.
    for (field, value) in [
        ("response_type", json!("token")),
        ("code_challenge_method", json!("plain")),
        ("code_challenge", json!("short")),
        ("resource", json!("https://other.example/mcp")),
    ] {
        let (status, v) = check(&spoil(field, value)).await;
        assert_eq!(status, 400, "{field}");
        assert!(v["go_to"].is_null(), "{v}");
    }
    let no = mara
        .browser
        .ok("/api/connections", json!({"request": good, "access": null}))
        .await;
    assert_eq!(
        part(no["go_to"].as_str().unwrap(), "error").as_deref(),
        Some("access_denied")
    );
    assert_eq!(
        part(no["go_to"].as_str().unwrap(), "iss"),
        Some(s.url.clone())
    );
    // Letting somebody in needs the person itself, at this very page.
    let r = reqwest::Client::new()
        .post(format!("{}/api/connections", s.url))
        .header("origin", "https://evil.example")
        .json(&json!({"request": good, "access": "read"}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 403);
    assert_eq!(
        s.browser()
            .post(
                "/api/connections",
                json!({"request": good, "access": "read"})
            )
            .await
            .0,
        401
    );
    sqlx::query("UPDATE sessions SET confirmed_at = UTC_TIMESTAMP() - INTERVAL 16 MINUTE")
        .execute(&s.db)
        .await
        .unwrap();
    let (status, v) = mara
        .browser
        .post(
            "/api/connections",
            json!({"request": good, "access": "read"}),
        )
        .await;
    assert_eq!(
        (status.as_u16(), &v["code"]),
        (403, &json!("confirm_identity"))
    );
}

#[tokio::test]
async fn keys_open_one_door_only() {
    let s = Server::start().await;
    let mara = first_admin(&s).await;
    let ai = Assistant::connect(&s, &mara, "admin").await;
    let http = reqwest::Client::new();
    for path in ["/api/me", "/api/routes", "/api/admin/overview"] {
        let r = http
            .get(format!("{}{path}", s.url))
            .bearer_auth(&ai.access)
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 401, "{path}");
    }
    // The browser of a signed-in person cannot be used from another page, and neither can a key.
    let ping = json!({"jsonrpc": "2.0", "id": 1, "method": "ping"});
    let (status, _) = mara.browser.post("/mcp", ping.clone()).await;
    assert_eq!(status, 401);
    let r = http
        .post(format!("{}/mcp", s.url))
        .bearer_auth(&ai.access)
        .header("origin", "https://evil.example")
        .json(&ping)
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 403);
    for key in [ai.refresh.as_str(), "", "x"] {
        let r = http
            .post(format!("{}/mcp", s.url))
            .bearer_auth(key)
            .json(&ping)
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 401);
    }
    // Nothing readable is stored.
    let stored: (String, String) =
        sqlx::query_as("SELECT access_hash, refresh_hash FROM connections")
            .fetch_one(&s.db)
            .await
            .unwrap();
    assert!(!ai.access.contains(&stored.0) && stored.1 != ai.refresh);
}

#[tokio::test]
async fn strangers_cannot_fill_the_server_with_registrations() {
    let s = Server::start().await;
    let wish = json!({"client_name": "x", "redirect_uris": [RETURN_TO]});
    let mut refused = false;
    for _ in 0..40 {
        refused = register(&s.url, wish.clone()).await.0 == 429;
        if refused {
            break;
        }
    }
    assert!(refused);
    let (status, _) = register(
        &s.url,
        json!({"client_name": "x".repeat(70_000), "redirect_uris": [RETURN_TO]}),
    )
    .await;
    assert!(status == 400 || status == 413 || status == 429, "{status}");
}
