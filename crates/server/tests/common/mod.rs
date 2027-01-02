//! Starts the real program with its own database. Needs a MariaDB with a user that may create databases:
//! TEST_DATABASE_URL, by default mysql://root:test@127.0.0.1:33317.
#![allow(dead_code)]

pub mod assistant;
pub mod drawings;
pub mod mailbox;
pub mod maps;
pub mod passkey;
pub mod people;
pub mod s3;
pub mod todolino;

use reqwest::{Method, StatusCode};
use serde_json::Value;
use sqlx::MySqlPool;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::Duration;

pub const DATA_KEY: &str = "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff";

pub fn database_server() -> String {
    std::env::var("TEST_DATABASE_URL")
        .unwrap_or_else(|_| "mysql://root:test@127.0.0.1:33317".into())
}

pub fn random() -> String {
    format!("{:016x}", rand::random::<u64>())
}

pub fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

pub struct Server {
    child: Child,
    pub port: u16,
    pub url: String,
    pub database: String,
    pub db: MySqlPool,
    pub dir: PathBuf,
    env: Vec<(String, String)>,
}

impl Server {
    pub async fn start() -> Self {
        Self::with(&[]).await
    }

    pub async fn with(env: &[(&str, &str)]) -> Self {
        let database = format!("rp_test_{}", random());
        let root = MySqlPool::connect(&database_server())
            .await
            .expect("tests need a MariaDB, see tests/common/mod.rs");
        sqlx::query(sqlx::AssertSqlSafe(format!("CREATE DATABASE {database}")))
            .execute(&root)
            .await
            .unwrap();
        let url = format!("{}/{database}", database_server());
        let db = MySqlPool::connect(&url).await.unwrap();
        let dir = std::env::temp_dir().join(&database);
        for sub in ["app/assets", "data/map", "data/search", "cache"] {
            std::fs::create_dir_all(dir.join(sub)).unwrap();
        }
        std::fs::write(
            dir.join("app/index.html"),
            "<!doctype html><title>app</title>",
        )
        .unwrap();
        std::fs::write(dir.join("app/assets/main-abc.js"), "export {}").unwrap();
        std::fs::write(dir.join("app/assets/router.wasm"), b"\0asm").unwrap();
        let port = free_port();
        let env = env
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        let mut server = Self {
            child: Command::new("true").spawn().unwrap(),
            port,
            url: format!("http://localhost:{port}"),
            database,
            db,
            dir,
            env,
        };
        server.run().await;
        server
    }

    fn command(&self) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_route-planner"));
        c.env_clear()
            .env("PATH", std::env::var("PATH").unwrap())
            .env("RUST_LOG", "warn")
            .env(
                "DATABASE_URL",
                format!("{}/{}", database_server(), self.database),
            )
            .env("ROUTE_PLANNER_LISTEN", format!("127.0.0.1:{}", self.port))
            .env("ROUTE_PLANNER_PUBLIC_URL", &self.url)
            .env("ROUTE_PLANNER_DATA_KEY", DATA_KEY)
            .env("ROUTE_PLANNER_APP_DIR", self.dir.join("app"))
            .env("ROUTE_PLANNER_DATA_DIR", self.dir.join("data"))
            .env("ROUTE_PLANNER_CACHE_DIR", self.dir.join("cache"))
            .envs(self.env.iter().map(|(k, v)| (k.as_str(), v.as_str())));
        c
    }

    async fn run(&mut self) {
        let _ = self.child.wait();
        self.child = self.command().spawn().unwrap();
        for _ in 0..200 {
            if let Ok(r) = reqwest::get(format!("{}/ready", self.url)).await
                && r.status() == 200
            {
                return;
            }
            if let Ok(Some(status)) = self.child.try_wait() {
                panic!("the program ended: {status}");
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("the program did not become ready");
    }

    /// Stops the program and starts it again with further settings.
    pub async fn restart(&mut self, env: &[(&str, &str)]) {
        self.child.kill().unwrap();
        for (k, v) in env {
            self.env.push((k.to_string(), v.to_string()));
        }
        self.run().await;
    }

    /// Runs a command of the program; returns (success, output).
    pub fn cli(&self, args: &[&str]) -> (bool, String) {
        let out = self
            .command()
            .args(args)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .output()
            .unwrap();
        (
            out.status.success(),
            String::from_utf8_lossy(&out.stdout).into_owned()
                + &String::from_utf8_lossy(&out.stderr),
        )
    }

    pub fn browser(&self) -> Browser {
        Browser::at(&self.url)
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.dir);
        let name = self.database.clone();
        // Dropping the database needs a runtime of its own: the test's may already be gone.
        let _ = std::thread::spawn(move || {
            tokio::runtime::Runtime::new().unwrap().block_on(async {
                if let Ok(root) = MySqlPool::connect(&database_server()).await {
                    let _ = sqlx::query(sqlx::AssertSqlSafe(format!("DROP DATABASE {name}")))
                        .execute(&root)
                        .await;
                }
            })
        })
        .join();
    }
}

/// A browser at one address: keeps its cookies and says where a request comes from.
#[derive(Clone)]
pub struct Browser {
    pub origin: String,
    client: reqwest::Client,
    /// Address the reverse proxy reports for this browser.
    pub ip: Option<String>,
}

impl Browser {
    pub fn at(origin: &str) -> Self {
        // "*.localhost" does not resolve everywhere.
        let url = reqwest::Url::parse(origin).unwrap();
        let host = url.host_str().unwrap().to_string();
        let port = url.port_or_known_default().unwrap();
        Self {
            origin: origin.into(),
            client: reqwest::Client::builder()
                .cookie_store(true)
                .redirect(reqwest::redirect::Policy::none())
                .resolve(&host, ([127, 0, 0, 1], port).into())
                .build()
                .unwrap(),
            ip: None,
        }
    }

    pub fn from(mut self, ip: &str) -> Self {
        self.ip = Some(ip.into());
        self
    }

    pub fn request(&self, method: Method, path: &str) -> reqwest::RequestBuilder {
        let mut r = self
            .client
            .request(method.clone(), format!("{}{path}", self.origin));
        if method != Method::GET && method != Method::HEAD {
            r = r.header("origin", &self.origin);
        }
        if let Some(ip) = &self.ip {
            r = r.header("x-forwarded-for", ip);
        }
        r
    }

    pub async fn send(&self, method: Method, path: &str, body: Value) -> (StatusCode, Value) {
        let mut r = self.request(method, path);
        if !body.is_null() {
            r = r.json(&body);
        }
        let r = r.send().await.unwrap();
        let status = r.status();
        let text = r.text().await.unwrap();
        (
            status,
            serde_json::from_str(&text).unwrap_or(Value::String(text)),
        )
    }

    pub async fn get(&self, path: &str) -> (StatusCode, Value) {
        self.send(Method::GET, path, Value::Null).await
    }

    pub async fn post(&self, path: &str, body: Value) -> (StatusCode, Value) {
        self.send(Method::POST, path, body).await
    }

    /// Posts and expects success.
    pub async fn ok(&self, path: &str, body: Value) -> Value {
        let (status, v) = self.post(path, body).await;
        assert!(status.is_success(), "{path}: {status} {v}");
        v
    }
}
