use thiserror::Error;

#[derive(Debug, Error)]
pub enum InjectiveError {
    #[error("Sidecar error: {0}")]
    Sidecar(String),

    #[error("Registration failed: {0}")]
    RegistrationFailed(String),

    #[error("Network error: {0}")]
    Network(String),

    #[error("Config error: {0}")]
    Config(String),

    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("HTTP error: {0}")]
    Http(#[from] reqwest::Error),

    #[error("Already activated")]
    AlreadyActivated,

    #[error("Not activated")]
    NotActivated,

    #[error("Identity not found")]
    IdentityNotFound,
}
