//! Counts what is sent out per month, so the operator notices early when it grows.

use bytes::Bytes;
use http_body::{Body, Frame, SizeHint};
use sqlx::MySqlPool;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::task::{Context, Poll};
use std::time::Duration;

#[derive(Default)]
pub struct Traffic {
    pub map: AtomicU64,
    pub other: AtomicU64,
}

pub struct Counted {
    inner: axum::body::Body,
    traffic: Arc<Traffic>,
    map: bool,
}

impl Counted {
    pub fn body(inner: axum::body::Body, traffic: Arc<Traffic>, map: bool) -> axum::body::Body {
        axum::body::Body::new(Self {
            inner,
            traffic,
            map,
        })
    }
}

impl Body for Counted {
    type Data = Bytes;
    type Error = axum::Error;

    fn poll_frame(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Bytes>, axum::Error>>> {
        let polled = Pin::new(&mut self.inner).poll_frame(cx);
        if let Poll::Ready(Some(Ok(frame))) = &polled
            && let Some(data) = frame.data_ref()
        {
            let counter = if self.map {
                &self.traffic.map
            } else {
                &self.traffic.other
            };
            counter.fetch_add(data.len() as u64, Ordering::Relaxed);
        }
        polled
    }

    fn is_end_stream(&self) -> bool {
        self.inner.is_end_stream()
    }

    fn size_hint(&self) -> SizeHint {
        self.inner.size_hint()
    }
}

/// Adds what was counted since the last time to the current month.
pub async fn save(db: &MySqlPool, traffic: &Traffic) {
    for (kind, counter) in [("map", &traffic.map), ("other", &traffic.other)] {
        let bytes = counter.swap(0, Ordering::Relaxed);
        if bytes == 0 {
            continue;
        }
        let saved = sqlx::query(
            "INSERT INTO traffic (month, kind, bytes) VALUES (DATE_FORMAT(UTC_TIMESTAMP(), '%Y-%m'), ?, ?) \
             ON DUPLICATE KEY UPDATE bytes = bytes + VALUES(bytes)",
        )
        .bind(kind)
        .bind(bytes)
        .execute(db)
        .await;
        if let Err(e) = saved {
            tracing::warn!("traffic not saved: {e}");
            counter.fetch_add(bytes, Ordering::Relaxed);
        }
    }
}

pub async fn save_regularly(db: MySqlPool, traffic: Arc<Traffic>) {
    loop {
        tokio::time::sleep(Duration::from_secs(60)).await;
        save(&db, &traffic).await;
    }
}
