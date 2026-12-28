//! A passkey as a device would keep it, written after the WebAuthn specification.

use super::{Browser, random};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD as B64};
use p256::ecdsa::{Signature, SigningKey, signature::Signer};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

#[derive(Clone)]
pub struct Passkey {
    id: Vec<u8>,
    key: SigningKey,
    pub user_handle: String,
    pub rp_id: String,
    counter: u32,
    /// false: the device did not check face, finger or code.
    pub verifies: bool,
}

fn client_data(kind: &str, options: &Value, origin: &str) -> Vec<u8> {
    json!({"type": kind, "challenge": options["publicKey"]["challenge"], "origin": origin, "crossOrigin": false})
        .to_string()
        .into_bytes()
}

fn cbor_bytes(b: &[u8]) -> Vec<u8> {
    let mut out = match b.len() {
        n if n < 24 => vec![0x40 | n as u8],
        n if n < 256 => vec![0x58, n as u8],
        n => vec![0x59, (n >> 8) as u8, n as u8],
    };
    out.extend(b);
    out
}

impl Passkey {
    /// What a browser at `origin` answers to creation options.
    pub fn create(options: &Value, origin: &str) -> (Self, Value) {
        Self::create_with(options, origin, true)
    }

    pub fn create_with(options: &Value, origin: &str, verifies: bool) -> (Self, Value) {
        let o = &options["publicKey"];
        assert_eq!(
            o["authenticatorSelection"]["userVerification"], "required",
            "{o}"
        );
        assert_eq!(
            o["authenticatorSelection"]["residentKey"], "required",
            "{o}"
        );
        let secret: Vec<u8> = Sha256::digest(random()).to_vec();
        let key = SigningKey::from_slice(&secret).unwrap();
        let me = Self {
            id: Sha256::digest(random())[..20].to_vec(),
            key,
            user_handle: o["user"]["id"].as_str().unwrap().into(),
            rp_id: o["rp"]["id"].as_str().unwrap().into(),
            counter: 0,
            verifies,
        };
        let point = me.key.verifying_key().to_sec1_point(false);
        let mut cose = vec![0xa5, 0x01, 0x02, 0x03, 0x26, 0x20, 0x01, 0x21];
        cose.extend(cbor_bytes(point.x().unwrap()));
        cose.push(0x22);
        cose.extend(cbor_bytes(point.y().unwrap()));
        let mut data = me.authenticator_data(0x40);
        data.extend([0u8; 16]);
        data.extend((me.id.len() as u16).to_be_bytes());
        data.extend(&me.id);
        data.extend(cose);
        let mut attestation = vec![0xa3, 0x63];
        attestation.extend(b"fmt\x64none\x67attStmt\xa0\x68authData");
        attestation.extend(cbor_bytes(&data));
        let id = B64.encode(&me.id);
        let answer = json!({
            "id": id, "rawId": id, "type": "public-key", "extensions": {},
            "response": {
                "attestationObject": B64.encode(attestation),
                "clientDataJSON": B64.encode(client_data("webauthn.create", options, origin)),
            },
        });
        (me, answer)
    }

    fn authenticator_data(&self, extra: u8) -> Vec<u8> {
        let mut data = Sha256::digest(&self.rp_id).to_vec();
        data.push(0x01 | if self.verifies { 0x04 } else { 0 } | extra);
        data.extend(self.counter.to_be_bytes());
        data
    }

    /// What a browser at `origin` answers to a sign-in question.
    pub fn answer(&mut self, options: &Value, origin: &str) -> Value {
        assert_eq!(options["publicKey"]["userVerification"], "required");
        self.counter += 1;
        let data = self.authenticator_data(0);
        let client = client_data("webauthn.get", options, origin);
        let mut signed = data.clone();
        signed.extend(Sha256::digest(&client));
        let signature: Signature = self.key.sign(&signed);
        let id = B64.encode(&self.id);
        json!({
            "id": id, "rawId": id, "type": "public-key", "extensions": {},
            "response": {
                "authenticatorData": B64.encode(data),
                "clientDataJSON": B64.encode(client),
                "signature": B64.encode(signature.to_der()),
                "userHandle": self.user_handle,
            },
        })
    }

    /// A copy whose counter was left behind.
    pub fn copied(&self) -> Self {
        let mut copy = self.clone();
        copy.counter = 0;
        copy
    }

    /// For addresses that may not even ask any more.
    pub async fn sign_in_status(&mut self, b: &Browser) -> u16 {
        let (status, _) = b.post("/api/login/passkey/options", json!({})).await;
        if status.is_success() {
            self.sign_in(b).await.0.as_u16()
        } else {
            status.as_u16()
        }
    }

    /// Signs in with this passkey; returns status and answer.
    pub async fn sign_in(&mut self, b: &Browser) -> (reqwest::StatusCode, Value) {
        let start = b.ok("/api/login/passkey/options", json!({})).await;
        let credential = self.answer(&start["options"], &b.origin);
        b.post(
            "/api/login/passkey",
            json!({"flow": start["flow"], "credential": credential}),
        )
        .await
    }
}
