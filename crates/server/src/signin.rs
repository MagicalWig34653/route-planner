//! Signing in: with a passkey, or with password and authenticator app, plus a code by mail when something is odd.

use crate::accounts::{self, User};
use crate::countries;
use crate::crypto::random_bytes;
use crate::error::{Error, Result, invalid};
use crate::passkeys::{self, DiscoverableAuthentication};
use crate::sessions::{self, SignedIn};
use crate::web::{App, Caller, Input};
use crate::{brake, flows, mail, moving, passwords, settings};
use axum::extract::State;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// From this many failures on, a password needs a code by mail as well.
const SUSPICIOUS: i64 = 5;
const WRONG_CODES: i64 = 20;
/// Right ones count too. Enough for anybody, and a million codes stay out of reach.
const CODES_A_DAY: i64 = 100;
const MAIL_CODE_MINUTES: u32 = 10;

pub fn routes() -> Router<App> {
    Router::new()
        .route("/server", get(server))
        .route("/me", get(me))
        .route("/login/passkey/options", post(passkey_options))
        .route("/login/passkey", post(passkey))
        .route("/login/password", post(password))
        .route("/login/code", post(code))
        .route("/login/mail-code", post(mail_code))
        .route("/login/mail-code/resend", post(resend))
        .route("/login/recovery", post(recovery))
        .route("/logout", post(logout))
}

/// "invite" unless the operator opened registration and mails work.
pub async fn registration(app: &App) -> Result<&'static str> {
    let open = settings::get(&app.db, "registration").await?.as_deref() == Some("open");
    Ok(if open && mail::is_set_up(app).await? {
        "open"
    } else {
        "invite"
    })
}

/// What the sign-in page has to know.
async fn server(State(app): State<App>, caller: Caller) -> Result<Json<Value>> {
    let (moved_to, moved_from) = moving::hint(&app, &caller.site).await?;
    Ok(Json(json!({
        "registration": registration(&app).await?,
        "password_allowed": mail::is_set_up(&app).await?,
        "needs_setup": !accounts::has_admin(&app.db).await?,
        "moved_to": moved_to,
        "moved_from": moved_from,
    })))
}

async fn me(State(app): State<App>, caller: Caller, me: SignedIn) -> Result<Response> {
    let left: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM recovery_codes WHERE user_id = ?")
        .bind(me.user.id)
        .fetch_one(&app.db)
        .await?;
    let moved_to = if caller.site.is_current() {
        None
    } else {
        moving::hint(&app, &caller.site).await?.0
    };
    let body = json!({
        "user": {"name": me.user.name, "email": me.user.email, "is_admin": me.user.is_admin},
        "recovery_codes_left": left,
        "moved_to": moved_to,
    });
    // Every visit makes the sign-in last from the start again.
    let cookie = sessions::cookie(&caller.site, caller.session.as_deref())?;
    Ok((cookie, Json(body)).into_response())
}

async fn logout(State(app): State<App>, caller: Caller) -> Result<Response> {
    if let Some(token) = &caller.session {
        sessions::end(&app.db, token).await?;
    }
    Ok((
        sessions::cookie(&caller.site, None)?,
        Json(json!({"done": true})),
    )
        .into_response())
}

async fn signed_in(app: &App, caller: &Caller, user_id: u64) -> Result<Response> {
    let cookie = sessions::start(app, caller, user_id).await?;
    Ok((cookie, Json(json!({"done": true}))).into_response())
}

async fn passkey_options(State(app): State<App>, caller: Caller) -> Result<Json<Value>> {
    brake::count(&app.db, &format!("passkey {}", caller.network), 120, 10).await?;
    let (options, state) = passkeys::start_sign_in(&caller.site)?;
    let flow = flows::open(&app, &caller.site, "passkey", None, 5, &state).await?;
    Ok(Json(json!({"flow": flow, "options": options})))
}

#[derive(Deserialize)]
struct Answer {
    flow: String,
    credential: Value,
}

async fn passkey(
    State(app): State<App>,
    caller: Caller,
    Input(answer): Input<Answer>,
) -> Result<Response> {
    let flow =
        flows::take::<DiscoverableAuthentication>(&app, &caller.site, "passkey", &answer.flow)
            .await?;
    let mut tx = app.db.begin().await?;
    let user_id =
        passkeys::finish_sign_in(&mut tx, &caller.site, answer.credential, flow.data).await?;
    tx.commit().await?;
    let Some(user) = accounts::by_id(&app.db, user_id).await? else {
        return invalid("Dieses Konto ist gesperrt. Frag die Person, die den Server betreibt.");
    };
    // A passkey cannot be handed out to somebody else by mistake, so a note is enough.
    if accounts::is_new_country(&app.db, user.id, &caller.country).await? {
        let country = countries::name(&caller.country);
        mail::notify(
            &app,
            user.email,
            "Neue Anmeldung an deinem Konto",
            format!(
                "Hallo {},\n\ngerade hat sich jemand mit deinem Passkey aus {country} angemeldet ({}).\n\n\
                 Warst du das nicht, entferne den Passkey unter „Konto“ und melde die anderen Geräte ab.",
                user.name, caller.device
            ),
        );
    }
    signed_in(&app, &caller, user_id).await
}

#[derive(Deserialize)]
struct Password {
    email: String,
    password: String,
}

fn failures(user_id: u64) -> String {
    format!("failures {user_id}")
}

/// Checks a password with a growing wait per sender. The same answer whether the account exists or not.
pub async fn check_password(
    app: &App,
    caller: &Caller,
    email: &str,
    password: String,
) -> Result<User> {
    let email = email.trim().to_lowercase();
    brake::count(&app.db, &format!("passwords {}", caller.network), 100, 15).await?;
    let key = format!("password {email} {}", caller.network);
    brake::slow_down(&app.db, &key).await?;
    // Admins have no password, even if an old one were still stored.
    let user = accounts::by_email(&app.db, &email)
        .await?
        .filter(|u| !u.is_admin);
    let stored = match &user {
        Some(u) => accounts::password_hash(&app.db, u.id).await?,
        None => None,
    };
    let right = passwords::verify(password, stored).await?;
    match user {
        Some(user) if right => {
            brake::forget(&app.db, &key).await?;
            Ok(user)
        }
        user => {
            // Without an account just as much work, so that the time tells nothing.
            brake::note(&app.db, &failures(user.map_or(0, |u| u.id))).await?;
            invalid("E-Mail-Adresse oder Passwort stimmt nicht.")
        }
    }
}

/// Checks the second factor. Wrong codes are limited per account, whoever sends them.
/// `true`: it was a recovery code.
pub async fn check_code(app: &App, user: &User, code: &str) -> Result<bool> {
    let key = format!("codes {}", user.id);
    brake::count(&app.db, &key, WRONG_CODES, 15).await?;
    let daily = format!("codes a day {}", user.id);
    brake::count(&app.db, &daily, CODES_A_DAY, 24 * 60).await?;
    let is_app_code = code.chars().filter(|c| !c.is_whitespace()).count() == 6;
    let right = if is_app_code {
        passwords::use_totp(&app.db, &app.config.key, user.id, code).await?
    } else {
        passwords::use_recovery_code(&app.db, &app.config.key, user.id, code).await?
    };
    if !right {
        brake::note(&app.db, &failures(user.id)).await?;
        return invalid("Dieser Code stimmt nicht oder wurde schon benutzt.");
    }
    brake::forget(&app.db, &key).await?;
    if !is_app_code {
        recovery_code_used(app, user);
    }
    Ok(!is_app_code)
}

fn recovery_code_used(app: &App, user: &User) {
    mail::notify(
        app,
        user.email.clone(),
        "Ein Ersatzcode wurde benutzt",
        format!(
            "Hallo {},\n\ngerade hat sich jemand mit einem deiner Ersatzcodes angemeldet.\n\n\
             Warst du das nicht, melde unter „Konto“ alle anderen Geräte ab und erstelle neue Ersatzcodes.",
            user.name
        ),
    );
}

async fn password(
    State(app): State<App>,
    caller: Caller,
    Input(p): Input<Password>,
) -> Result<Json<Value>> {
    let user = check_password(&app, &caller, &p.email, p.password).await?;
    let flow = flows::open(&app, &caller.site, "password", Some(user.id), 10, &()).await?;
    Ok(Json(json!({"flow": flow})))
}

#[derive(Deserialize)]
struct Code {
    flow: String,
    code: String,
}

#[derive(Serialize, Deserialize)]
struct MailCode {
    code: String,
    reason: String,
    country: String,
}

/// Six digits. Only a keyed digest is ever stored.
pub fn new_mail_code() -> String {
    // The bias of the modulo is below one in a billion.
    format!("{:06}", u64::from_be_bytes(random_bytes::<8>()) % 1_000_000)
}

pub fn mail_code_digest(app: &App, flow: &str, code: &str) -> String {
    let code: String = code.chars().filter(|c| !c.is_whitespace()).collect();
    app.config
        .key
        .digest("mail-code", &format!("{flow}:{code}"))
}

async fn person(app: &App, user_id: Option<u64>) -> Result<User> {
    let found = match user_id {
        Some(id) => accounts::by_id(&app.db, id).await?,
        None => None,
    };
    found.ok_or(Error::NotSignedIn)
}

/// "21:40 Uhr", as clocks in Germany show it.
fn clock() -> String {
    let now = jiff::Timestamp::now();
    match now.in_tz("Europe/Berlin") {
        Ok(local) => local.strftime("%H:%M Uhr").to_string(),
        Err(_) => now.strftime("%H:%M Uhr (Weltzeit)").to_string(),
    }
}

async fn send_mail_code(
    app: &App,
    caller: &Caller,
    user: &User,
    reason: &str,
    code: &str,
) -> Result<()> {
    let country = countries::name(&caller.country);
    let time = clock();
    let why = match reason {
        "country" => format!(
            "um {time} wollte sich jemand aus {country} an deinem Konto anmelden ({}). Von dort kennen wir dich noch nicht.",
            caller.device
        ),
        _ => format!(
            "um {time} wollte sich jemand aus {country} an deinem Konto anmelden ({}). Vorher wurde mehrmals ein falsches Passwort oder ein falscher Code eingegeben.",
            caller.device
        ),
    };
    let reset = crate::register::reset_link(app, user.id).await?;
    let text = format!(
        "Hallo {},\n\n{why}\n\nDas warst nicht du? Dann kennt jemand dein Passwort. Ändere es gleich hier:\n{reset}\n\n\
         Du warst es? Dann gib diesen Code ein. Er gilt {MAIL_CODE_MINUTES} Minuten:\n\n{code}",
        user.name
    );
    mail::send(app, &user.email, "Dein Code für die Anmeldung", &text).await
}

/// After password and code are right: signs in, or asks for a code by mail first.
async fn code(State(app): State<App>, caller: Caller, Input(c): Input<Code>) -> Result<Response> {
    let flow = flows::attempt::<()>(&app, &caller.site, "password", &c.flow).await?;
    let user = person(&app, flow.user_id).await?;
    check_code(&app, &user, &c.code).await?;
    let (failed, _) = brake::seen(&app.db, &failures(user.id), 15).await?;
    let reason = if !accounts::knows_country(&app.db, user.id, &caller.country).await? {
        "country"
    } else if failed >= SUSPICIOUS {
        "failures"
    } else {
        flow.end(&app.db).await?;
        return signed_in(&app, &caller, user.id).await;
    };
    let code = new_mail_code();
    let kept = MailCode {
        code: mail_code_digest(&app, flow.name(), &code),
        reason: reason.into(),
        country: caller.country.clone(),
    };
    flow.advance(&app, "mail", MAIL_CODE_MINUTES, &kept).await?;
    send_mail_code(&app, &caller, &user, reason, &code).await?;
    let mail =
        json!({"to": mail::masked(&user.email), "reason": reason, "country": caller.country});
    Ok(Json(json!({"mail": mail})).into_response())
}

async fn mail_code(
    State(app): State<App>,
    caller: Caller,
    Input(c): Input<Code>,
) -> Result<Response> {
    let flow = flows::attempt::<MailCode>(&app, &caller.site, "mail", &c.flow).await?;
    let user = person(&app, flow.user_id).await?;
    if flow.data.code != mail_code_digest(&app, flow.name(), &c.code) {
        return invalid("Dieser Code stimmt nicht. Nimm den aus der neuesten Mail.");
    }
    flow.end(&app.db).await?;
    // The country the code was asked for, not one that joined in later.
    accounts::is_new_country(&app.db, user.id, &flow.data.country).await?;
    brake::forget(&app.db, &failures(user.id)).await?;
    signed_in(&app, &caller, user.id).await
}

#[derive(Deserialize)]
struct FlowOnly {
    flow: String,
}

async fn resend(
    State(app): State<App>,
    caller: Caller,
    Input(f): Input<FlowOnly>,
) -> Result<Json<Value>> {
    let mut flow = flows::load::<MailCode>(&app, &caller.site, "mail", &f.flow).await?;
    let user = person(&app, flow.user_id).await?;
    brake::count(&app.db, &format!("resend {}", user.id), 4, 15).await?;
    let code = new_mail_code();
    flow.data.code = mail_code_digest(&app, flow.name(), &code);
    flow.save(&app).await?;
    send_mail_code(&app, &caller, &user, &flow.data.reason, &code).await?;
    Ok(Json(json!({"done": true})))
}

#[derive(Deserialize)]
struct Recovery {
    email: String,
    code: String,
}

/// The way back in for somebody whose passkeys are gone.
async fn recovery(
    State(app): State<App>,
    caller: Caller,
    Input(r): Input<Recovery>,
) -> Result<Response> {
    brake::count(&app.db, &format!("recovery {}", caller.network), 10, 15).await?;
    let email = r.email.trim().to_lowercase();
    let user = accounts::by_email(&app.db, &email)
        .await?
        .filter(|u| !u.is_admin);
    let right = match &user {
        // Whoever has a password needs it: the code only stands in for the second factor.
        Some(u) if !accounts::has_password(&app.db, u.id).await? => {
            passwords::use_recovery_code(&app.db, &app.config.key, u.id, &r.code).await?
        }
        _ => false,
    };
    let Some(user) = user.filter(|_| right) else {
        return invalid("E-Mail-Adresse oder Ersatzcode stimmt nicht.");
    };
    accounts::is_new_country(&app.db, user.id, &caller.country).await?;
    recovery_code_used(&app, &user);
    signed_in(&app, &caller, user.id).await
}
