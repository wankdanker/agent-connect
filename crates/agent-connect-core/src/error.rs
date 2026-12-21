//! Errors carry the stable `error.code` strings that clients see.

/// A broker error. [`Error::code`] and [`Error::status`] give its wire form.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("unauthorized")]
    Unauthorized,
    /// `forbidden`, `join_required`, `local_accounts_disabled`, ...
    #[error("{0}")]
    Forbidden(&'static str),
    #[error("not_found")]
    NotFound,
    /// `inactive`, `closed`, `conflict`, `binding_conflict`, `duplicate_progress`, `exists`, ...
    #[error("{0}")]
    Conflict(&'static str),
    /// `invalid_input`, `invalid_cursor`, `invalid_invitation`, `participants_full`, `already_member`, `quota`, ...
    #[error("{0}")]
    Invalid(&'static str),
    /// `invalid_input`, naming the field that was rejected.
    #[error("invalid_input")]
    Field(&'static str),
    #[error("rate_limit")]
    RateLimited,
    #[error("database: {0}")]
    Db(#[from] rusqlite::Error),
    #[error("{0}")]
    Internal(String),
}

pub type Result<T, E = Error> = std::result::Result<T, E>;

impl Error {
    /// The `error.code` value.
    pub fn code(&self) -> &str {
        match self {
            Error::Unauthorized => "unauthorized",
            Error::Forbidden(c) | Error::Conflict(c) | Error::Invalid(c) => c,
            Error::Field(_) => "invalid_input",
            Error::NotFound => "not_found",
            Error::RateLimited => "rate_limit",
            Error::Db(_) | Error::Internal(_) => "internal",
        }
    }

    /// The HTTP status.
    pub fn status(&self) -> u16 {
        match self {
            Error::Unauthorized => 401,
            Error::Forbidden(_) => 403,
            Error::NotFound => 404,
            Error::Conflict(_) => 409,
            Error::Invalid(_) | Error::Field(_) => 400,
            Error::RateLimited => 429,
            Error::Db(_) | Error::Internal(_) => 500,
        }
    }

    /// The rejected field, for `invalid_input` errors that know it.
    pub fn field(&self) -> Option<&'static str> {
        match self {
            Error::Field(f) => Some(f),
            _ => None,
        }
    }

    /// Whether this is a server-side failure rather than a rejected request.
    pub fn is_internal(&self) -> bool {
        matches!(self, Error::Db(_) | Error::Internal(_))
    }
}

/// The most common rejection.
pub fn invalid() -> Error {
    Error::Invalid("invalid_input")
}

/// Return `err` unless `cond` holds.
#[macro_export]
macro_rules! ensure {
    ($cond:expr, $err:expr) => {
        if !$cond {
            return Err($err);
        }
    };
}
