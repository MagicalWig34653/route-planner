//! Passkeys. The device always checks its owner (face, finger, code), so a passkey alone is two factors.

use crate::crypto::{hex, random_bytes};
use crate::error::{Error, Result, invalid};
use crate::sites::Site;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sqlx::{MySqlConnection, MySqlExecutor};
use url::Url;
pub use webauthn_rs::prelude::{
    DiscoverableAuthentication, Passkey, PasskeyAuthentication, PasskeyRegistration, Uuid,
};
use webauthn_rs::prelude::{
    DiscoverableKey, PublicKeyCredential, RegisterPublicKeyCredential, WebauthnError,
};
use webauthn_rs::{Webauthn, WebauthnBuilder};

const MAX_PER_PERSON: usize = 20;

fn broken(e: WebauthnError) -> Error {
    Error::Internal(format!("passkeys: {e}"))
}

fn refused(e: WebauthnError) -> Error {
    tracing::info!("passkey refused: {e}");
    no_match()
}

fn no_match() -> Error {
    Error::Invalid(
        "Dieser Passkey passt nicht. Versuche es noch einmal oder nimm einen anderen Weg.".into(),
    )
}

fn webauthn(site: &Site) -> Result<Webauthn> {
    let origin = Url::parse(&site.origin).map_err(|e| Error::Internal(e.to_string()))?;
    WebauthnBuilder::new(site.host(), &origin)
        .and_then(|b| b.rp_name("Routenplaner").build())
        .map_err(broken)
}

fn credential_hash(id: &[u8]) -> String {
    hex(&Sha256::digest(id))
}

pub fn new_handle() -> Uuid {
    Uuid::from_bytes(random_bytes())
}

/// Options for `navigator.credentials.create` and what has to be kept until the answer.
pub fn start_registration(
    site: &Site,
    handle: Uuid,
    email: &str,
    name: &str,
    existing: &[Passkey],
) -> Result<(Value, PasskeyRegistration)> {
    if !site.is_current() {
        return invalid("Wir sind umgezogen. Neue Passkeys gibt es nur an der neuen Adresse.");
    }
    if existing.len() >= MAX_PER_PERSON {
        return invalid(
            "Mehr Passkeys gehen nicht. Entferne zuerst einen, den du nicht mehr brauchst.",
        );
    }
    let exclude = existing.iter().map(|k| k.cred_id().clone()).collect();
    let (options, state) = webauthn(site)?
        .start_passkey_registration(handle, email, name, Some(exclude))
        .map_err(broken)?;
    let mut options = serde_json::to_value(options)?;
    // Signing in starts without a name, so the device has to keep the passkey itself.
    let selection = &mut options["publicKey"]["authenticatorSelection"];
    selection["residentKey"] = json!("required");
    selection["requireResidentKey"] = json!(true);
    Ok((options, state))
}

pub fn finish_registration(
    site: &Site,
    credential: Value,
    state: &PasskeyRegistration,
) -> Result<Passkey> {
    let credential: RegisterPublicKeyCredential =
        serde_json::from_value(credential).map_err(|_| no_match())?;
    webauthn(site)?
        .finish_passkey_registration(&credential, state)
        .map_err(refused)
}

pub async fn add(
    db: impl MySqlExecutor<'_>,
    user_id: u64,
    site: &Site,
    name: &str,
    passkey: &Passkey,
) -> Result<()> {
    let added = sqlx::query(
        "INSERT INTO passkeys (user_id, site_id, name, credential_hash, credential, created_at) \
         VALUES (?, ?, ?, ?, ?, UTC_TIMESTAMP())",
    )
    .bind(user_id)
    .bind(site.id)
    .bind(name)
    .bind(credential_hash(passkey.cred_id()))
    .bind(serde_json::to_string(passkey)?)
    .execute(db)
    .await;
    match added {
        Err(sqlx::Error::Database(e)) if e.is_unique_violation() => {
            invalid("Dieser Passkey ist schon eingetragen.")
        }
        Err(e) => Err(e.into()),
        Ok(_) => Ok(()),
    }
}

/// The passkeys of a person that work at this address.
pub async fn of_user(
    db: impl MySqlExecutor<'_>,
    user_id: u64,
    site: &Site,
) -> Result<Vec<Passkey>> {
    let stored: Vec<String> =
        sqlx::query_scalar("SELECT credential FROM passkeys WHERE user_id = ? AND site_id = ?")
            .bind(user_id)
            .bind(site.id)
            .fetch_all(db)
            .await?;
    stored
        .iter()
        .map(|c| Ok(serde_json::from_str(c)?))
        .collect()
}

/// A question any passkey of this address may answer.
pub fn start_sign_in(site: &Site) -> Result<(Value, DiscoverableAuthentication)> {
    let (options, state) = webauthn(site)?
        .start_discoverable_authentication()
        .map_err(broken)?;
    let mut options = serde_json::to_value(options)?;
    // The app decides itself how it asks.
    if let Some(o) = options.as_object_mut() {
        o.remove("mediation");
    }
    Ok((options, state))
}

/// Reads and locks the passkey used, so that its counter is checked and moved on in one go.
async fn used(
    db: &mut MySqlConnection,
    site: &Site,
    id: &[u8],
) -> Result<(u64, u64, Uuid, Passkey)> {
    let row: Option<(u64, u64, Vec<u8>, String)> = sqlx::query_as(
        "SELECT p.id, u.id, u.handle, p.credential FROM passkeys p JOIN users u ON u.id = p.user_id \
         WHERE p.credential_hash = ? AND p.site_id = ? FOR UPDATE",
    )
    .bind(credential_hash(id))
    .bind(site.id)
    .fetch_optional(db)
    .await?;
    let (id, user_id, handle, credential) = row.ok_or_else(no_match)?;
    let handle = Uuid::from_slice(&handle).map_err(|e| Error::Internal(e.to_string()))?;
    Ok((id, user_id, handle, serde_json::from_str(&credential)?))
}

async fn remember(
    db: &mut MySqlConnection,
    id: u64,
    mut passkey: Passkey,
    result: &webauthn_rs::prelude::AuthenticationResult,
) -> Result<()> {
    passkey.update_credential(result);
    sqlx::query("UPDATE passkeys SET credential = ?, last_used_at = UTC_TIMESTAMP() WHERE id = ?")
        .bind(serde_json::to_string(&passkey)?)
        .bind(id)
        .execute(db)
        .await?;
    Ok(())
}

/// Whose passkey answered.
pub async fn finish_sign_in(
    db: &mut MySqlConnection,
    site: &Site,
    credential: Value,
    state: DiscoverableAuthentication,
) -> Result<u64> {
    let credential: PublicKeyCredential =
        serde_json::from_value(credential).map_err(|_| no_match())?;
    let webauthn = webauthn(site)?;
    let (claimed, cred_id) = webauthn
        .identify_discoverable_authentication(&credential)
        .map_err(refused)?;
    let (id, user_id, handle, passkey) = used(db, site, cred_id).await?;
    if claimed != handle {
        return Err(no_match());
    }
    let result = webauthn
        .finish_discoverable_authentication_v2(&credential, state, DiscoverableKey::from(&passkey))
        .map_err(refused)?;
    if !result.user_verified() {
        return Err(no_match());
    }
    remember(db, id, passkey, &result).await?;
    Ok(user_id)
}

/// A question only the passkeys of one person may answer.
pub fn start_confirmation(
    site: &Site,
    passkeys: &[Passkey],
) -> Result<(Value, PasskeyAuthentication)> {
    if passkeys.is_empty() {
        return invalid("Für dieses Konto ist hier noch kein Passkey eingerichtet.");
    }
    let (options, state) = webauthn(site)?
        .start_passkey_authentication(passkeys)
        .map_err(broken)?;
    Ok((serde_json::to_value(options)?, state))
}

pub async fn finish_confirmation(
    db: &mut MySqlConnection,
    site: &Site,
    user_id: u64,
    credential: Value,
    state: &PasskeyAuthentication,
) -> Result<()> {
    let credential: PublicKeyCredential =
        serde_json::from_value(credential).map_err(|_| no_match())?;
    let result = webauthn(site)?
        .finish_passkey_authentication(&credential, state)
        .map_err(refused)?;
    let (id, owner, _, passkey) = used(db, site, result.cred_id()).await?;
    if owner != user_id || !result.user_verified() {
        return Err(no_match());
    }
    remember(db, id, passkey, &result).await
}
