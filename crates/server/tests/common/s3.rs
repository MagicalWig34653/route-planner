//! A bucket of its own at an S3 service: TEST_S3_ENDPOINT, by default http://127.0.0.1:33318 with test/test-secret
//! (docker run -p 127.0.0.1:33318:7070 --tmpfs /tmp -e ROOT_ACCESS_KEY=test -e ROOT_SECRET_KEY=test-secret
//! -e VGW_BACKEND=posix -e VGW_BACKEND_ARG=/tmp ghcr.io/versity/versitygw).

use super::random;
use futures::TryStreamExt;
use hmac::{Hmac, KeyInit, Mac};
use object_store::aws::{AmazonS3, AmazonS3Builder};
use object_store::{ObjectStore, ObjectStoreExt, path::Path};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

pub const ACCESS_KEY: &str = "test";
pub const SECRET: &str = "test-secret";
pub const REGION: &str = "us-east-1";

pub fn endpoint() -> String {
    std::env::var("TEST_S3_ENDPOINT").unwrap_or_else(|_| "http://127.0.0.1:33318".into())
}

pub struct Bucket {
    pub name: String,
    pub store: AmazonS3,
}

fn mac(key: &[u8], text: &str) -> Vec<u8> {
    let mut m = <Hmac<Sha256> as KeyInit>::new_from_slice(key).unwrap();
    m.update(text.as_bytes());
    m.finalize().into_bytes().to_vec()
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02x}")).collect()
}

/// Creating a bucket is not part of `object_store`, so this one request is signed by hand (AWS Signature 4).
async fn create(name: &str) {
    let host = endpoint().replace("http://", "");
    let now = jiff::Timestamp::now();
    let (day, time) = (
        now.strftime("%Y%m%d").to_string(),
        now.strftime("%Y%m%dT%H%M%SZ").to_string(),
    );
    let empty = hex(&Sha256::digest(b""));
    let request = format!(
        "PUT\n/{name}\n\nhost:{host}\nx-amz-content-sha256:{empty}\nx-amz-date:{time}\n\nhost;x-amz-content-sha256;x-amz-date\n{empty}"
    );
    let scope = format!("{day}/{REGION}/s3/aws4_request");
    let text = format!(
        "AWS4-HMAC-SHA256\n{time}\n{scope}\n{}",
        hex(&Sha256::digest(request))
    );
    let mut key = format!("AWS4{SECRET}").into_bytes();
    for part in [day.as_str(), REGION, "s3", "aws4_request"] {
        key = mac(&key, part);
    }
    let signature = hex(&mac(&key, &text));
    let r = reqwest::Client::new()
        .put(format!("{}/{name}", endpoint()))
        .header("x-amz-content-sha256", empty)
        .header("x-amz-date", time)
        .header(
            "authorization",
            format!("AWS4-HMAC-SHA256 Credential={ACCESS_KEY}/{scope}, SignedHeaders=host;x-amz-content-sha256;x-amz-date, Signature={signature}"),
        )
        .send()
        .await
        .expect("tests need an S3 service, see tests/common/s3.rs");
    assert!(r.status().is_success(), "{}", r.text().await.unwrap());
}

impl Bucket {
    pub async fn new() -> Self {
        let name = format!("rp-test-{}", random());
        create(&name).await;
        let store = AmazonS3Builder::new()
            .with_endpoint(endpoint())
            .with_allow_http(true)
            .with_region(REGION)
            .with_bucket_name(&name)
            .with_access_key_id(ACCESS_KEY)
            .with_secret_access_key(SECRET)
            .build()
            .unwrap();
        Self { name, store }
    }

    pub fn settings(&self) -> Value {
        json!({"endpoint": endpoint(), "region": REGION, "bucket": self.name, "access_key": ACCESS_KEY, "secret_key": SECRET})
    }

    pub async fn names(&self) -> Vec<String> {
        let mut all: Vec<String> = self
            .store
            .list(None)
            .map_ok(|o| o.location.to_string())
            .try_collect()
            .await
            .unwrap();
        all.sort();
        all
    }

    pub async fn put(&self, name: &str, content: Vec<u8>) {
        self.store
            .put(&Path::from(name), content.into())
            .await
            .unwrap();
    }
}
