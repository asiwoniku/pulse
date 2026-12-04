use crate::config::Config;
use crate::error::{ServiceError, ServiceResult};
use serde_json::Value;

const PAYSTACK_VERIFY: &str = "https://api.paystack.co/transaction/verify/{reference}";
const FLUTTERWAVE_VERIFY: &str = "https://api.flutterwave.com/v3/transactions/{txn}/verify";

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

pub async fn verify(cfg: &Config, reference: &str, transaction_id: &str) -> ServiceResult<Value> {
    let provider = cfg.get("PAYMENTS_PROVIDER").to_lowercase();

    if provider == "paystack" {
        let secret = cfg.get("PAYSTACK_SECRET_KEY");
        if secret.is_empty() {
            return Err(ServiceError::new(
                "payments:paystack is not configured: set PAYSTACK_SECRET_KEY",
                reqwest::StatusCode::SERVICE_UNAVAILABLE,
                "payments:paystack",
            ));
        }
        if reference.is_empty() {
            return Err(ServiceError::new(
                "A Paystack reference is required.",
                reqwest::StatusCode::BAD_REQUEST,
                "payments:paystack",
            ));
        }
        let url = PAYSTACK_VERIFY.replace("{reference}", reference);
        let client = reqwest::Client::new();
        let response = client
            .get(&url)
            .header("Authorization", format!("Bearer {secret}"))
            .send()
            .await
            .map_err(|e| {
                ServiceError::new(
                    format!("Paystack verify unreachable: {e}"),
                    reqwest::StatusCode::BAD_GATEWAY,
                    "payments:paystack",
                )
            })?;

        let status = response.status();
        let body: Value = response.json().await.unwrap_or(Value::Null);
        let empty = serde_json::Map::new();
        let data = body
            .get("data")
            .and_then(|d| d.as_object())
            .unwrap_or(&empty);

        Ok(serde_json::json!({
            "provider": "paystack",
            "reference": reference,
            "provider_status": data.get("status"),
            "amount": data.get("amount"),
            "currency": data.get("currency"),
            "customer_email": data.get("customer").and_then(|c| c.get("email")),
            "verified_http_status": status.as_u16(),
            "note": "Informational. This does not move payment_status. A staff member records a payment by updating orders.payment_status, which guard_order_columns() (0013) and the orders_update_staff_or_driver policy (0015) decide.",
        }))
    } else if provider == "flutterwave" {
        let secret = cfg.get("FLUTTERWAVE_SECRET_KEY");
        if secret.is_empty() {
            return Err(ServiceError::new(
                "payments:flutterwave is not configured: set FLUTTERWAVE_SECRET_KEY",
                reqwest::StatusCode::SERVICE_UNAVAILABLE,
                "payments:flutterwave",
            ));
        }
        if transaction_id.is_empty() {
            return Err(ServiceError::new(
                "A Flutterwave transaction id is required.",
                reqwest::StatusCode::BAD_REQUEST,
                "payments:flutterwave",
            ));
        }
        let url = FLUTTERWAVE_VERIFY.replace("{txn}", transaction_id);
        let client = reqwest::Client::new();
        let response = client
            .get(&url)
            .header("Authorization", format!("Bearer {secret}"))
            .send()
            .await
            .map_err(|e| {
                ServiceError::new(
                    format!("Flutterwave verify unreachable: {e}"),
                    reqwest::StatusCode::BAD_GATEWAY,
                    "payments:flutterwave",
                )
            })?;

        let status = response.status();
        let body: Value = response.json().await.unwrap_or(Value::Null);
        let empty = serde_json::Map::new();
        let data = body
            .get("data")
            .and_then(|d| d.as_object())
            .unwrap_or(&empty);

        Ok(serde_json::json!({
            "provider": "flutterwave",
            "transaction_id": transaction_id,
            "provider_status": data.get("status"),
            "amount": data.get("amount"),
            "currency": data.get("currency"),
            "verified_http_status": status.as_u16(),
            "note": "Informational. This does not move payment_status. A staff member records a payment by updating orders.payment_status, which guard_order_columns() (0013) and the orders_update_staff_or_driver policy (0015) decide.",
        }))
    } else {
        Err(ServiceError::new(
            "No payment provider is configured, so a payment claim cannot be verified. Set PAYMENTS_PROVIDER plus PAYSTACK_SECRET_KEY or FLUTTERWAVE_SECRET_KEY. Until then payment_status stays pending_confirmation, which is the truth.",
            reqwest::StatusCode::SERVICE_UNAVAILABLE,
            "payments",
        ).with_detail(serde_json::json!({
            "reference": if reference.is_empty() { None } else { Some(reference) },
            "provider": if provider.is_empty() { None } else { Some(provider) },
            "attempted": false,
        })))
    }
}
