use axum::{
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use serde_json::Value;
use std::fmt;

#[derive(Debug)]
pub struct ServiceError {
    pub message: String,
    pub status: StatusCode,
    pub source: String,
    pub detail: Option<Value>,
}

impl ServiceError {
    pub fn new(message: impl Into<String>, status: StatusCode, source: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            status,
            source: source.into(),
            detail: None,
        }
    }

    pub fn with_detail(mut self, detail: Value) -> Self {
        self.detail = Some(detail);
        self
    }

    pub fn to_body(&self) -> Value {
        let mut body = serde_json::json!({
            "error": {
                "message": self.message,
                "status": self.status.as_u16(),
                "source": self.source,
            }
        });
        if let Some(detail) = &self.detail {
            if let Some(obj) = body.get_mut("error").and_then(|o| o.as_object_mut()) {
                obj.insert("detail".to_string(), detail.clone());
            }
        }
        body
    }
}

impl fmt::Display for ServiceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} (status {}, source {})",
            self.message, self.status, self.source
        )
    }
}

impl std::error::Error for ServiceError {}

impl IntoResponse for ServiceError {
    fn into_response(self) -> Response {
        (self.status, Json(self.to_body())).into_response()
    }
}

impl From<std::io::Error> for ServiceError {
    fn from(error: std::io::Error) -> Self {
        ServiceError::new(
            format!("I/O error: {error}"),
            StatusCode::INTERNAL_SERVER_ERROR,
            "pulse",
        )
    }
}

impl From<serde_json::Error> for ServiceError {
    fn from(error: serde_json::Error) -> Self {
        ServiceError::new(
            format!("JSON error: {error}"),
            StatusCode::BAD_REQUEST,
            "pulse",
        )
    }
}

impl From<reqwest::Error> for ServiceError {
    fn from(error: reqwest::Error) -> Self {
        let status = if error.is_timeout() {
            StatusCode::BAD_GATEWAY
        } else if error.is_connect() {
            StatusCode::BAD_GATEWAY
        } else {
            StatusCode::BAD_GATEWAY
        };
        ServiceError::new(
            format!("Upstream request failed: {error}"),
            status,
            "upstream",
        )
    }
}

pub type ServiceResult<T> = Result<T, ServiceError>;
