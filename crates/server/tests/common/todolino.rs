//! A stand-in for Todolino on this computer: OAuth with PKCE and rotating refresh tokens, and the two tools the
//! service uses (`list_projects`, `create_task`). Tests never talk to a real board.

use axum::extract::{Form, Query, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};

#[derive(Default)]
pub struct Board {
    /// (id, name) the person agreed to when connecting.
    pub projects: Vec<(String, String)>,
    /// The arguments of every `create_task`, as received.
    pub cards: Vec<Value>,
    pub renewals: usize,
    /// The connection was ended in Todolino.
    pub revoked: bool,
    /// The interface answers with an error, after a card was already made.
    pub down: bool,
    /// `create_task` says no.
    pub refuses: bool,
    /// Seconds an access token lives.
    pub lifetime: u64,
    redirects: Vec<String>,
    codes: HashMap<String, HashMap<String, String>>,
    access: String,
    refresh: String,
    issued: u64,
}

#[derive(Clone)]
struct Shared {
    url: String,
    board: Arc<Mutex<Board>>,
}

pub struct Todolino {
    pub url: String,
    board: Arc<Mutex<Board>>,
}

impl Todolino {
    pub async fn start() -> Self {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let board = Arc::new(Mutex::new(Board {
            projects: vec![(
                "11111111-1111-4111-8111-111111111111".into(),
                "Routenplaner".into(),
            )],
            lifetime: 900,
            ..Board::default()
        }));
        let shared = Shared {
            url: url.clone(),
            board: board.clone(),
        };
        let router = Router::new()
            .route("/oauth/register", post(register))
            .route("/oauth/authorize", get(authorize))
            .route("/oauth/token", post(token))
            .route("/mcp", post(mcp))
            .with_state(shared);
        tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        Self { url, board }
    }

    pub fn board(&self) -> MutexGuard<'_, Board> {
        self.board.lock().unwrap()
    }

    /// What the person does on Todolino's page: agree. Returns where the browser is sent back to.
    pub async fn agree(&self, address: &str) -> String {
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .unwrap();
        let answer = client.get(address).send().await.unwrap();
        assert_eq!(answer.status(), 303, "{address}");
        answer.headers()["location"].to_str().unwrap().to_owned()
    }
}

fn refused(error: &str) -> Response {
    (StatusCode::BAD_REQUEST, Json(json!({"error": error}))).into_response()
}

async fn register(State(s): State<Shared>, Json(body): Json<Value>) -> Response {
    let mut board = s.board.lock().unwrap();
    board.redirects = serde_json::from_value(body["redirect_uris"].clone()).unwrap();
    (StatusCode::CREATED, Json(json!({"client_id": "client-1"}))).into_response()
}

async fn authorize(State(s): State<Shared>, Query(q): Query<HashMap<String, String>>) -> Response {
    let mut board = s.board.lock().unwrap();
    let get = |name: &str| q.get(name).cloned().unwrap_or_default();
    if get("client_id") != "client-1"
        || !board.redirects.contains(&get("redirect_uri"))
        || get("resource") != format!("{}/mcp", s.url)
        || get("code_challenge_method") != "S256"
        || get("response_type") != "code"
        || get("scope") != "projects:read tasks:write"
    {
        return refused("invalid_request");
    }
    board.issued += 1;
    let code = format!("code-{}", board.issued);
    let back = format!("{}?code={code}&state={}", get("redirect_uri"), get("state"));
    board.codes.insert(code, q);
    (StatusCode::SEE_OTHER, [(header::LOCATION, back)]).into_response()
}

async fn token(State(s): State<Shared>, Form(form): Form<HashMap<String, String>>) -> Response {
    let mut board = s.board.lock().unwrap();
    let get = |name: &str| form.get(name).cloned().unwrap_or_default();
    let allowed = match get("grant_type").as_str() {
        "authorization_code" => board.codes.remove(&get("code")).is_some_and(|asked| {
            let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(get("code_verifier")));
            asked["code_challenge"] == challenge && asked["redirect_uri"] == get("redirect_uri")
        }),
        "refresh_token" => {
            let good = !board.revoked && get("refresh_token") == board.refresh;
            board.renewals += usize::from(good);
            good
        }
        _ => false,
    };
    if !allowed || get("client_id") != "client-1" {
        return refused("invalid_grant");
    }
    board.issued += 1;
    board.access = format!("access-{}", board.issued);
    board.refresh = format!("refresh-{}", board.issued);
    board.revoked = false;
    Json(
        json!({"access_token": board.access, "refresh_token": board.refresh, "token_type": "Bearer",
                "expires_in": board.lifetime}),
    )
    .into_response()
}

async fn mcp(State(s): State<Shared>, headers: HeaderMap, Json(body): Json<Value>) -> Response {
    let mut board = s.board.lock().unwrap();
    let bearer = format!("Bearer {}", board.access);
    if board.revoked || headers.get("authorization").and_then(|v| v.to_str().ok()) != Some(&bearer)
    {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let arguments = &body["params"]["arguments"];
    if board.down {
        if body["params"]["name"] == "create_task" {
            board.cards.push(arguments.clone());
        }
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    let result = match body["params"]["name"].as_str() {
        Some("list_projects") => json!(
            board
                .projects
                .iter()
                .map(|(id, name)| json!({"id": id, "name": name}))
                .collect::<Vec<_>>()
        ),
        Some("create_task")
            if !board.refuses
                && board
                    .projects
                    .iter()
                    .any(|(id, _)| arguments["projectID"] == *id) =>
        {
            board.cards.push(arguments.clone());
            json!({"id": "22222222-2222-4222-8222-222222222222"})
        }
        _ => {
            return Json(json!({"jsonrpc": "2.0", "id": body["id"], "result": {
                "isError": true, "content": [{"type": "text", "text": "not_found"}]}}))
            .into_response();
        }
    };
    Json(json!({"jsonrpc": "2.0", "id": body["id"], "result": {
        "content": [{"type": "text", "text": result.to_string()}]}}))
    .into_response()
}
