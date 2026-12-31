//! Errors as people read them: a German sentence, a code for the app, a fitting status. Causes go to the log only.

use axum::Json;
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde_json::json;
use std::borrow::Cow;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug)]
pub enum Error {
    /// Something in the request has to be corrected.
    Invalid(Cow<'static, str>),
    /// The same, for one field of the form.
    Field(&'static str, Cow<'static, str>),
    NotSignedIn,
    /// The person has to confirm who they are again.
    ConfirmIdentity,
    Forbidden(&'static str),
    NotFound,
    /// Somebody else, or the same person on another device, was faster.
    ChangedElsewhere,
    TooMany {
        seconds: u64,
    },
    TooLarge(&'static str),
    /// An allowance that is used up until next month.
    Limit(Cow<'static, str>),
    WrongAddress,
    /// Something this service depends on does not answer.
    Unavailable(Cow<'static, str>),
    Internal(String),
}

pub fn invalid<T>(text: impl Into<Cow<'static, str>>) -> Result<T> {
    Err(Error::Invalid(text.into()))
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Internal(cause) => f.write_str(cause),
            e => f.write_str(&e.message()),
        }
    }
}

impl std::error::Error for Error {}

impl Error {
    pub fn message(&self) -> Cow<'static, str> {
        match self {
            Error::Invalid(m) | Error::Field(_, m) | Error::Unavailable(m) | Error::Limit(m) => {
                m.clone()
            }
            Error::NotSignedIn => "Bitte melde dich an.".into(),
            Error::ConfirmIdentity => "Bitte bestätige kurz, dass du es bist.".into(),
            Error::Forbidden(m) | Error::TooLarge(m) => (*m).into(),
            Error::NotFound => "Das gibt es hier nicht (mehr).".into(),
            Error::ChangedElsewhere => {
                "Diese Route wurde inzwischen auf einem anderen Gerät geändert.".into()
            }
            Error::TooMany { seconds } if *seconds < 90 => {
                format!("Das waren viele Versuche. Bitte warte {seconds} Sekunden.").into()
            }
            Error::TooMany { seconds } => format!(
                "Das waren viele Versuche. Bitte warte {} Minuten.",
                seconds.div_ceil(60)
            )
            .into(),
            Error::WrongAddress => {
                "Unter dieser Adresse ist der Routenplaner nicht eingerichtet.".into()
            }
            Error::Internal(_) => {
                "Das hat gerade nicht geklappt. Bitte versuche es noch einmal.".into()
            }
        }
    }

    fn status_and_code(&self) -> (StatusCode, &'static str) {
        match self {
            Error::Invalid(_) | Error::Field(..) => (StatusCode::BAD_REQUEST, "invalid"),
            Error::NotSignedIn => (StatusCode::UNAUTHORIZED, "not_signed_in"),
            Error::Limit(_) => (StatusCode::TOO_MANY_REQUESTS, "limit"),
            Error::ConfirmIdentity => (StatusCode::FORBIDDEN, "confirm_identity"),
            Error::Forbidden(_) => (StatusCode::FORBIDDEN, "forbidden"),
            Error::NotFound => (StatusCode::NOT_FOUND, "not_found"),
            Error::ChangedElsewhere => (StatusCode::CONFLICT, "changed_elsewhere"),
            Error::TooMany { .. } => (StatusCode::TOO_MANY_REQUESTS, "too_many"),
            Error::TooLarge(_) => (StatusCode::PAYLOAD_TOO_LARGE, "too_large"),
            Error::WrongAddress => (StatusCode::MISDIRECTED_REQUEST, "wrong_address"),
            Error::Unavailable(_) => (StatusCode::SERVICE_UNAVAILABLE, "unavailable"),
            Error::Internal(_) => (StatusCode::INTERNAL_SERVER_ERROR, "internal"),
        }
    }
}

impl IntoResponse for Error {
    fn into_response(self) -> Response {
        if let Error::Internal(cause) = &self {
            tracing::error!("{cause}");
        }
        let (status, code) = self.status_and_code();
        let mut body = json!({"error": self.message(), "code": code});
        if let Error::Field(field, _) = &self {
            body["field"] = json!(field);
        }
        let mut response = (status, Json(body)).into_response();
        if let Error::TooMany { seconds } = self {
            response
                .headers_mut()
                .insert(header::RETRY_AFTER, HeaderValue::from(seconds));
        }
        response
    }
}

impl From<sqlx::Error> for Error {
    fn from(e: sqlx::Error) -> Self {
        match e {
            sqlx::Error::PoolTimedOut | sqlx::Error::Io(_) => {
                tracing::error!("database: {e}");
                Error::Unavailable(
                    "Der Server ist gerade überlastet. Bitte versuche es gleich noch einmal."
                        .into(),
                )
            }
            e => Error::Internal(format!("database: {e}")),
        }
    }
}

impl From<serde_json::Error> for Error {
    fn from(e: serde_json::Error) -> Self {
        Error::Internal(format!("json: {e}"))
    }
}
