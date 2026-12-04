use crate::config::Config;
use crate::error::ServiceError;
use crate::error::ServiceResult;
use reqwest::header::{HeaderMap, AUTHORIZATION, CONTENT_TYPE};
use serde_json::Value;
use std::sync::Arc;

pub struct Supabase {
    cfg: Arc<Config>,
    client: reqwest::Client,
}

impl Supabase {
    pub fn new(cfg: Arc<Config>) -> Self {
        Self {
            cfg,
            client: reqwest::Client::new(),
        }
    }

    pub fn configured(&self) -> bool {
        !self.cfg.supabase_url().is_empty() && self.cfg.has("SUPABASE_ANON_KEY")
    }

    fn headers(&self, token: Option<&str>, service: bool) -> HeaderMap {
        let mut headers = HeaderMap::new();
        let key = if service && !self.cfg.service_role_key().is_empty() {
            self.cfg.service_role_key()
        } else {
            self.cfg.anon_key()
        };
        headers.insert(CONTENT_TYPE, "application/json".parse().unwrap());
        headers.insert(
            AUTHORIZATION,
            format!("Bearer {}", token.unwrap_or(&key)).parse().unwrap(),
        );
        headers.insert("apikey", key.parse().unwrap());
        headers
    }

    fn require_token(&self, token: Option<&str>) -> ServiceResult<String> {
        token
            .map(|t| t.to_string())
            .ok_or_else(|| {
                ServiceError::new(
                    "Sign in first: this request needs your access token so row-level security can decide what you may see.",
                    reqwest::StatusCode::UNAUTHORIZED,
                    "supabase",
                )
            })
    }

    pub async fn rpc(
        &self,
        name: &str,
        payload: &Value,
        token: Option<&str>,
        service: bool,
    ) -> ServiceResult<Value> {
        let url = format!("{}/rest/v1/rpc/{}", self.cfg.supabase_url(), name);
        let response = self
            .client
            .post(&url)
            .headers(self.headers(token, service))
            .json(payload)
            .send()
            .await
            .map_err(|e| {
                ServiceError::new(
                    format!("Supabase RPC {name} unreachable: {e}"),
                    reqwest::StatusCode::BAD_GATEWAY,
                    "supabase",
                )
            })?;

        let status = response.status();
        let body: Value = response.json().await.unwrap_or(Value::Null);

        if status.is_success() {
            Ok(body)
        } else {
            let message = body
                .get("error")
                .and_then(|e| e.get("message"))
                .and_then(|m| m.as_str())
                .unwrap_or("Supabase refused the request")
                .to_string();
            Err(ServiceError::new(message, status, "supabase"))
        }
    }

    pub async fn select(
        &self,
        table: &str,
        query: &str,
        token: Option<&str>,
        service: bool,
    ) -> ServiceResult<Value> {
        let url = format!("{}/rest/v1/{}?{}", self.cfg.supabase_url(), table, query);
        let response = self
            .client
            .get(&url)
            .headers(self.headers(token, service))
            .send()
            .await
            .map_err(|e| {
                ServiceError::new(
                    format!("Supabase select {table} unreachable: {e}"),
                    reqwest::StatusCode::BAD_GATEWAY,
                    "supabase",
                )
            })?;

        let status = response.status();
        let body: Value = response.json().await.unwrap_or(Value::Null);

        if status.is_success() {
            Ok(body)
        } else {
            let message = body
                .get("error")
                .and_then(|e| e.get("message"))
                .and_then(|m| m.as_str())
                .unwrap_or("Supabase refused the request")
                .to_string();
            Err(ServiceError::new(message, status, "supabase"))
        }
    }

    pub async fn insert_row(
        &self,
        table: &str,
        payload: &Value,
        token: Option<&str>,
    ) -> ServiceResult<Value> {
        let url = format!("{}/rest/v1/{}", self.cfg.supabase_url(), table);
        let response = self
            .client
            .post(&url)
            .headers(self.headers(token, false))
            .header("Prefer", "return=representation")
            .json(payload)
            .send()
            .await
            .map_err(|e| {
                ServiceError::new(
                    format!("Supabase insert {table} unreachable: {e}"),
                    reqwest::StatusCode::BAD_GATEWAY,
                    "supabase",
                )
            })?;

        let status = response.status();
        let body: Value = response.json().await.unwrap_or(Value::Null);

        if status.is_success() {
            Ok(body)
        } else {
            let message = body
                .get("error")
                .and_then(|e| e.get("message"))
                .and_then(|m| m.as_str())
                .unwrap_or("Supabase refused the request")
                .to_string();
            Err(ServiceError::new(message, status, "supabase"))
        }
    }

    pub async fn patch_row(
        &self,
        table: &str,
        filter_query: &str,
        payload: &Value,
        token: Option<&str>,
    ) -> ServiceResult<Value> {
        let url = format!(
            "{}/rest/v1/{}?{}",
            self.cfg.supabase_url(),
            table,
            filter_query
        );
        let response = self
            .client
            .patch(&url)
            .headers(self.headers(token, false))
            .header("Prefer", "return=representation")
            .json(payload)
            .send()
            .await
            .map_err(|e| {
                ServiceError::new(
                    format!("Supabase patch {table} unreachable: {e}"),
                    reqwest::StatusCode::BAD_GATEWAY,
                    "supabase",
                )
            })?;

        let status = response.status();
        let body: Value = response.json().await.unwrap_or(Value::Null);

        if status.is_success() {
            Ok(body)
        } else {
            let message = body
                .get("error")
                .and_then(|e| e.get("message"))
                .and_then(|m| m.as_str())
                .unwrap_or("Supabase refused the request")
                .to_string();
            Err(ServiceError::new(message, status, "supabase"))
        }
    }

    pub async fn sign_in(&self, email: &str, password: &str) -> ServiceResult<Value> {
        let url = format!(
            "{}/auth/v1/token?grant_type=password",
            self.cfg.supabase_url()
        );
        let response = self
            .client
            .post(&url)
            .headers(self.headers(None, false))
            .json(&serde_json::json!({"email": email, "password": password}))
            .send()
            .await
            .map_err(|e| {
                ServiceError::new(
                    format!("Supabase sign-in unreachable: {e}"),
                    reqwest::StatusCode::BAD_GATEWAY,
                    "supabase-auth",
                )
            })?;

        let status = response.status();
        let body: Value = response.json().await.unwrap_or(Value::Null);

        if status.is_success() && body.get("access_token").is_some() {
            Ok(serde_json::json!({
                "access_token": body.get("access_token"),
                "refresh_token": body.get("refresh_token"),
                "expires_in": body.get("expires_in"),
                "user_id": body.get("user").and_then(|u| u.get("id")),
                "email": body.get("user").and_then(|u| u.get("email")),
            }))
        } else {
            let message = body
                .get("error")
                .and_then(|e| e.get("message"))
                .and_then(|m| m.as_str())
                .unwrap_or("Sign-in was rejected")
                .to_string();
            Err(ServiceError::new(
                message,
                reqwest::StatusCode::UNAUTHORIZED,
                "supabase-auth",
            ))
        }
    }

    pub async fn sign_up(&self, email: &str, password: &str) -> ServiceResult<Value> {
        let url = format!("{}/auth/v1/signup", self.cfg.supabase_url());
        let response = self
            .client
            .post(&url)
            .headers(self.headers(None, false))
            .json(&serde_json::json!({"email": email, "password": password}))
            .send()
            .await
            .map_err(|e| {
                ServiceError::new(
                    format!("Supabase sign-up unreachable: {e}"),
                    reqwest::StatusCode::BAD_GATEWAY,
                    "supabase-auth",
                )
            })?;

        let status = response.status();
        let body: Value = response.json().await.unwrap_or(Value::Null);

        if status.is_success() && body.get("access_token").is_some() {
            Ok(serde_json::json!({
                "access_token": body.get("access_token"),
                "refresh_token": body.get("refresh_token"),
                "user_id": body.get("user").and_then(|u| u.get("id")),
                "email": body.get("user").and_then(|u| u.get("email")),
                "needs_confirmation": false,
            }))
        } else if status.is_success() {
            Ok(serde_json::json!({
                "access_token": None::<String>,
                "user_id": body.get("user").and_then(|u| u.get("id")),
                "email": body.get("user").and_then(|u| u.get("email")),
                "needs_confirmation": true,
                "note": "The project requires email confirmation: verify the message, then sign in.",
            }))
        } else {
            let message = body
                .get("error")
                .and_then(|e| e.get("message"))
                .and_then(|m| m.as_str())
                .unwrap_or("Sign-up was rejected")
                .to_string();
            Err(ServiceError::new(
                message,
                reqwest::StatusCode::BAD_REQUEST,
                "supabase-auth",
            ))
        }
    }

    pub async fn exchange_code_for_session(&self, code: &str) -> ServiceResult<Value> {
        let url = format!("{}/auth/v1/token?grant_type=pkce", self.cfg.supabase_url());
        let response = self
            .client
            .post(&url)
            .headers(self.headers(None, false))
            .json(&serde_json::json!({"auth_code": code}))
            .send()
            .await
            .map_err(|e| {
                ServiceError::new(
                    format!("Supabase OAuth callback unreachable: {e}"),
                    reqwest::StatusCode::BAD_GATEWAY,
                    "supabase-auth",
                )
            })?;

        let status = response.status();
        let body: Value = response.json().await.unwrap_or(Value::Null);

        if status.is_success() {
            Ok(body)
        } else {
            let message = body
                .get("error")
                .and_then(|e| e.get("message"))
                .and_then(|m| m.as_str())
                .unwrap_or("OAuth exchange failed")
                .to_string();
            Err(ServiceError::new(
                message,
                reqwest::StatusCode::BAD_REQUEST,
                "supabase-auth",
            ))
        }
    }

    pub async fn upload_logo(
        &self,
        business_id: &str,
        filename: &str,
        content_type: &str,
        data: &[u8],
        token: &str,
    ) -> ServiceResult<String> {
        if data.is_empty() {
            return Err(ServiceError::new(
                "The uploaded file was empty.",
                reqwest::StatusCode::BAD_REQUEST,
                "storage",
            ));
        }
        if data.len() > 524_288 {
            return Err(ServiceError::new(
                "That image is larger than 512 kB. Export a smaller logo.",
                reqwest::StatusCode::PAYLOAD_TOO_LARGE,
                "storage",
            ));
        }
        let ext = match content_type.trim().to_lowercase().as_str() {
            "image/png" => ".png",
            "image/jpeg" | "image/jpg" => ".jpg",
            "image/webp" => ".webp",
            _ => {
                return Err(ServiceError::new(
                    "Logos must be PNG, JPEG or WebP.",
                    reqwest::StatusCode::UNSUPPORTED_MEDIA_TYPE,
                    "storage",
                ))
            }
        };

        let key = format!(
            "{business_id}/{}.{}",
            uuid::Uuid::new_v4(),
            ext.trim_start_matches('.')
        );
        let url = format!(
            "{}/storage/v1/object/business-logos/{key}",
            self.cfg.supabase_url()
        );
        let response = self
            .client
            .post(&url)
            .header("apikey", &self.cfg.anon_key())
            .header(AUTHORIZATION, format!("Bearer {token}"))
            .header(CONTENT_TYPE, content_type)
            .header("x-upsert", "false")
            .body(data.to_vec())
            .send()
            .await
            .map_err(|e| {
                ServiceError::new(
                    format!("Supabase storage upload unreachable: {e}"),
                    reqwest::StatusCode::BAD_GATEWAY,
                    "supabase-storage",
                )
            })?;

        if response.status().is_success() {
            Ok(key)
        } else {
            let status = response.status();
            let body: Value = response.json().await.unwrap_or(Value::Null);
            let message = body
                .get("error")
                .and_then(|e| e.get("message"))
                .and_then(|m| m.as_str())
                .unwrap_or("The logo could not be stored")
                .to_string();
            Err(ServiceError::new(message, status, "supabase-storage"))
        }
    }

    pub fn storage_public_url(&self, key: &str) -> String {
        format!(
            "{}/storage/v1/object/public/business-logos/{key}",
            self.cfg.supabase_url()
        )
    }
}
