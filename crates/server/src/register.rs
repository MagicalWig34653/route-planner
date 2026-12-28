//! From a link to an account: name and address, a code by mail if the address is not proven, then a passkey or a
//! password with an authenticator app. The link is used up at the very end, so nobody is stuck half way.

use crate::accounts::{self, Login, NewUser};
use crate::connections;
use crate::error::{Error, Result, invalid};
use crate::flows::{self, Flow};
use crate::invitations::{self, Invitation, Kind, New};
use crate::passkeys::{self, PasskeyRegistration, Uuid};
use crate::signin;
use crate::web::{App, Caller, Input};
use crate::{brake, mail, passwords, sessions, sites};
use axum::extract::State;
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use axum::{Json, Router};
use qrcode::QrCode;
use qrcode::render::svg;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

const RESET_MINUTES: u32 = 60;

pub fn routes() -> Router<App> {
    Router::new()
        .route("/links/check", post(check))
        .route("/register/request", post(request))
        .route("/register/start", post(start))
        .route("/register/mail-code", post(mail_code))
        .route("/register/passkey/options", post(passkey_options))
        .route("/register/passkey", post(passkey))
        .route("/register/password", post(password))
        .route("/register/password/confirm", post(confirm_password))
        .route("/password-reset", post(ask_reset))
        .route("/password-reset/finish", post(finish_reset))
}

#[derive(Serialize, Deserialize)]
struct Registration {
    invitation: u64,
    handle: Uuid,
    name: String,
    email: String,
    email_confirmed: bool,
    is_admin: bool,
    /// Digest of the code sent by mail, until it was entered.
    mail_code: Option<String>,
    passkey: Option<PasskeyRegistration>,
    password: Option<PendingPassword>,
}

#[derive(Serialize, Deserialize)]
pub struct PendingPassword {
    pub hash: String,
    pub secret: Vec<u8>,
}

impl PendingPassword {
    /// The password, and what the authenticator app has to be told.
    pub async fn new(password: String, email: &str) -> Result<(Self, Value)> {
        passwords::check_rules(&password, email)?;
        let secret = passwords::new_totp_secret().to_vec();
        let text = passwords::base32(&secret);
        let label: String = url::form_urlencoded::byte_serialize(email.as_bytes()).collect();
        let uri = format!("otpauth://totp/Routenplaner:{label}?secret={text}&issuer=Routenplaner");
        let qr = QrCode::new(&uri)
            .map_err(|e| Error::Internal(e.to_string()))?
            .render::<svg::Color>()
            .min_dimensions(200, 200)
            .build();
        let hash = passwords::hash(password).await?;
        let shown = json!({"secret": text, "uri": uri, "qr_svg": qr});
        Ok((Self { hash, secret }, shown))
    }

    pub fn confirm(self, code: &str) -> Result<Login> {
        let step = passwords::totp_step(&self.secret, code).ok_or(Error::Field(
            "code",
            "Dieser Code stimmt nicht. Nimm den, der gerade in deiner App steht.".into(),
        ))?;
        Ok(Login::Password {
            hash: self.hash,
            secret: self.secret,
            step,
        })
    }
}

async fn limit(app: &App, caller: &Caller) -> Result<()> {
    brake::count(&app.db, &format!("register {}", caller.network), 60, 15).await
}

/// Admins sign in with passkeys only, and without mails a forgotten password could not be replaced.
async fn password_allowed(app: &App, invitation: &Invitation) -> Result<bool> {
    let admin = match invitation.user_id {
        Some(id) => accounts::by_id(&app.db, id)
            .await?
            .is_none_or(|u| u.is_admin),
        None => invitation.kind == Kind::FirstAdmin,
    };
    Ok(!admin && mail::is_set_up(app).await?)
}

#[derive(Deserialize)]
struct Token {
    token: String,
}

/// What the page behind a link shows before anything happens.
async fn check(
    State(app): State<App>,
    caller: Caller,
    Input(t): Input<Token>,
) -> Result<Json<Value>> {
    limit(&app, &caller).await?;
    let found = invitations::by_token(&app.db, &t.token).await?;
    let user = match found.user_id {
        Some(id) => accounts::by_id(&app.db, id).await?,
        None => None,
    };
    Ok(Json(json!({
        "kind": found.kind,
        "invited_by": found.invited_by.as_ref().filter(|_| found.kind == Kind::Invite),
        "email": user.as_ref().map(|u| &u.email).or(found.email.as_ref()),
        "name": user.as_ref().map(|u| &u.name),
        "password_allowed": password_allowed(&app, &found).await?,
    })))
}

#[derive(Deserialize)]
struct Start {
    token: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    email: String,
}

async fn start(
    State(app): State<App>,
    caller: Caller,
    Input(s): Input<Start>,
) -> Result<Json<Value>> {
    limit(&app, &caller).await?;
    let found = invitations::by_token(&app.db, &s.token).await?;
    let mut data = if let Some(id) = found.user_id {
        let user = accounts::by_id(&app.db, id).await?.ok_or(Error::NotFound)?;
        Registration {
            invitation: found.id,
            handle: user.handle()?,
            name: user.name,
            email: user.email,
            email_confirmed: true,
            is_admin: user.is_admin,
            mail_code: None,
            passkey: None,
            password: None,
        }
    } else {
        let name = accounts::valid_name(&s.name)?;
        let email = mail::valid_address(&s.email)?;
        let expected = found.email.as_ref() == Some(&email);
        if found.kind == Kind::Registration && !expected {
            return Err(Error::Field(
                "email",
                "Dieser Link gilt nur für die Adresse, an die er ging.".into(),
            ));
        }
        // Per link, from wherever: the answer tells whether somebody has an account.
        brake::count(&app.db, &format!("link {}", found.id), 20, 60).await?;
        if accounts::email_taken(&app.db, &email).await? {
            return Err(accounts::email_is_taken());
        }
        Registration {
            invitation: found.id,
            handle: passkeys::new_handle(),
            name,
            email,
            email_confirmed: expected && found.was_mailed,
            is_admin: found.kind == Kind::FirstAdmin,
            mail_code: None,
            passkey: None,
            password: None,
        }
    };
    let needs_code =
        !data.email_confirmed && found.kind == Kind::Invite && mail::is_set_up(&app).await?;
    if needs_code {
        brake::count(&app.db, &format!("address {}", data.email), 5, 60).await?;
        data.mail_code = Some(String::new());
    }
    let flow = flows::open(&app, &caller.site, "register", found.user_id, 60, &data).await?;
    if needs_code {
        let mut kept = load(&app, &caller, &flow).await?;
        let code = signin::new_mail_code();
        kept.data.mail_code = Some(signin::mail_code_digest(&app, kept.name(), &code));
        kept.save(&app).await?;
        let text = format!(
            "Hallo {},\n\nmit diesem Code bestätigst du deine Adresse:\n\n{code}\n\n\
             Du hast das nicht angefordert? Dann kannst du diese Mail löschen.",
            data.name
        );
        mail::send(&app, &data.email, "Dein Code für den Routenplaner", &text).await?;
    }
    Ok(Json(json!({"flow": flow, "mail_code": needs_code})))
}

async fn load(app: &App, caller: &Caller, flow: &str) -> Result<Flow<Registration>> {
    flows::load(app, &caller.site, "register", flow).await
}

#[derive(Deserialize)]
struct Code {
    flow: String,
    code: String,
}

async fn mail_code(
    State(app): State<App>,
    caller: Caller,
    Input(c): Input<Code>,
) -> Result<Json<Value>> {
    let mut flow = flows::attempt::<Registration>(&app, &caller.site, "register", &c.flow).await?;
    let given = signin::mail_code_digest(&app, flow.name(), &c.code);
    if flow.data.mail_code.is_some() {
        if flow.data.mail_code != Some(given) {
            return Err(Error::Field("code", "Dieser Code stimmt nicht.".into()));
        }
        flow.data.mail_code = None;
        flow.data.email_confirmed = true;
        flow.save(&app).await?;
    }
    Ok(Json(json!({"done": true})))
}

/// The flow, as long as its link still works and the address is proven.
async fn ready(app: &App, caller: &Caller, flow: &str) -> Result<(Flow<Registration>, Invitation)> {
    let flow = load(app, caller, flow).await?;
    if flow.data.mail_code.is_some() {
        return invalid("Bestätige zuerst deine E-Mail-Adresse mit dem Code aus der Mail.");
    }
    let invitation = invitations::by_id(&app.db, flow.data.invitation).await?;
    Ok((flow, invitation))
}

#[derive(Deserialize)]
struct FlowOnly {
    flow: String,
}

async fn passkey_options(
    State(app): State<App>,
    caller: Caller,
    Input(f): Input<FlowOnly>,
) -> Result<Json<Value>> {
    let (mut flow, _) = ready(&app, &caller, &f.flow).await?;
    let d = &flow.data;
    // Old passkeys are replaced, so none is excluded.
    let (options, state) =
        passkeys::start_registration(&caller.site, d.handle, &d.email, &d.name, &[])?;
    flow.data.passkey = Some(state);
    flow.save(&app).await?;
    Ok(Json(json!({"options": options})))
}

#[derive(Deserialize)]
struct Answer {
    flow: String,
    credential: Value,
}

async fn passkey(
    State(app): State<App>,
    caller: Caller,
    Input(a): Input<Answer>,
) -> Result<Response> {
    let (mut flow, _) = ready(&app, &caller, &a.flow).await?;
    let Some(state) = flow.data.passkey.take() else {
        return invalid("Bitte fang mit dem Passkey noch einmal an.");
    };
    // A question is asked once, whatever the answer.
    flow.save(&app).await?;
    let passkey = passkeys::finish_registration(&caller.site, a.credential, &state)?;
    let login = Login::Passkey(Box::new(passkey), caller.device.clone());
    finish(&app, &caller, flow, login).await
}

#[derive(Deserialize)]
struct NewPassword {
    flow: String,
    password: String,
}

async fn password(
    State(app): State<App>,
    caller: Caller,
    Input(p): Input<NewPassword>,
) -> Result<Json<Value>> {
    limit(&app, &caller).await?;
    let (mut flow, invitation) = ready(&app, &caller, &p.flow).await?;
    if !password_allowed(&app, &invitation).await? {
        return Err(Error::Forbidden("Hier geht die Anmeldung nur mit Passkey."));
    }
    let (pending, shown) = PendingPassword::new(p.password, &flow.data.email).await?;
    flow.data.password = Some(pending);
    flow.save(&app).await?;
    Ok(Json(json!({"totp": shown})))
}

async fn confirm_password(
    State(app): State<App>,
    caller: Caller,
    Input(c): Input<Code>,
) -> Result<Response> {
    let (mut flow, invitation) = ready(&app, &caller, &c.flow).await?;
    if !password_allowed(&app, &invitation).await? {
        return Err(Error::Forbidden("Hier geht die Anmeldung nur mit Passkey."));
    }
    let Some(pending) = flow.data.password.take() else {
        return invalid("Bitte gib zuerst ein Passwort ein.");
    };
    let login = pending.confirm(&c.code)?;
    finish(&app, &caller, flow, login).await
}

/// All at once or not at all: the link is used up, the account exists, the way in is stored.
async fn finish(
    app: &App,
    caller: &Caller,
    flow: Flow<Registration>,
    login: Login,
) -> Result<Response> {
    let d = &flow.data;
    let mut tx = app.db.begin().await?;
    accounts::lock_admins(&mut tx).await?;
    let invitation = invitations::use_up(&mut tx, d.invitation).await?;
    flow.end(&mut *tx).await?;
    let (user_id, is_admin) = match invitation.user_id {
        Some(id) => {
            // Asked again under the lock: somebody may have become an admin meanwhile.
            let user = accounts::by_id(&mut *tx, id)
                .await?
                .ok_or(Error::NotFound)?;
            if user.is_admin && matches!(login, Login::Password { .. }) {
                return Err(Error::Forbidden("Admins melden sich nur mit Passkey an."));
            }
            accounts::clear_logins(&mut tx, id).await?;
            (id, user.is_admin)
        }
        None => {
            let new = NewUser {
                handle: d.handle,
                name: &d.name,
                email: &d.email,
                email_confirmed: d.email_confirmed,
                is_admin: invitation.kind == Kind::FirstAdmin,
            };
            let is_admin = new.is_admin;
            (accounts::create(&mut *tx, new).await?, is_admin)
        }
    };
    let codes =
        accounts::set_up_login(app, &mut tx, &caller.site, user_id, is_admin, &login).await?;
    accounts::is_new_country(&mut *tx, user_id, &caller.country).await?;
    tx.commit().await?;
    if invitation.kind == Kind::Setup {
        mail::notify(
            app,
            d.email.clone(),
            "Deine Anmeldung wurde neu eingerichtet",
            format!(
                "Hallo {},\n\ndeine Anmeldung wurde gerade neu eingerichtet ({}). Frühere Passkeys, Passwörter und \
                 Geräte gelten nicht mehr.\n\nWarst du das nicht, sag bitte sofort der Person Bescheid, die den \
                 Server betreibt.",
                d.name, caller.device
            ),
        );
    }
    let cookie = sessions::start(app, caller, user_id).await?;
    Ok((cookie, Json(json!({"recovery_codes": codes}))).into_response())
}

#[derive(Deserialize)]
struct Email {
    email: String,
}

/// Registering on one's own. The answer is always the same; what happened is in the mail.
async fn request(
    State(app): State<App>,
    caller: Caller,
    Input(e): Input<Email>,
) -> Result<Json<Value>> {
    if signin::registration(&app).await? != "open" {
        return Err(Error::Forbidden(
            "Hier gibt es Konten nur mit einer Einladung.",
        ));
    }
    let email = mail::valid_address(&e.email)?;
    brake::count(&app.db, &format!("request {}", caller.network), 10, 60).await?;
    in_background(&app, email, |app, email| async move {
        if accounts::email_taken(&app.db, &email).await? {
            let origin = sites::current(&app.db).await?.origin;
            let text = format!(
                "Hallo,\n\njemand wollte mit dieser Adresse ein Konto anlegen. Du hast aber schon ein Konto. \
                 Melde dich einfach an:\n{origin}/login"
            );
            return mail::send(&app, &email, "Du hast schon ein Konto", &text).await;
        }
        let created = invitations::create(
            &app.db,
            New {
                kind: Kind::Registration,
                user_id: None,
                email: Some(email.clone()),
                created_by: None,
            },
        )
        .await?;
        let text = format!(
            "Hallo,\n\nmit diesem Link legst du dein Konto an. Er gilt 24 Stunden:\n{}\n\n\
             Du hast das nicht angefordert? Dann kannst du diese Mail löschen.",
            created.link
        );
        mail::send(&app, &email, "Dein Konto beim Routenplaner", &text).await?;
        invitations::mailed(&app.db, created.id).await
    });
    Ok(Json(json!({"done": true})))
}

/// Work whose result nobody may notice, at most three times an hour per address.
fn in_background<F>(app: &App, email: String, work: impl FnOnce(App, String) -> F + Send + 'static)
where
    F: Future<Output = Result<()>> + Send,
{
    let app = app.clone();
    tokio::spawn(async move {
        if brake::count(&app.db, &format!("mails {email}"), 3, 60)
            .await
            .is_ok()
            && let Err(e) = work(app, email).await
        {
            tracing::warn!("mail for a request: {e}");
        }
    });
}

/// A link to choose a new password. The authenticator app stays needed.
pub async fn reset_link(app: &App, user_id: u64) -> Result<String> {
    let site = sites::current(&app.db).await?;
    let token = flows::open(app, &site, "reset", Some(user_id), RESET_MINUTES, &()).await?;
    Ok(format!("{}/reset#{token}", site.origin))
}

async fn ask_reset(
    State(app): State<App>,
    caller: Caller,
    Input(e): Input<Email>,
) -> Result<Json<Value>> {
    let email = mail::valid_address(&e.email)?;
    brake::count(&app.db, &format!("reset {}", caller.network), 10, 60).await?;
    in_background(&app, email, |app, email| async move {
        let Some(user) = accounts::by_email(&app.db, &email).await? else {
            return Ok(());
        };
        if user.is_admin || !accounts::has_password(&app.db, user.id).await? {
            return Ok(());
        }
        let text = format!(
            "Hallo {},\n\nhier kannst du ein neues Passwort wählen. Der Link gilt eine Stunde:\n{}\n\n\
             Du hast das nicht angefordert? Dann kannst du diese Mail löschen, dein Passwort bleibt, wie es ist.",
            user.name,
            reset_link(&app, user.id).await?
        );
        mail::send(&app, &email, "Neues Passwort wählen", &text).await
    });
    Ok(Json(json!({"done": true})))
}

#[derive(Deserialize)]
struct Reset {
    token: String,
    password: String,
}

async fn finish_reset(
    State(app): State<App>,
    caller: Caller,
    Input(r): Input<Reset>,
) -> Result<Json<Value>> {
    limit(&app, &caller).await?;
    let flow = flows::load::<()>(&app, &caller.site, "reset", &r.token)
        .await
        .map_err(|e| match e {
            Error::Invalid(_) => Error::NotFound,
            e => e,
        })?;
    let user = match flow.user_id {
        Some(id) => accounts::by_id(&app.db, id).await?,
        None => None,
    }
    .filter(|u| !u.is_admin)
    .ok_or(Error::NotFound)?;
    passwords::check_rules(&r.password, &user.email)?;
    let hash = passwords::hash(r.password).await?;
    let mut tx = app.db.begin().await?;
    flow.end(&mut *tx).await?;
    sqlx::query("UPDATE password_logins SET password_hash = ? WHERE user_id = ?")
        .bind(hash)
        .bind(user.id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("DELETE FROM flows WHERE user_id = ?")
        .bind(user.id)
        .execute(&mut *tx)
        .await?;
    sessions::end_all(&mut *tx, user.id, None).await?;
    connections::end_all(&mut tx, user.id).await?;
    tx.commit().await?;
    mail::notify(
        &app,
        user.email,
        "Dein Passwort wurde geändert",
        format!(
            "Hallo {},\n\ndein Passwort wurde gerade geändert, alle Geräte sind abgemeldet und verbundene KIs getrennt.\n\n\
             Warst du das nicht, sag bitte sofort der Person Bescheid, die den Server betreibt.",
            user.name
        ),
    );
    Ok(Json(json!({"done": true})))
}
