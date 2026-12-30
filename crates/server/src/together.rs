//! Planning one route together. Its owner hands a link to people with an account; they may then change the route,
//! never file, rename it in the list, delete it or pass it on. Every device asks every few seconds what is new.

use crate::brake;
use crate::crypto::digest;
use crate::error::{Error, Result, invalid};
use crate::routes;
use crate::sessions::SignedIn;
use crate::web::{App, Caller, Input};
use axum::extract::{Path, State};
use axum::routing::post;
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{Value, json};

const MAX_EDITORS: i64 = 10;
const JOINS_PER_HOUR: i64 = 30;
/// Longer than this without a sign of life, and somebody is not there any more.
const HERE_SECONDS: u32 = 15;

fn token(app: &App, route: u64, generation: u32) -> String {
    app.config
        .key
        .digest("share-link", &format!("{route}:{generation}"))
}

/// The link of this route; the same one as long as it is not ended.
async fn share(
    State(app): State<App>,
    caller: Caller,
    me: SignedIn,
    Path(id): Path<u64>,
) -> Result<Json<Value>> {
    let mut tx = app.db.begin().await?;
    let (generation, is_shared): (u32, bool) = sqlx::query_as(
        "SELECT share_generation, share_hash IS NOT NULL FROM routes WHERE id = ? AND user_id = ? FOR UPDATE",
    )
    .bind(id)
    .bind(me.user.id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(Error::NotFound)?;
    let generation = if is_shared {
        generation
    } else {
        generation + 1
    };
    let token = token(&app, id, generation);
    sqlx::query("UPDATE routes SET share_generation = ?, share_hash = ? WHERE id = ?")
        .bind(generation)
        .bind(digest(&token))
        .bind(id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(Json(
        json!({"link": format!("{}/together#{token}", caller.site.origin)}),
    ))
}

/// Ends the link, and everybody who came through it is out at once.
async fn unshare(State(app): State<App>, me: SignedIn, Path(id): Path<u64>) -> Result<Json<Value>> {
    let mut tx = app.db.begin().await?;
    sqlx::query_scalar::<_, u64>("SELECT id FROM routes WHERE id = ? AND user_id = ? FOR UPDATE")
        .bind(id)
        .bind(me.user.id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(Error::NotFound)?;
    for sql in [
        "UPDATE routes SET share_hash = NULL WHERE id = ?",
        "DELETE FROM route_editors WHERE route_id = ?",
        "DELETE FROM route_presence WHERE route_id = ?",
    ] {
        sqlx::query(sql).bind(id).execute(&mut *tx).await?;
    }
    tx.commit().await?;
    Ok(Json(json!({"done": true})))
}

#[derive(Deserialize)]
struct Link {
    token: String,
}

async fn join(
    State(app): State<App>,
    me: SignedIn,
    Input(link): Input<Link>,
) -> Result<Json<Value>> {
    brake::count(
        &app.db,
        &format!("together {}", me.user.id),
        JOINS_PER_HOUR,
        60,
    )
    .await?;
    let mut tx = app.db.begin().await?;
    let (route, owner): (u64, u64) = sqlx::query_as(
        "SELECT r.id, r.user_id FROM routes r JOIN users u ON u.id = r.user_id AND NOT u.is_blocked \
         WHERE r.share_hash = ? FOR UPDATE",
    )
    .bind(digest(&link.token))
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(Error::NotFound)?;
    if owner != me.user.id {
        let others: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM route_editors WHERE route_id = ? AND user_id <> ?",
        )
        .bind(route)
        .bind(me.user.id)
        .fetch_one(&mut *tx)
        .await?;
        if others >= MAX_EDITORS {
            return invalid("An dieser Route planen schon sehr viele mit.");
        }
        sqlx::query("INSERT IGNORE INTO route_editors (route_id, user_id) VALUES (?, ?)")
            .bind(route)
            .bind(me.user.id)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(Json(json!({"id": route})))
}

#[derive(Deserialize)]
struct Which {
    id: u64,
}

async fn leave(
    State(app): State<App>,
    me: SignedIn,
    Input(which): Input<Which>,
) -> Result<Json<Value>> {
    let gone = sqlx::query("DELETE FROM route_editors WHERE route_id = ? AND user_id = ?")
        .bind(which.id)
        .bind(me.user.id)
        .execute(&app.db)
        .await?;
    if gone.rows_affected() != 1 {
        return Err(Error::NotFound);
    }
    sqlx::query("DELETE FROM route_presence WHERE route_id = ? AND user_id = ?")
        .bind(which.id)
        .bind(me.user.id)
        .execute(&app.db)
        .await?;
    Ok(Json(json!({"done": true})))
}

#[derive(Deserialize)]
struct Poll {
    /// The state this device has.
    since: u32,
    /// Where it changed something last.
    #[serde(default)]
    at: Option<(f64, f64)>,
}

/// What is new since `since`, and who else has the route open.
async fn live(
    State(app): State<App>,
    me: SignedIn,
    Path(id): Path<u64>,
    Input(poll): Input<Poll>,
) -> Result<Json<Value>> {
    let version = routes::version_of(&app.db, me.user.id, id).await?;
    let at = poll
        .at
        .filter(|(lon, lat)| lon.abs() <= 180.0 && lat.abs() <= 90.0);
    sqlx::query(
        "INSERT INTO route_presence (route_id, user_id, seen_at, lon, lat) VALUES (?, ?, UTC_TIMESTAMP(3), ?, ?) \
         ON DUPLICATE KEY UPDATE seen_at = UTC_TIMESTAMP(3), lon = COALESCE(VALUES(lon), lon), lat = COALESCE(VALUES(lat), lat)",
    )
    .bind(id)
    .bind(me.user.id)
    .bind(at.map(|p| p.0))
    .bind(at.map(|p| p.1))
    .execute(&app.db)
    .await?;
    // Only who may still get to the route counts.
    let others: Vec<(String, Option<f64>, Option<f64>)> = sqlx::query_as(
        "SELECT u.name, p.lon, p.lat FROM route_presence p JOIN users u ON u.id = p.user_id AND NOT u.is_blocked \
         JOIN routes r ON r.id = p.route_id \
         WHERE p.route_id = ? AND p.user_id <> ? AND p.seen_at > UTC_TIMESTAMP(3) - INTERVAL ? SECOND \
         AND (r.user_id = p.user_id OR EXISTS (SELECT 1 FROM route_editors e WHERE e.route_id = r.id AND e.user_id = p.user_id)) \
         ORDER BY u.name, p.user_id",
    )
    .bind(id)
    .bind(me.user.id)
    .bind(HERE_SECONDS)
    .fetch_all(&app.db)
    .await?;
    let others: Vec<Value> = others
        .into_iter()
        .map(|(name, lon, lat)| json!({"name": name, "at": lon.zip(lat).map(|(lon, lat)| [lon, lat])}))
        .collect();
    let route = if version > poll.since {
        Some(routes::full(&app.db, me.user.id, id).await?)
    } else {
        None
    };
    Ok(Json(
        json!({"version": version, "others": others, "route": route}),
    ))
}

pub fn routes() -> Router<App> {
    Router::new()
        .route("/routes/{id}/share", post(share).delete(unshare))
        .route("/routes/{id}/live", post(live))
        .route("/together/join", post(join))
        .route("/together/leave", post(leave))
}
