use crate::config::Config;
use crate::error::{ServiceError, ServiceResult};
use serde_json::Value;

const GRAPH: &str = "https://graph.facebook.com/v21.0";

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

pub fn verify_webhook(
    cfg: &Config,
    raw_body: &[u8],
    signature_header: &str,
) -> ServiceResult<Value> {
    let secret = cfg.get("WHATSAPP_APP_SECRET");
    if secret.is_empty() {
        return Err(ServiceError::new(
            "WHATSAPP_APP_SECRET is not set, so an inbound webhook cannot be verified. The payload was discarded rather than trusted.",
            reqwest::StatusCode::SERVICE_UNAVAILABLE,
            "whatsapp:cloud",
        ));
    }
    if !signature_matches(&secret, raw_body, signature_header) {
        return Err(ServiceError::new(
            "Webhook signature does not match the payload.",
            reqwest::StatusCode::UNAUTHORIZED,
            "whatsapp:cloud",
        ));
    }
    Ok(serde_json::json!({"verified": true}))
}

fn signature_matches(secret: &str, raw_body: &[u8], header_value: &str) -> bool {
    if header_value.is_empty() {
        return false;
    }
    let Some(supplied) = header_value.strip_prefix("sha256=") else {
        return false;
    };
    let supplied = supplied.trim().to_lowercase();
    use hmac::{Hmac, Mac};
    use sha2::Sha256;
    type HmacSha256 = Hmac<Sha256>;
    let mut mac =
        HmacSha256::new_from_slice(secret.as_bytes()).expect("HMAC can take key of any size");
    mac.update(raw_body);
    let expected = mac.finalize().into_bytes();
    let expected_hex = hex::encode(expected);
    hmac_compare(&supplied, &expected_hex)
}

fn hmac_compare(a: &str, b: &str) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut result = 0u8;
    for (x, y) in a.bytes().zip(b.bytes()) {
        result |= x ^ y;
    }
    result == 0
}

pub fn parse_inbound(payload: &Value) -> Vec<Value> {
    let mut messages = Vec::new();
    let entries = payload
        .get("entry")
        .and_then(|e| e.as_array())
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    for change in entries {
        let changes = change
            .get("changes")
            .and_then(|c| c.as_array())
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        for value in changes {
            let data = value.get("value").unwrap_or(&Value::Null);
            let contacts = data
                .get("contacts")
                .and_then(|c| c.as_array())
                .map(Vec::as_slice)
                .unwrap_or(&[]);
            let mut contact_names = serde_json::Map::new();
            for c in contacts {
                if let Some(wa_id) = c.get("wa_id").and_then(|v| v.as_str()) {
                    let name = c
                        .get("profile")
                        .and_then(|p| p.get("name"))
                        .and_then(|n| n.as_str())
                        .unwrap_or("")
                        .to_string();
                    contact_names.insert(wa_id.to_string(), Value::String(name));
                }
            }
            let meta_messages = data
                .get("messages")
                .and_then(|m| m.as_array())
                .map(Vec::as_slice)
                .unwrap_or(&[]);
            for message in meta_messages {
                let from = message
                    .get("from")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let contact_name = contact_names
                    .get(&from)
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let text = message
                    .get("text")
                    .and_then(|t| t.get("body"))
                    .and_then(|b| b.as_str())
                    .unwrap_or("")
                    .to_string();
                let interactive_text = message
                    .get("interactive")
                    .and_then(|i| i.get("list_reply"))
                    .and_then(|lr| lr.get("title"))
                    .and_then(|t| t.as_str())
                    .unwrap_or("")
                    .to_string();
                let text = if text.is_empty() {
                    interactive_text
                } else {
                    text
                };
                let message_type = message
                    .get("type")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let message_id = message
                    .get("id")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                messages.push(serde_json::json!({
                    "from": from,
                    "contact_name": contact_name,
                    "type": message_type,
                    "text": text,
                    "message_id": message_id,
                }));
            }
        }
    }
    messages
}

pub async fn send_text(cfg: &Config, to_e164: &str, body: &str) -> ServiceResult<Value> {
    let token = cfg.get("WHATSAPP_ACCESS_TOKEN");
    let phone_id = cfg.get("WHATSAPP_PHONE_NUMBER_ID");
    if token.is_empty() || phone_id.is_empty() {
        return Err(ServiceError::new(
            "whatsapp:cloud is not configured: set WHATSAPP_ACCESS_TOKEN, WHATSAPP_PHONE_NUMBER_ID",
            reqwest::StatusCode::SERVICE_UNAVAILABLE,
            "whatsapp:cloud",
        ));
    }
    let client = reqwest::Client::new();
    let url = format!("{GRAPH}/{phone_id}/messages");
    let response = client
        .post(&url)
        .header("Authorization", format!("Bearer {token}"))
        .json(&serde_json::json!({
            "messaging_product": "whatsapp",
            "to": to_e164.trim_start_matches('+'),
            "type": "text",
            "text": {"body": &body[..body.len().min(1024)]},
        }))
        .send()
        .await
        .map_err(|e| {
            ServiceError::new(
                format!("WhatsApp send unreachable: {e}"),
                reqwest::StatusCode::BAD_GATEWAY,
                "whatsapp:cloud",
            )
        })?;

    if response.status().as_u16() >= 300 {
        let status = response.status();
        let body: Value = response.json().await.unwrap_or(Value::Null);
        let message = body
            .get("error")
            .and_then(|e| e.get("message"))
            .and_then(|m| m.as_str())
            .unwrap_or("WhatsApp rejected the message")
            .to_string();
        return Err(ServiceError::new(
            message,
            reqwest::StatusCode::BAD_GATEWAY,
            "whatsapp:cloud",
        ));
    }

    let body: Value = response.json().await.unwrap_or(Value::Null);
    let message_ids = body
        .get("messages")
        .and_then(|m| m.as_array())
        .unwrap_or(&vec![])
        .iter()
        .filter_map(|m| m.get("id").and_then(|i| i.as_str()).map(|s| s.to_string()))
        .collect::<Vec<_>>();

    Ok(serde_json::json!({
        "provider": "whatsapp:cloud",
        "sent": true,
        "provider_message_ids": message_ids,
        "note": "Delivery is asynchronous; Pulse does not mark anything delivered because an API accepted a message.",
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use hmac::{Hmac, Mac};
    use sha2::Sha256;

    #[test]
    fn webhook_signature_requires_sha256_scheme_and_matches_raw_body() {
        let secret = "test-secret";
        let body = br#"{"entry":[]}"#;
        let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).unwrap();
        mac.update(body);
        let signature = format!("sha256={}", hex::encode(mac.finalize().into_bytes()));

        assert!(signature_matches(secret, body, &signature));
        assert!(!signature_matches(
            secret,
            body,
            &signature.replace("sha256=", "sha1=")
        ));
        assert!(!signature_matches(secret, b"{\"entry\": [ ]}", &signature));
    }
}
