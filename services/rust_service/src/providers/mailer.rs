use crate::config::Config;
use crate::error::{ServiceError, ServiceResult};
use serde_json::Value;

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

pub async fn send_invitation(
    cfg: &Config,
    to_email: &str,
    code: &str,
    business_name: &str,
    role: &str,
    inviter: &str,
) -> ServiceResult<Value> {
    let host = cfg.get("SMTP_HOST");
    let username = cfg.get("SMTP_USERNAME");
    let password = cfg.get("SMTP_PASSWORD");
    let sender = cfg.get("MAIL_FROM");
    if host.is_empty() || username.is_empty() || password.is_empty() || sender.is_empty() {
        return Err(ServiceError::new(
            "mail:smtp is not configured: set SMTP_HOST, SMTP_USERNAME, SMTP_PASSWORD, MAIL_FROM",
            reqwest::StatusCode::SERVICE_UNAVAILABLE,
            "mail:smtp",
        ));
    }

    let base = cfg.get("MAIL_INVITE_URL");
    let base = if base.is_empty() {
        "http://127.0.0.1:8000/#join".to_string()
    } else {
        base
    };
    let link = format!("{base}?code={code}");

    // The standard library has no SMTP client. Report the missing dependency
    // precisely instead of pretending to send mail.
    return Err(ServiceError::new(
        "SMTP delivery needs an SMTP client crate. Add one to Cargo.toml, or leave invitations as manual hand-off.",
        reqwest::StatusCode::NOT_IMPLEMENTED,
        "mail:smtp",
    ).with_detail(serde_json::json!({
        "delivered_to": to_email,
        "code_still_valid": true,
        "code": code,
        "note": "Invitation code remains valid in the database regardless of this message.",
    })));
}
