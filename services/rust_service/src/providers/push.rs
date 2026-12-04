use crate::config::Config;
use crate::error::{ServiceError, ServiceResult};
use serde_json::Value;

const FCM_SEND: &str = "https://fcm.googleapis.com/v1/projects/{project}/messages:send";

fn is_real(value: Option<&str>) -> bool {
    match value {
        Some(v) => {
            let trimmed = v.trim();
            !trimmed.is_empty()
                && !matches!(
                    trimmed.to_lowercase().as_str(),
                    "" | "changeme" | "your-key" | "todo" | "none" | "null" | "x"
                )
        }
        None => false,
    }
}

pub async fn send(cfg: &Config, push_token: &str, title: &str, body: &str) -> ServiceResult<Value> {
    let project = cfg.get("FCM_PROJECT_ID");
    if project.is_empty() {
        return Err(ServiceError::new(
            "push:fcm is not configured: set FCM_PROJECT_ID, FIREBASE_SERVICE_ACCOUNT_FILE",
            reqwest::StatusCode::SERVICE_UNAVAILABLE,
            "push:fcm",
        ));
    }

    // The standard library has no RSA signer, so FCM v1 OAuth2 cannot be produced
    // without google-auth. Report that precisely instead of pretending.
    let _access_token = || -> ServiceResult<String> {
        Err(ServiceError::new(
            "Push needs the google-auth package to sign an FCM v1 access token. Install it with `pip install google-auth`, or leave devices registered and silent.",
            reqwest::StatusCode::NOT_IMPLEMENTED,
            "push:fcm",
        ).with_detail(serde_json::json!({"missing_dependency": "google-auth"})))
    };

    let _access = _access_token()?;

    let client = reqwest::Client::new();
    let url = FCM_SEND.replace("{project}", &project);
    let response = client
        .post(&url)
        .header("Authorization", format!("Bearer {_access}"))
        .json(&serde_json::json!({
            "message": {
                "token": push_token,
                "notification": {"title": title, "body": body},
                "data": {"source": "pulse-local"},
            }
        }))
        .send()
        .await
        .map_err(|e| {
            ServiceError::new(
                format!("FCM send unreachable: {e}"),
                reqwest::StatusCode::BAD_GATEWAY,
                "push:fcm",
            )
        })?;

    if response.status().as_u16() >= 300 {
        let status = response.status();
        let body: Value = response.json().await.unwrap_or(Value::Null);
        let message = body
            .get("error")
            .and_then(|e| e.get("message"))
            .and_then(|m| m.as_str())
            .unwrap_or("FCM rejected the message")
            .to_string();
        return Err(ServiceError::new(
            message,
            reqwest::StatusCode::BAD_GATEWAY,
            "push:fcm",
        ));
    }

    let body: Value = response.json().await.unwrap_or(Value::Null);
    Ok(serde_json::json!({
        "provider": "push:fcm",
        "sent": true,
        "name": body.get("name"),
    }))
}
