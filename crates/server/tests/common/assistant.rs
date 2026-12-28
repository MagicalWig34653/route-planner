//! An assistant that connects the way Claude or ChatGPT do: finds out where, registers, sends the person to the
//! consent page, and fetches its keys.

use super::people::Person;
use super::{Server, random};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

pub const RETURN_TO: &str = "https://assistant.example/callback";

pub struct Assistant {
    http: reqwest::Client,
    pub url: String,
    pub client_id: String,
    pub access: String,
    pub refresh: String,
}

/// What the assistant puts into the address of the consent page.
pub struct Wish {
    pub request: Value,
    pub verifier: String,
}

pub async fn register(url: &str, body: Value) -> (u16, Value) {
    let r = reqwest::Client::new()
        .post(format!("{url}/oauth/register"))
        .json(&body)
        .send()
        .await
        .unwrap();
    (r.status().as_u16(), r.json().await.unwrap())
}

pub fn wish(url: &str, client_id: &str) -> Wish {
    let verifier = [random(), random(), random()].concat();
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(&verifier));
    Wish {
        request: json!({
            "response_type": "code", "client_id": client_id, "redirect_uri": RETURN_TO, "state": "st&te",
            "code_challenge": challenge, "code_challenge_method": "S256", "resource": format!("{url}/mcp"),
        }),
        verifier,
    }
}

/// The parameter of the address the browser is sent to.
pub fn part(address: &str, name: &str) -> Option<String> {
    url::Url::parse(address)
        .unwrap()
        .query_pairs()
        .find(|(k, _)| k == name)
        .map(|(_, v)| v.into_owned())
}

pub async fn token(url: &str, form: &[(&str, &str)]) -> (u16, Value) {
    let body = url::form_urlencoded::Serializer::new(String::new())
        .extend_pairs(form)
        .finish();
    let r = reqwest::Client::new()
        .post(format!("{url}/oauth/token"))
        .header("content-type", "application/x-www-form-urlencoded")
        .body(body)
        .send()
        .await
        .unwrap();
    (r.status().as_u16(), r.json().await.unwrap())
}

/// The person agrees; returns the code.
pub async fn agree(p: &Person, wish: &Wish, access: &str) -> String {
    let answer = p
        .browser
        .ok(
            "/api/connections",
            json!({"request": wish.request, "access": access}),
        )
        .await;
    let to = answer["go_to"].as_str().unwrap();
    assert!(to.starts_with(RETURN_TO), "{to}");
    assert_eq!(part(to, "state").as_deref(), Some("st&te"));
    part(to, "code").unwrap()
}

impl Assistant {
    pub async fn connect(s: &Server, p: &Person, access: &str) -> Self {
        let (status, client) = register(
            &s.url,
            json!({"client_name": "Claude", "redirect_uris": [RETURN_TO]}),
        )
        .await;
        assert_eq!(status, 201, "{client}");
        let client_id = client["client_id"].as_str().unwrap().to_owned();
        let wish = wish(&s.url, &client_id);
        let code = agree(p, &wish, access).await;
        let (status, keys) = token(
            &s.url,
            &[
                ("grant_type", "authorization_code"),
                ("client_id", &client_id),
                ("code", &code),
                ("redirect_uri", RETURN_TO),
                ("code_verifier", &wish.verifier),
            ],
        )
        .await;
        assert_eq!(status, 200, "{keys}");
        Self {
            http: reqwest::Client::new(),
            url: s.url.clone(),
            client_id,
            access: keys["access_token"].as_str().unwrap().into(),
            refresh: keys["refresh_token"].as_str().unwrap().into(),
        }
    }

    pub async fn send(&self, message: Value) -> (u16, Value) {
        let r = self
            .http
            .post(format!("{}/mcp", self.url))
            .bearer_auth(&self.access)
            .header("accept", "application/json, text/event-stream")
            .json(&message)
            .send()
            .await
            .unwrap();
        let status = r.status().as_u16();
        (status, r.json().await.unwrap_or(Value::Null))
    }

    pub async fn tools(&self) -> Vec<String> {
        let (status, v) = self
            .send(json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"}))
            .await;
        assert_eq!(status, 200, "{v}");
        v["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["name"].as_str().unwrap().to_owned())
            .collect()
    }

    /// Ok is what the tool returned, Err what it said instead.
    pub async fn call(&self, tool: &str, arguments: Value) -> Result<Value, String> {
        let (status, v) = self
            .send(json!({"jsonrpc": "2.0", "id": 7, "method": "tools/call",
                "params": {"name": tool, "arguments": arguments}}))
            .await;
        assert_eq!((status, &v["id"]), (200, &json!(7)), "{v}");
        let text = v["result"]["content"][0]["text"].as_str().unwrap();
        if v["result"]["isError"] == true {
            Err(text.into())
        } else {
            Ok(serde_json::from_str(text).unwrap_or_else(|_| json!(text)))
        }
    }

    pub async fn renew(&mut self) -> (u16, Value) {
        let (status, v) = token(
            &self.url,
            &[
                ("grant_type", "refresh_token"),
                ("client_id", &self.client_id),
                ("refresh_token", &self.refresh),
            ],
        )
        .await;
        if status == 200 {
            self.access = v["access_token"].as_str().unwrap().into();
            self.refresh = v["refresh_token"].as_str().unwrap().into();
        }
        (status, v)
    }

    pub async fn is_in(&self) -> bool {
        let (status, _) = self
            .send(json!({"jsonrpc": "2.0", "id": 1, "method": "ping"}))
            .await;
        assert!(status == 200 || status == 401, "{status}");
        status == 200
    }
}
