//! Forgets what is no longer needed, once an hour. Several replicas doing so at once is harmless.

use sqlx::MySqlPool;
use std::time::Duration;

const OLD: &[&str] = &[
    // Keep in step with rides::DAYS_AFTER.
    "DELETE FROM rides WHERE starts_at < UTC_TIMESTAMP() - INTERVAL 14 DAY",
    "DELETE FROM route_presence WHERE seen_at < UTC_TIMESTAMP() - INTERVAL 1 DAY",
    "DELETE FROM loop_proposals WHERE made_at < UTC_TIMESTAMP() - INTERVAL 1 DAY",
    "DELETE FROM ai_wishes WHERE asked_at < UTC_TIMESTAMP() - INTERVAL 13 MONTH",
    "DELETE FROM flows WHERE expires_at < UTC_TIMESTAMP()",
    "DELETE FROM shared_links WHERE expires_at < UTC_TIMESTAMP()",
    "DELETE FROM attempts WHERE attempted_at < UTC_TIMESTAMP() - INTERVAL 1 DAY",
    "DELETE FROM invitations WHERE expires_at < UTC_TIMESTAMP() OR used_at IS NOT NULL",
    "DELETE FROM oauth_codes WHERE expires_at < UTC_TIMESTAMP()",
    "DELETE FROM connections WHERE refresh_expires_at < UTC_TIMESTAMP()",
    // Nobody agreed to these.
    "DELETE FROM oauth_clients WHERE created_at < UTC_TIMESTAMP() - INTERVAL 1 DAY \
     AND NOT EXISTS (SELECT 1 FROM connections c WHERE c.client_id = oauth_clients.id) \
     AND NOT EXISTS (SELECT 1 FROM oauth_codes c WHERE c.client_id = oauth_clients.id)",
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
