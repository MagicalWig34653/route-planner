//! Forgets what is no longer needed, once an hour. Several replicas doing so at once is harmless.

use sqlx::MySqlPool;
use std::time::Duration;

const OLD: &[&str] = &[
    "DELETE FROM flows WHERE expires_at < UTC_TIMESTAMP()",
    "DELETE FROM shared_links WHERE expires_at < UTC_TIMESTAMP()",
    "DELETE FROM attempts WHERE attempted_at < UTC_TIMESTAMP() - INTERVAL 1 DAY",
    "DELETE FROM invitations WHERE expires_at < UTC_TIMESTAMP() OR used_at IS NOT NULL",
    "DELETE FROM sessions WHERE last_seen_at < UTC_TIMESTAMP() - INTERVAL 400 DAY",
];

pub async fn run(db: &MySqlPool) {
    for sql in OLD {
        if let Err(e) = sqlx::query(*sql).execute(db).await {
            tracing::warn!("cleaning up: {e}");
        }
    }
}

pub async fn regularly(db: MySqlPool) {
    loop {
        run(&db).await;
        tokio::time::sleep(Duration::from_secs(3600)).await;
    }
}
