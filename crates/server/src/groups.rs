//! Groups with leaders, and three ways in: at once, when a leader agreed, or only through an invitation link. Whoever
//! is not in a group learns its name, description and size, nothing else. The app and assistants use these same
//! requests; what a person may do here does not depend on being an admin of the server.

use crate::brake;
use crate::crypto::digest;
use crate::drawing::is_unseen;
use crate::error::{Error, Result, invalid};
use crate::sessions::SignedIn;
use crate::web::{App, Caller, Input};
use axum::extract::{Path, State};
use axum::routing::{get, patch, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::{MySqlConnection, MySqlPool};

const MAX_GROUPS_PER_PERSON: i64 = 20;
const MAX_MEMBERS: i64 = 500;
const MAX_REQUESTS: i64 = 200;
const MAX_FOLDERS: i64 = 100;
const MAX_LISTED: i64 = 500;
const JOINS_PER_HOUR: i64 = 30;

pub fn routes() -> Router<App> {
    Router::new()
        .route("/groups", get(show_all).post(add))
        .route("/groups/{id}", get(show).patch(change).delete(remove))
        .route("/groups/{id}/join", post(join))
        .route("/groups/{id}/leave", post(leave))
        .route("/groups/{id}/requests/{user}", post(answer))
        .route(
            "/groups/{id}/members/{user}",
            patch(set_role).delete(remove_member),
        )
        .route("/groups/{id}/link", post(link).delete(end_link))
        .route("/groups/{id}/folders", post(add_folder))
        .route(
            "/groups/{id}/folders/{folder}",
            patch(rename_folder).delete(remove_folder),
        )
        .route("/group-link/open", post(open_link))
        .route("/group-link/join", post(join_by_link))
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    Leader,
    Member,
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Joining {
    Open,
    Request,
    Invite,
}

impl Joining {
    fn name(self) -> &'static str {
        match self {
            Joining::Open => "open",
            Joining::Request => "request",
            Joining::Invite => "invite",
        }
    }
}

fn done() -> Json<Value> {
    Json(json!({"done": true}))
}

/// Text that other people read: trimmed, nothing invisible, not too long. Line breaks only where `lines` says so.
pub(crate) fn words(
    field: &'static str,
    text: &str,
    max: usize,
    lines: bool,
    message: &'static str,
) -> Result<String> {
    let text = if lines {
        text.replace("\r\n", "\n").trim().to_owned()
    } else {
        text.split_whitespace().collect::<Vec<_>>().join(" ")
    };
    let is_bad = |c: char| is_unseen(c) && !(lines && c == '\n');
    if text.chars().count() > max || text.chars().any(is_bad) {
        return Err(Error::Field(field, message.into()));
    }
    Ok(text)
}

fn required(field: &'static str, text: String, message: &'static str) -> Result<String> {
    if text.is_empty() {
        return Err(Error::Field(field, message.into()));
    }
    Ok(text)
}

fn group_name(text: &str) -> Result<String> {
    const MESSAGE: &str = "Gib der Gruppe einen Namen mit höchstens 60 Zeichen.";
    required("name", words("name", text, 60, false, MESSAGE)?, MESSAGE)
}

fn description(text: &str) -> Result<String> {
    words(
        "description",
        text,
        500,
        true,
        "Die Beschreibung darf höchstens 500 Zeichen lang sein.",
    )
}

/// The person's place in a group; somebody who only asked has none yet.
pub(crate) async fn role_of(
    db: &mut MySqlConnection,
    group: u64,
    user_id: u64,
) -> Result<Option<Role>> {
    let role: Option<String> =
        sqlx::query_scalar("SELECT role FROM group_members WHERE group_id = ? AND user_id = ?")
            .bind(group)
            .bind(user_id)
            .fetch_optional(db)
            .await?;
    Ok(match role.as_deref() {
        Some("leader") => Some(Role::Leader),
        Some("member") => Some(Role::Member),
        _ => None,
    })
}

/// One change to a group after the other, so that nobody slips past the last leader or a limit.
pub(crate) async fn lock(db: &mut MySqlConnection, group: u64) -> Result<()> {
    sqlx::query_scalar::<_, u64>("SELECT id FROM rider_groups WHERE id = ? FOR UPDATE")
        .bind(group)
        .fetch_optional(db)
        .await?
        .map(|_| ())
        .ok_or(Error::NotFound)
}

/// Locks the group for somebody who leads it. A member is told no; to anybody else there is nothing to lead.
async fn lead(db: &mut MySqlConnection, group: u64, user_id: u64) -> Result<()> {
    lock(db, group).await?;
    match role_of(db, group, user_id).await? {
        Some(Role::Leader) => Ok(()),
        Some(Role::Member) => Err(Error::Forbidden(
            "Das kann nur, wer für die Gruppe verantwortlich ist.",
        )),
        None => Err(Error::NotFound),
    }
}

async fn others_lead(db: &mut MySqlConnection, group: u64, user_id: u64) -> Result<bool> {
    let others: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM group_members m JOIN users u ON u.id = m.user_id AND NOT u.is_blocked \
         WHERE m.group_id = ? AND m.role = 'leader' AND m.user_id <> ?",
    )
    .bind(group)
    .bind(user_id)
    .fetch_one(db)
    .await?;
    Ok(others > 0)
}

/// A group whose only leader is blocked takes nobody: there would be nobody to look after them.
async fn has_leader(db: &mut MySqlConnection, group: u64) -> Result<()> {
    // Nobody has the number 0.
    if !others_lead(db, group, 0).await? {
        return invalid("Diese Gruppe hat gerade niemanden, der verantwortlich ist.");
    }
    Ok(())
}

async fn keep_a_leader(db: &mut MySqlConnection, group: u64, user_id: u64) -> Result<()> {
    if role_of(db, group, user_id).await? == Some(Role::Leader)
        && !others_lead(db, group, user_id).await?
    {
        return invalid(
            "Gib zuerst jemand anderem die Verantwortung, oder lösche die Gruppe. Ohne verantwortliche Person geht es nicht.",
        );
    }
    Ok(())
}

/// Out of the group, and with it what was proposed and not yet approved. Approved tours belong to the group.
async fn take_out(db: &mut MySqlConnection, group: u64, user_id: u64) -> Result<()> {
    for sql in [
        "DELETE FROM group_tours WHERE group_id = ? AND user_id = ? AND state <> 'approved'",
        "DELETE FROM group_members WHERE group_id = ? AND user_id = ?",
    ] {
        sqlx::query(sql)
            .bind(group)
            .bind(user_id)
            .execute(&mut *db)
            .await?;
    }
    Ok(())
}

/// What becomes of the groups somebody leads alone when they are gone or blocked: the member who has been there
/// longest takes over. With `is_leaving` themselves, nothing is handed on behind their back: they are asked to do it.
/// A group nobody else is in goes with a deleted account.
pub async fn hand_on(
    db: &mut MySqlConnection,
    user_id: u64,
    is_leaving: bool,
    is_deleted: bool,
) -> Result<()> {
    let led: Vec<(u64, String)> = sqlx::query_as(
        "SELECT g.id, g.name FROM rider_groups g JOIN group_members m ON m.group_id = g.id \
         WHERE m.user_id = ? AND m.role = 'leader' ORDER BY g.id FOR UPDATE",
    )
    .bind(user_id)
    .fetch_all(&mut *db)
    .await?;
    for (group, name) in led {
        if others_lead(db, group, user_id).await? {
            continue;
        }
        let next: Option<u64> = sqlx::query_scalar(
            "SELECT m.user_id FROM group_members m JOIN users u ON u.id = m.user_id AND NOT u.is_blocked \
             WHERE m.group_id = ? AND m.role = 'member' AND m.user_id <> ? ORDER BY m.created_at, m.user_id LIMIT 1",
        )
        .bind(group)
        .bind(user_id)
        .fetch_optional(&mut *db)
        .await?;
        match next {
            Some(_) if is_leaving => {
                return invalid(format!(
                    "In der Gruppe „{name}“ bist nur du verantwortlich. Gib dort zuerst jemand anderem die Verantwortung, oder lösche die Gruppe."
                ));
            }
            Some(next) => {
                sqlx::query(
                    "UPDATE group_members SET role = 'leader' WHERE group_id = ? AND user_id = ?",
                )
                .bind(group)
                .bind(next)
                .execute(&mut *db)
                .await?;
            }
            None if is_deleted => {
                // Not while somebody else is still in it, blocked or not.
                sqlx::query(
                    "DELETE FROM rider_groups WHERE id = ? AND NOT EXISTS (SELECT 1 FROM group_members m \
                     WHERE m.group_id = rider_groups.id AND m.user_id <> ? AND m.role <> 'requested')",
                )
                .bind(group)
                .bind(user_id)
                .execute(&mut *db)
                .await?;
            }
            None => {}
        }
    }
    Ok(())
}

/// The names of the groups a person is in, for their export.
pub async fn names_of(db: &MySqlPool, user_id: u64) -> Result<Vec<String>> {
    Ok(sqlx::query_scalar(
        "SELECT g.name FROM rider_groups g JOIN group_members m ON m.group_id = g.id \
         WHERE m.user_id = ? AND m.role <> 'requested' ORDER BY g.name, g.id",
    )
    .bind(user_id)
    .fetch_all(db)
    .await?)
}

/// What everybody with an account may know of a group.
#[derive(Serialize, sqlx::FromRow)]
struct Public {
    id: u64,
    name: String,
    description: String,
    join: String,
    members: i64,
}

const PUBLIC: &str = "g.id, g.name, g.description, g.joining AS `join`, \
    (SELECT COUNT(*) FROM group_members c JOIN users cu ON cu.id = c.user_id AND NOT cu.is_blocked \
     WHERE c.group_id = g.id AND c.role <> 'requested') AS members";

async fn public(db: &mut MySqlConnection, group: u64) -> Result<Public> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {PUBLIC} FROM rider_groups g WHERE g.id = ?"
    )))
    .bind(group)
    .fetch_optional(db)
    .await?
    .ok_or(Error::NotFound)
}

async fn list(db: &MySqlPool, user_id: u64) -> Result<Value> {
    let mine: Vec<(u64, String)> = sqlx::query_as(
        "SELECT group_id, role FROM group_members WHERE user_id = ? AND role <> 'requested'",
    )
    .bind(user_id)
    .fetch_all(db)
    .await?;
    let requested: Vec<u64> = sqlx::query_scalar(
        "SELECT group_id FROM group_members WHERE user_id = ? AND role = 'requested'",
    )
    .bind(user_id)
    .fetch_all(db)
    .await?;
    // Own groups all, others up to a limit.
    let groups: Vec<Public> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {PUBLIC} FROM rider_groups g WHERE g.joining <> 'invite' OR EXISTS (SELECT 1 FROM group_members m \
         WHERE m.group_id = g.id AND m.user_id = ?) ORDER BY EXISTS (SELECT 1 FROM group_members m WHERE m.group_id = g.id \
         AND m.user_id = ?) DESC, g.name, g.id LIMIT ?"
    )))
    .bind(user_id)
    .bind(user_id)
    .bind(MAX_LISTED)
    .fetch_all(db)
    .await?;
    // What waits for an answer, in the groups this person leads.
    let waiting: Vec<(u64, i64)> = sqlx::query_as(
        "SELECT m.group_id, CAST( \
           (SELECT COUNT(*) FROM group_tours t JOIN users u ON u.id = t.user_id AND NOT u.is_blocked \
            WHERE t.group_id = m.group_id AND t.state = 'proposed') + \
           (SELECT COUNT(*) FROM group_members r JOIN users u ON u.id = r.user_id AND NOT u.is_blocked \
            WHERE r.group_id = m.group_id AND r.role = 'requested') AS SIGNED) \
         FROM group_members m WHERE m.user_id = ? AND m.role = 'leader'",
    )
    .bind(user_id)
    .fetch_all(db)
    .await?;
    let (mut own, mut others) = (Vec::new(), Vec::new());
    for group in groups {
        let id = group.id;
        let mut value = serde_json::to_value(group)?;
        match mine.iter().find(|(g, _)| *g == id) {
            Some((_, role)) => {
                value["role"] = json!(role);
                value["waiting"] = json!(waiting.iter().find(|(g, _)| *g == id).map_or(0, |w| w.1));
                own.push(value);
            }
            None => {
                value["requested"] = json!(requested.contains(&id));
                others.push(value);
            }
        }
    }
    Ok(json!({"mine": own, "others": others}))
}

/// Somebody outside, or who only asked.
async fn outside(db: &mut MySqlConnection, group: u64, user_id: u64) -> Result<Value> {
    let requested: Option<u64> = sqlx::query_scalar(
        "SELECT group_id FROM group_members WHERE group_id = ? AND user_id = ? AND role = 'requested'",
    )
    .bind(group)
    .bind(user_id)
    .fetch_optional(&mut *db)
    .await?;
    let mut value = serde_json::to_value(public(db, group).await?)?;
    value["role"] = Value::Null;
    value["requested"] = json!(requested.is_some());
    Ok(value)
}

async fn view(db: &MySqlPool, user_id: u64, group: u64) -> Result<Value> {
    let mut connection = db.acquire().await?;
    let Some(role) = role_of(&mut connection, group, user_id).await? else {
        let value = outside(&mut connection, group, user_id).await?;
        // An invite group is not found: only who already asked still knows of it.
        if value["join"] == "invite" && value["requested"] == false {
            return Err(Error::NotFound);
        }
        return Ok(value);
    };
    let mut value = serde_json::to_value(public(&mut connection, group).await?)?;
    value["role"] = serde_json::to_value(role)?;
    let people: Vec<(u64, String, String)> = sqlx::query_as(
        "SELECT u.id, u.name, m.role FROM group_members m JOIN users u ON u.id = m.user_id AND NOT u.is_blocked \
         WHERE m.group_id = ? ORDER BY m.role <> 'leader', IF(m.role = 'requested', m.created_at, NULL), u.name, u.id",
    )
    .bind(group)
    .fetch_all(&mut *connection)
    .await?;
    value["people"] = people
        .iter()
        .filter(|p| p.2 != "requested")
        .map(|(id, name, role)| json!({"id": id, "name": name, "role": role, "is_you": *id == user_id}))
        .collect();
    if role == Role::Leader {
        value["requests"] = people
            .iter()
            .filter(|p| p.2 == "requested")
            .map(|(id, name, _)| json!({"id": id, "name": name}))
            .collect();
        let linked: bool =
            sqlx::query_scalar("SELECT link_hash IS NOT NULL FROM rider_groups WHERE id = ?")
                .bind(group)
                .fetch_one(&mut *connection)
                .await?;
        value["has_link"] = json!(linked);
    }
    let folders: Vec<(u64, String)> =
        sqlx::query_as("SELECT id, name FROM group_folders WHERE group_id = ? ORDER BY name")
            .bind(group)
            .fetch_all(&mut *connection)
            .await?;
    value["folders"] = folders
        .into_iter()
        .map(|(id, name)| json!({"id": id, "name": name}))
        .collect();
    value["tours"] =
        serde_json::to_value(crate::tours::of_group(&mut connection, group, user_id, role).await?)?;
    Ok(value)
}

// ---- requests of the app ----

async fn show_all(State(app): State<App>, me: SignedIn) -> Result<Json<Value>> {
    Ok(Json(list(&app.db, me.user.id).await?))
}

async fn show(State(app): State<App>, me: SignedIn, Path(id): Path<u64>) -> Result<Json<Value>> {
    Ok(Json(view(&app.db, me.user.id, id).await?))
}

#[derive(Deserialize)]
struct New {
    name: String,
    #[serde(default)]
    description: String,
    join: Joining,
}

async fn add(State(app): State<App>, me: SignedIn, Input(new): Input<New>) -> Result<Json<Value>> {
    let (name, description) = (group_name(&new.name)?, description(&new.description)?);
    let mut tx = app.db.begin().await?;
    sqlx::query("SELECT id FROM users WHERE id = ? FOR UPDATE")
        .bind(me.user.id)
        .execute(&mut *tx)
        .await?;
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM rider_groups WHERE created_by = ?")
        .bind(me.user.id)
        .fetch_one(&mut *tx)
        .await?;
    if count >= MAX_GROUPS_PER_PERSON {
        return invalid("Mehr Gruppen kannst du nicht anlegen. Lösche zuerst eine.");
    }
    let id = sqlx::query(
        "INSERT INTO rider_groups (name, description, joining, created_by, created_at) VALUES (?, ?, ?, ?, UTC_TIMESTAMP())",
    )
    .bind(name)
    .bind(description)
    .bind(new.join.name())
    .bind(me.user.id)
    .execute(&mut *tx)
    .await?
    .last_insert_id();
    put(&mut tx, id, me.user.id, "leader").await?;
    tx.commit().await?;
    Ok(Json(json!({"id": id})))
}

/// Gives somebody this place in the group, whatever they had before.
async fn put(db: &mut MySqlConnection, group: u64, user_id: u64, role: &str) -> Result<()> {
    sqlx::query(
        "INSERT INTO group_members (group_id, user_id, role, created_at) VALUES (?, ?, ?, UTC_TIMESTAMP(3)) \
         ON DUPLICATE KEY UPDATE role = VALUES(role), created_at = VALUES(created_at)",
    )
    .bind(group)
    .bind(user_id)
    .bind(role)
    .execute(db)
    .await?;
    Ok(())
}

#[derive(Deserialize)]
struct Changes {
    name: Option<String>,
    description: Option<String>,
    join: Option<Joining>,
}

async fn change(
    State(app): State<App>,
    me: SignedIn,
    Path(id): Path<u64>,
    Input(changes): Input<Changes>,
) -> Result<Json<Value>> {
    let name = changes.name.as_deref().map(group_name).transpose()?;
    let text = changes
        .description
        .as_deref()
        .map(description)
        .transpose()?;
    let mut tx = app.db.begin().await?;
    lead(&mut tx, id, me.user.id).await?;
    sqlx::query(
        "UPDATE rider_groups SET name = COALESCE(?, name), description = COALESCE(?, description), \
         joining = COALESCE(?, joining) WHERE id = ?",
    )
    .bind(name)
    .bind(text)
    .bind(changes.join.map(Joining::name))
    .bind(id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(done())
}

async fn remove(State(app): State<App>, me: SignedIn, Path(id): Path<u64>) -> Result<Json<Value>> {
    let mut tx = app.db.begin().await?;
    lead(&mut tx, id, me.user.id).await?;
    sqlx::query("DELETE FROM rider_groups WHERE id = ?")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(done())
}

async fn room_for_one_more(db: &mut MySqlConnection, group: u64) -> Result<()> {
    let members: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM group_members WHERE group_id = ? AND role <> 'requested'",
    )
    .bind(group)
    .fetch_one(db)
    .await?;
    if members >= MAX_MEMBERS {
        return invalid("Diese Gruppe ist voll.");
    }
    Ok(())
}

async fn count_join(app: &App, user_id: u64) -> Result<()> {
    brake::count(&app.db, &format!("group {user_id}"), JOINS_PER_HOUR, 60).await
}

async fn join(State(app): State<App>, me: SignedIn, Path(id): Path<u64>) -> Result<Json<Value>> {
    count_join(&app, me.user.id).await?;
    let mut tx = app.db.begin().await?;
    lock(&mut tx, id).await?;
    let state = if role_of(&mut tx, id, me.user.id).await?.is_some() {
        "member"
    } else {
        // Without its link an invite group is not there.
        if public(&mut tx, id).await?.join == "invite" {
            return Err(Error::NotFound);
        }
        has_leader(&mut tx, id).await?;
        match public(&mut tx, id).await?.join.as_str() {
            "open" => {
                room_for_one_more(&mut tx, id).await?;
                put(&mut tx, id, me.user.id, "member").await?;
                "member"
            }
            "request" => {
                let requests: i64 = sqlx::query_scalar(
                    "SELECT COUNT(*) FROM group_members WHERE group_id = ? AND role = 'requested' AND user_id <> ?",
                )
                .bind(id)
                .bind(me.user.id)
                .fetch_one(&mut *tx)
                .await?;
                if requests >= MAX_REQUESTS {
                    return invalid("Bei dieser Gruppe warten schon sehr viele Anfragen.");
                }
                put(&mut tx, id, me.user.id, "requested").await?;
                "requested"
            }
            _ => return Err(Error::NotFound),
        }
    };
    tx.commit().await?;
    Ok(Json(json!({"state": state})))
}

/// Also takes back a request.
async fn leave(State(app): State<App>, me: SignedIn, Path(id): Path<u64>) -> Result<Json<Value>> {
    let mut tx = app.db.begin().await?;
    lock(&mut tx, id).await?;
    // Whoever has neither a place nor a request here learns nothing, not even that there is a group.
    sqlx::query_scalar::<_, u64>(
        "SELECT user_id FROM group_members WHERE group_id = ? AND user_id = ?",
    )
    .bind(id)
    .bind(me.user.id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(Error::NotFound)?;
    keep_a_leader(&mut tx, id, me.user.id).await?;
    take_out(&mut tx, id, me.user.id).await?;
    tx.commit().await?;
    Ok(done())
}

#[derive(Deserialize)]
struct Answer {
    accept: bool,
}

async fn answer(
    State(app): State<App>,
    me: SignedIn,
    Path((id, user)): Path<(u64, u64)>,
    Input(answer): Input<Answer>,
) -> Result<Json<Value>> {
    let mut tx = app.db.begin().await?;
    lead(&mut tx, id, me.user.id).await?;
    sqlx::query_scalar::<_, u64>(
        "SELECT user_id FROM group_members WHERE group_id = ? AND user_id = ? AND role = 'requested'",
    )
    .bind(id)
    .bind(user)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(Error::NotFound)?;
    if answer.accept {
        room_for_one_more(&mut tx, id).await?;
        put(&mut tx, id, user, "member").await?;
    } else {
        take_out(&mut tx, id, user).await?;
    }
    tx.commit().await?;
    Ok(done())
}

#[derive(Deserialize)]
struct NewRole {
    role: Role,
}

async fn set_role(
    State(app): State<App>,
    me: SignedIn,
    Path((id, user)): Path<(u64, u64)>,
    Input(new): Input<NewRole>,
) -> Result<Json<Value>> {
    let mut tx = app.db.begin().await?;
    lead(&mut tx, id, me.user.id).await?;
    if role_of(&mut tx, id, user).await?.is_none() {
        return Err(Error::NotFound);
    }
    if new.role == Role::Member {
        keep_a_leader(&mut tx, id, user).await?;
    }
    sqlx::query("UPDATE group_members SET role = ? WHERE group_id = ? AND user_id = ?")
        .bind(match new.role {
            Role::Leader => "leader",
            Role::Member => "member",
        })
        .bind(id)
        .bind(user)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(done())
}

async fn remove_member(
    State(app): State<App>,
    me: SignedIn,
    Path((id, user)): Path<(u64, u64)>,
) -> Result<Json<Value>> {
    let mut tx = app.db.begin().await?;
    lead(&mut tx, id, me.user.id).await?;
    if role_of(&mut tx, id, user).await?.is_none() {
        return Err(Error::NotFound);
    }
    keep_a_leader(&mut tx, id, user).await?;
    take_out(&mut tx, id, user).await?;
    tx.commit().await?;
    Ok(done())
}

fn token(app: &App, group: u64, generation: u32) -> String {
    app.config
        .key
        .digest("group-link", &format!("{group}:{generation}"))
}

/// The invitation link of a group; the same one as long as it is not ended.
async fn link(
    State(app): State<App>,
    caller: Caller,
    me: SignedIn,
    Path(id): Path<u64>,
) -> Result<Json<Value>> {
    let mut tx = app.db.begin().await?;
    lead(&mut tx, id, me.user.id).await?;
    let (generation, is_linked): (u32, bool) = sqlx::query_as(
        "SELECT link_generation, link_hash IS NOT NULL FROM rider_groups WHERE id = ?",
    )
    .bind(id)
    .fetch_one(&mut *tx)
    .await?;
    let generation = generation + u32::from(!is_linked);
    let token = token(&app, id, generation);
    sqlx::query("UPDATE rider_groups SET link_generation = ?, link_hash = ? WHERE id = ?")
        .bind(generation)
        .bind(digest(&token))
        .bind(id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(Json(
        json!({"link": format!("{}/group#join={token}", caller.site.origin)}),
    ))
}

/// The link stops working; who came through it stays.
async fn end_link(
    State(app): State<App>,
    me: SignedIn,
    Path(id): Path<u64>,
) -> Result<Json<Value>> {
    let mut tx = app.db.begin().await?;
    lead(&mut tx, id, me.user.id).await?;
    sqlx::query("UPDATE rider_groups SET link_hash = NULL WHERE id = ?")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(done())
}

#[derive(Deserialize)]
struct Link {
    token: String,
}

async fn linked(db: &mut MySqlConnection, token: &str) -> Result<u64> {
    sqlx::query_scalar("SELECT id FROM rider_groups WHERE link_hash = ? FOR UPDATE")
        .bind(digest(token))
        .fetch_optional(db)
        .await?
        .ok_or(Error::NotFound)
}

/// What the page behind a link shows before anybody joins.
async fn open_link(
    State(app): State<App>,
    me: SignedIn,
    Input(link): Input<Link>,
) -> Result<Json<Value>> {
    let mut tx = app.db.begin().await?;
    let id = linked(&mut tx, &link.token).await?;
    let role = role_of(&mut tx, id, me.user.id).await?;
    let mut value = outside(&mut tx, id, me.user.id).await?;
    value["role"] = serde_json::to_value(role)?;
    Ok(Json(value))
}

async fn join_by_link(
    State(app): State<App>,
    me: SignedIn,
    Input(link): Input<Link>,
) -> Result<Json<Value>> {
    count_join(&app, me.user.id).await?;
    let mut tx = app.db.begin().await?;
    let id = linked(&mut tx, &link.token).await?;
    if role_of(&mut tx, id, me.user.id).await?.is_none() {
        has_leader(&mut tx, id).await?;
        room_for_one_more(&mut tx, id).await?;
        put(&mut tx, id, me.user.id, "member").await?;
    }
    tx.commit().await?;
    Ok(Json(json!({"id": id})))
}

#[derive(Deserialize)]
struct FolderName {
    name: String,
}

fn folder_name(text: &str) -> Result<String> {
    const MESSAGE: &str = "Gib dem Ordner einen Namen mit höchstens 60 Zeichen.";
    required("name", words("name", text, 60, false, MESSAGE)?, MESSAGE)
}

fn folder_exists(e: sqlx::Error) -> Error {
    match e.as_database_error() {
        Some(d) if d.is_unique_violation() => Error::Field(
            "name",
            "Einen Ordner mit diesem Namen gibt es schon.".into(),
        ),
        _ => e.into(),
    }
}

async fn add_folder(
    State(app): State<App>,
    me: SignedIn,
    Path(id): Path<u64>,
    Input(f): Input<FolderName>,
) -> Result<Json<Value>> {
    let name = folder_name(&f.name)?;
    let mut tx = app.db.begin().await?;
    lead(&mut tx, id, me.user.id).await?;
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM group_folders WHERE group_id = ?")
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
    if count >= MAX_FOLDERS {
        return invalid("Mehr Ordner gehen nicht. Lösche zuerst einen.");
    }
    let folder = sqlx::query("INSERT INTO group_folders (group_id, name) VALUES (?, ?)")
        .bind(id)
        .bind(name)
        .execute(&mut *tx)
        .await
        .map_err(folder_exists)?
        .last_insert_id();
    tx.commit().await?;
    Ok(Json(json!({"id": folder})))
}

/// A folder of this group; anything else is not there.
pub(crate) async fn own_folder(db: &mut MySqlConnection, group: u64, folder: u64) -> Result<()> {
    sqlx::query_scalar::<_, u64>("SELECT id FROM group_folders WHERE id = ? AND group_id = ?")
        .bind(folder)
        .bind(group)
        .fetch_optional(db)
        .await?
        .map(|_| ())
        .ok_or(Error::NotFound)
}

async fn rename_folder(
    State(app): State<App>,
    me: SignedIn,
    Path((id, folder)): Path<(u64, u64)>,
    Input(f): Input<FolderName>,
) -> Result<Json<Value>> {
    let name = folder_name(&f.name)?;
    let mut tx = app.db.begin().await?;
    lead(&mut tx, id, me.user.id).await?;
    own_folder(&mut tx, id, folder).await?;
    sqlx::query("UPDATE group_folders SET name = ? WHERE id = ?")
        .bind(name)
        .bind(folder)
        .execute(&mut *tx)
        .await
        .map_err(folder_exists)?;
    tx.commit().await?;
    Ok(done())
}

/// The tours inside stay, without a folder.
async fn remove_folder(
    State(app): State<App>,
    me: SignedIn,
    Path((id, folder)): Path<(u64, u64)>,
) -> Result<Json<Value>> {
    let mut tx = app.db.begin().await?;
    lead(&mut tx, id, me.user.id).await?;
    own_folder(&mut tx, id, folder).await?;
    sqlx::query("DELETE FROM group_folders WHERE id = ?")
        .bind(folder)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(done())
}
