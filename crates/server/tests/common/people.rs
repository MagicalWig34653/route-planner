//! Ways to get accounts in a test, always through the same requests the app sends.

use super::passkey::Passkey;
use super::{Browser, Server};
use hmac::{Hmac, KeyInit, Mac};
use serde_json::{Value, json};

pub struct Person {
    pub browser: Browser,
    pub passkey: Passkey,
    pub recovery_codes: Vec<String>,
}

pub fn token_of(link: &str) -> String {
    link.split('#')
        .nth(1)
        .expect("the secret is behind the #")
        .trim()
        .to_string()
}

/// Goes through a link up to the passkey. `answer` may spoil the credential.
pub async fn join(browser: Browser, token: &str, name: &str, email: &str) -> Person {
    let flow = browser
        .ok(
            "/api/register/start",
            json!({"token": token, "name": name, "email": email}),
        )
        .await;
    assert_eq!(flow["mail_code"], false, "{flow}");
    finish_with_passkey(browser, &flow["flow"]).await
}

pub async fn finish_with_passkey(browser: Browser, flow: &Value) -> Person {
    let start = browser
        .ok("/api/register/passkey/options", json!({"flow": flow}))
        .await;
    let (passkey, credential) = Passkey::create(&start["options"], &browser.origin);
    let done = browser
        .ok(
            "/api/register/passkey",
            json!({"flow": flow, "credential": credential}),
        )
        .await;
    let recovery_codes = done["recovery_codes"]
        .as_array()
        .map(|c| c.iter().map(|c| c.as_str().unwrap().to_string()).collect())
        .unwrap_or_default();
    Person {
        browser,
        passkey,
        recovery_codes,
    }
}

pub async fn first_admin(s: &Server) -> Person {
    let (ok, out) = s.cli(&["admin-link"]);
    assert!(ok, "{out}");
    let link = out.lines().find(|l| l.contains("/setup#")).unwrap();
    join(s.browser(), &token_of(link), "Mara", "mara@example.org").await
}

pub async fn invited(s: &Server, admin: &Person, name: &str, email: &str) -> Person {
    let invitation = admin.browser.ok("/api/admin/invitations", json!({})).await;
    join(
        s.browser(),
        &token_of(invitation["link"].as_str().unwrap()),
        name,
        email,
    )
    .await
}

/// The code an authenticator app shows for a base32 secret, `steps` half minutes from now.
pub fn totp(secret: &str, steps: i64) -> String {
    let mut bits = 0u64;
    let mut n = 0;
    let mut key = Vec::new();
    for c in secret.bytes().filter(|c| *c != b' ') {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'2'..=b'7' => c - b'2' + 26,
            _ => panic!("not base32: {secret}"),
        };
        bits = bits << 5 | u64::from(v);
        n += 5;
        if n >= 8 {
            n -= 8;
            key.push((bits >> n) as u8);
        }
    }
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let step = (now / 30) as i64 + steps;
    let mut mac = <Hmac<sha1::Sha1> as KeyInit>::new_from_slice(&key).unwrap();
    mac.update(&step.to_be_bytes());
    let h = mac.finalize().into_bytes();
    let o = (h[19] & 15) as usize;
    let v = u32::from_be_bytes([h[o] & 0x7f, h[o + 1], h[o + 2], h[o + 3]]) % 1_000_000;
    format!("{v:06}")
}
