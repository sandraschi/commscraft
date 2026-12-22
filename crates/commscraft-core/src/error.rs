use thiserror::Error;

pub type CommsResult<T> = Result<T, CommsError>;

#[derive(Debug, Error)]
pub enum CommsError {
    #[error("invalid input: {0}")]
    InvalidInput(String),

    #[error("adapter not configured: {0}")]
    NotConfigured(String),

    #[error("target not allowed by allowlist: {0}")]
    NotAllowed(String),

    #[error("not found: {0}")]
    NotFound(String),

    #[error("not_implemented: {0}")]
    NotImplemented(String),

    #[error("rate limited: {0}")]
    RateLimited(String),

    #[error("http error: {0}")]
    Http(String),

    #[error("websocket error: {0}")]
    WebSocket(String),

    #[error("database error: {0}")]
    Database(String),

    #[error("subprocess error: {0}")]
    Subprocess(String),

    #[error("io error: {0}")]
    Io(String),

    #[error("serialization error: {0}")]
    Serde(String),
}

impl CommsError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::InvalidInput(_) => "invalid_input",
            Self::NotConfigured(_) => "not_configured",
            Self::NotAllowed(_) => "not_allowed",
            Self::NotFound(_) => "not_found",
            Self::NotImplemented(_) => "not_implemented",
            Self::RateLimited(_) => "rate_limited",
            Self::Http(_) => "http_error",
            Self::WebSocket(_) => "ws_error",
            Self::Database(_) => "database_error",
            Self::Subprocess(_) => "subprocess_error",
            Self::Io(_) => "io_error",
            Self::Serde(_) => "serde_error",
        }
    }
}

impl From<rusqlite::Error> for CommsError {
    fn from(value: rusqlite::Error) -> Self {
        Self::Database(value.to_string())
    }
}

impl From<reqwest::Error> for CommsError {
    fn from(value: reqwest::Error) -> Self {
        // Telegram bot tokens and webhook secrets are part of the URL.
        Self::Http(value.without_url().to_string())
    }
}

impl From<serde_json::Error> for CommsError {
    fn from(value: serde_json::Error) -> Self {
        Self::Serde(value.to_string())
    }
}

impl From<std::io::Error> for CommsError {
    fn from(value: std::io::Error) -> Self {
        Self::Io(value.to_string())
    }
}
