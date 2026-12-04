use crate::config::Config;
use crate::database::Database;
use crate::error::{ServiceError, ServiceResult};
use crate::supabase::Supabase;
use axum::{
    body::Bytes,
    extract::{Path, Query, State},
    http::{header::AUTHORIZATION, HeaderMap, Request, StatusCode},
    middleware::Next,
    response::{Json, Response},
    routing::get,
    Router,
};
use serde_json::{Map, Value};
use std::collections::HashMap;
use std::sync::Arc;

tokio::task_local! {
    static REQUEST_BEARER_TOKEN: Option<String>;
}

use crate::providers::{mailer, maps, payments, push, whatsapp, whatsapp_cloud};

pub struct AppState {
    pub config: Arc<Config>,
    pub database: Option<Database>,
}

pub fn routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/api/health", get(health))
        .route("/api/status", get(status))
        .route(
            "/api/graph/transitions",
            axum::routing::post(graph_transitions),
        )
        .route("/api/imports/whatsapp", axum::routing::post(parse_whatsapp))
        .route("/api/geo/geocode", axum::routing::post(geo_geocode))
        .route("/api/geo/suggest", axum::routing::post(geo_suggest))
        .route("/api/geo/route", axum::routing::post(geo_route))
        .route("/api/maps/search", get(maps_search))
        .route("/api/maps/reverse", get(maps_reverse))
        .route("/api/maps/route", axum::routing::post(maps_route))
        .route(
            "/api/maps/serviceability",
            axum::routing::post(maps_serviceability),
        )
        .route("/api/payments/verify", axum::routing::post(payments_verify))
        .route(
            "/api/messaging/whatsapp",
            axum::routing::post(messaging_whatsapp),
        )
        .route("/api/messaging/push", axum::routing::post(messaging_push))
        .route(
            "/api/webhooks/whatsapp",
            axum::routing::post(whatsapp_webhook),
        )
        .route("/api/auth/signin", axum::routing::post(auth_signin))
        .route(
            "/api/auth/oauth/{provider}",
            axum::routing::post(oauth_start),
        )
        .route(
            "/api/auth/oauth/callback",
            axum::routing::post(oauth_callback),
        )
        .route("/api/auth/signup", axum::routing::post(auth_signup))
        .route("/api/businesses", get(businesses_list))
        .route("/api/board", get(board))
        .route("/api/orders", get(orders_list))
        .route("/api/businesses/{business_id}/members", get(members_list))
        .route("/api/moving-requests", get(moving_requests_list))
        .route(
            "/api/moving-requests",
            axum::routing::post(moving_request_create),
        )
        .route("/api/payment-attempts", get(payment_attempts_list))
        .route("/api/notifications", get(notifications_list))
        .route("/api/audit-logs", get(audit_logs_list))
        .route("/api/order-feedback", get(order_feedback_list))
        .route("/api/documents", get(documents_list))
        .route(
            "/api/businesses/{business_id}",
            axum::routing::any(patch_business),
        )
        .route("/api/drivers", get(drivers_list))
        .route("/api/customers", get(customers_list))
        .route("/api/vehicles", get(vehicles_list))
        .route("/api/vehicles", axum::routing::post(vehicle_create))
        .route("/api/carriers", get(carriers_list))
        .route("/api/offers", get(offers_list))
        .route("/api/shipments", get(shipments_list))
        .route("/api/shipments/{shipment_id}", get(shipment_detail))
        .route("/api/orders/{order_id}", get(order_detail))
        .route("/api/rpc/{name}", axum::routing::post(rpc_forward))
        .route(
            "/api/businesses/{business_id}/logo",
            axum::routing::post(business_logo),
        )
        .route("/api/drivers", axum::routing::post(issue_driver))
        .route("/api/orders/{order_id}", axum::routing::patch(patch_order))
        .route("/api/mail/invitation", axum::routing::post(mail_invitation))
        .layer(axum::middleware::from_fn(request_token_context))
}

async fn request_token_context(request: Request<axum::body::Body>, next: Next) -> Response {
    let token = request
        .headers()
        .get(AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(parse_bearer_token);
    REQUEST_BEARER_TOKEN.scope(token, next.run(request)).await
}

fn parse_bearer_token(header: &str) -> Option<String> {
    let mut parts = header.split_whitespace();
    let scheme = parts.next()?;
    let token = parts.next()?;
    if scheme.eq_ignore_ascii_case("bearer") && parts.next().is_none() {
        Some(token.to_string())
    } else {
        None
    }
}

async fn health(State(state): State<Arc<AppState>>) -> Json<Value> {
    Json(serde_json::json!({
        "ok": true,
        "supabase": state.config.supabase_url(),
    }))
}

async fn status(State(state): State<Arc<AppState>>) -> Json<Value> {
    let mut status = state.config.public_status();
    if let Some(obj) = status.as_object_mut() {
        obj.insert(
            "transitions".to_string(),
            serde_json::json!({
                "source": "mirror of migration 0006 / order_transition_edges()",
                "authority": "Postgres guard_order_status_change()",
                "edges": MIRROR_EDGES,
                "driver_stages": DRIVER_STAGES,
            }),
        );
        obj.insert(
            "allowed_rpc".to_string(),
            serde_json::json!(ALLOWED_RPC.iter().collect::<Vec<_>>()),
        );
        obj.insert(
            "patchable_columns".to_string(),
            serde_json::json!(PATCHABLE_COLUMNS.iter().collect::<Vec<_>>()),
        );
    }
    Json(status)
}

async fn graph_transitions(State(state): State<Arc<AppState>>) -> ServiceResult<Json<Value>> {
    let db = Supabase::new(state.config.clone());
    match db
        .rpc("order_transition_edges", &Value::Null, None, false)
        .await
    {
        Ok(rows) => {
            let mut edges = HashMap::new();
            if let Some(arr) = rows.as_array() {
                for row in arr {
                    let from = row
                        .get("from_status")
                        .and_then(|v| v.as_str())
                        .unwrap_or("");
                    let to = row.get("to_status").and_then(|v| v.as_str()).unwrap_or("");
                    edges
                        .entry(from.to_string())
                        .or_insert_with(Vec::new)
                        .push(Value::String(to.to_string()));
                }
            }
            Ok(Json(serde_json::json!({
                "source": "order_transition_edges()",
                "edges": edges,
            })))
        }
        Err(e) => Ok(Json(serde_json::json!({
            "source": "mirror (function not reachable for this caller)",
            "edges": MIRROR_EDGES,
            "why": e.message,
        }))),
    }
}

async fn parse_whatsapp(
    State(_state): State<Arc<AppState>>,
    axum::extract::Json(body): axum::extract::Json<Value>,
) -> Json<Value> {
    let text = body.get("text").and_then(|v| v.as_str()).unwrap_or("");
    let default_phone = body.get("default_phone").and_then(|v| v.as_str());
    Json(whatsapp::parse(text, default_phone))
}

async fn geo_geocode(
    State(state): State<Arc<AppState>>,
    axum::extract::Json(body): axum::extract::Json<Value>,
) -> ServiceResult<Json<Value>> {
    let text = body.get("text").and_then(|v| v.as_str()).unwrap_or("");
    let result = maps::geocode(&state.config, text).await?;
    Ok(Json(result))
}

async fn geo_suggest(
    State(state): State<Arc<AppState>>,
    axum::extract::Json(body): axum::extract::Json<Value>,
) -> ServiceResult<Json<Value>> {
    let text = body.get("text").and_then(|v| v.as_str()).unwrap_or("");
    let raw_limit = body.get("limit").and_then(|v| v.as_u64()).unwrap_or(8);
    let limit = raw_limit.clamp(1, 10) as usize;
    let result = maps::suggest(&state.config, text, limit).await?;
    Ok(Json(result))
}

async fn geo_route(
    State(state): State<Arc<AppState>>,
    axum::extract::Json(body): axum::extract::Json<Value>,
) -> ServiceResult<Json<Value>> {
    let origin = body.get("origin").and_then(|v| v.as_str()).unwrap_or("");
    let destination = body
        .get("destination")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    if origin.is_empty() || destination.is_empty() {
        return Err(ServiceError::new(
            "Send origin and destination as address strings; each is geocoded first.",
            StatusCode::BAD_REQUEST,
            "maps",
        ));
    }
    let origin_point = maps::geocode(&state.config, origin).await?;
    let destination_point = maps::geocode(&state.config, destination).await?;
    let route_result = maps::route(&state.config, &origin_point, &destination_point).await?;
    let mut result = route_result.as_object().cloned().ok_or_else(|| {
        ServiceError::new(
            "The route provider returned an invalid response.",
            StatusCode::BAD_GATEWAY,
            "maps",
        )
    })?;
    result.insert("origin".to_string(), origin_point);
    result.insert("destination".to_string(), destination_point);
    Ok(Json(Value::Object(result)))
}

async fn maps_search(
    Query(params): Query<HashMap<String, String>>,
    State(state): State<Arc<AppState>>,
) -> ServiceResult<Json<Value>> {
    let q = params.get("q").map(|s| s.trim()).unwrap_or("").to_string();
    if q.len() < 3 {
        return Ok(Json(serde_json::json!({
            "results": [],
            "note": "Type at least 3 characters to search.",
            "provider": state.config.maps_provider(),
        })));
    }
    let limit: usize = params
        .get("limit")
        .and_then(|v| v.parse().ok())
        .unwrap_or(8)
        .clamp(1, 25);
    let provider_result = maps::suggest(&state.config, &q, limit).await?;
    let candidates = provider_result
        .get("candidates")
        .and_then(|v| v.as_array())
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let results: Vec<Value> = candidates
        .iter()
        .filter_map(|c| {
            let lat = c.get("lat")?.as_f64()?;
            let lng = c.get("lng")?.as_f64()?;
            Some(serde_json::json!({
                "id": format!("{}:{}:{}", c.get("provider").and_then(|v| v.as_str()).unwrap_or("osm"), lat, lng),
                "label": c.get("label").and_then(|v| v.as_str()).unwrap_or(&q),
                "latitude": lat,
                "longitude": lng,
                "source": c.get("provider").and_then(|v| v.as_str()).unwrap_or("osm"),
                "confidence": None::<f64>,
                "metadata": {"kind": c.get("kind").and_then(|v| v.as_str()).unwrap_or("place")},
            }))
        })
        .collect();
    Ok(Json(serde_json::json!({
        "results": results,
        "note": provider_result.get("note"),
        "provider": provider_result.get("provider").unwrap_or(&Value::String("osm".to_string())),
    })))
}

async fn maps_reverse(
    Query(params): Query<HashMap<String, String>>,
    State(state): State<Arc<AppState>>,
) -> ServiceResult<Json<Value>> {
    let lat_raw = params.get("lat").map(|s| s.as_str()).unwrap_or("");
    let lng_raw = params.get("lng").map(|s| s.as_str()).unwrap_or("");
    let lat: f64 = lat_raw.parse().map_err(|_| {
        ServiceError::new(
            "lat and lng must be valid numbers.",
            StatusCode::BAD_REQUEST,
            "maps",
        )
    })?;
    let lng: f64 = lng_raw.parse().map_err(|_| {
        ServiceError::new(
            "lat and lng must be valid numbers.",
            StatusCode::BAD_REQUEST,
            "maps",
        )
    })?;
    if !(-90.0..=90.0).contains(&lat) || !(-180.0..=180.0).contains(&lng) {
        return Err(ServiceError::new(
            "Coordinate out of range.",
            StatusCode::BAD_REQUEST,
            "maps",
        ));
    }
    let result = maps::reverse(&state.config, lat, lng).await?;
    Ok(Json(serde_json::json!({
        "label": result.get("label").and_then(|v| v.as_str()).unwrap_or(&format!("{lat:.5}, {lng:.5}")),
        "latitude": result.get("latitude").cloned().unwrap_or_else(|| serde_json::json!(lat)),
        "longitude": result.get("longitude").cloned().unwrap_or_else(|| serde_json::json!(lng)),
        "source": result.get("provider").and_then(|v| v.as_str()).unwrap_or("osm"),
        "components": result.get("components").unwrap_or(&Value::Null),
        "confidence": result.get("confidence"),
    })))
}

async fn maps_route(
    State(state): State<Arc<AppState>>,
    axum::extract::Json(body): axum::extract::Json<Value>,
) -> ServiceResult<Json<Value>> {
    let origin = body
        .get("origin")
        .and_then(|v| v.as_object())
        .cloned()
        .unwrap_or_default();
    let destination = body
        .get("destination")
        .and_then(|v| v.as_object())
        .cloned()
        .unwrap_or_default();
    let profile = body
        .get("profile")
        .and_then(|v| v.as_str())
        .unwrap_or("motorcycle")
        .to_string();

    let origin_lat = origin
        .get("latitude")
        .and_then(|v| v.as_f64())
        .ok_or_else(|| {
            ServiceError::new(
                "origin and destination must each have latitude and longitude numbers.",
                StatusCode::BAD_REQUEST,
                "maps",
            )
        })?;
    let origin_lng = origin
        .get("longitude")
        .and_then(|v| v.as_f64())
        .ok_or_else(|| {
            ServiceError::new(
                "origin and destination must each have latitude and longitude numbers.",
                StatusCode::BAD_REQUEST,
                "maps",
            )
        })?;
    let dest_lat = destination
        .get("latitude")
        .and_then(|v| v.as_f64())
        .ok_or_else(|| {
            ServiceError::new(
                "origin and destination must each have latitude and longitude numbers.",
                StatusCode::BAD_REQUEST,
                "maps",
            )
        })?;
    let dest_lng = destination
        .get("longitude")
        .and_then(|v| v.as_f64())
        .ok_or_else(|| {
            ServiceError::new(
                "origin and destination must each have latitude and longitude numbers.",
                StatusCode::BAD_REQUEST,
                "maps",
            )
        })?;

    for (label, la, lo) in [
        ("origin", origin_lat, origin_lng),
        ("destination", dest_lat, dest_lng),
    ] {
        if !(-90.0..=90.0).contains(&la) || !(-180.0..=180.0).contains(&lo) {
            return Err(ServiceError::new(
                format!("{label} coordinate out of range."),
                StatusCode::BAD_REQUEST,
                "maps",
            ));
        }
    }

    let origin_point = serde_json::json!({"lat": origin_lat, "lng": origin_lng});
    let destination_point = serde_json::json!({"lat": dest_lat, "lng": dest_lng});
    let result = maps::route(&state.config, &origin_point, &destination_point).await?;

    let mut warnings = vec![];
    if profile == "motorcycle" {
        let provider = result
            .get("provider")
            .and_then(|v| v.as_str())
            .unwrap_or("none");
        if provider != "osrm" && provider != "mapbox" {
            warnings.push(
                "Motorcycle profile requested but the configured provider returns car-costed routes; distance and duration are not motorcycle-safe."
                    .to_string(),
            );
        }
    }

    Ok(Json(serde_json::json!({
        "provider": result.get("provider").unwrap_or(&Value::String("none".to_string())),
        "distanceMeters": (result.get("distance_km").and_then(|v| v.as_f64()).unwrap_or(0.0) * 1000.0).round(),
        "durationSeconds": (result.get("duration_minutes").and_then(|v| v.as_f64()).unwrap_or(0.0) * 60.0).round(),
        "geometry": {
            "type": "LineString",
            "coordinates": [[origin_lng, origin_lat], [dest_lng, dest_lat]],
        },
        "warnings": warnings,
        "estimated": true,
    })))
}

async fn maps_serviceability(
    State(_state): State<Arc<AppState>>,
    axum::extract::Json(body): axum::extract::Json<Value>,
) -> Json<Value> {
    let lat = body.get("latitude").and_then(|v| v.as_f64()).unwrap_or(0.0);
    let lng = body
        .get("longitude")
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0);
    if !(-90.0..=90.0).contains(&lat) || !(-180.0..=180.0).contains(&lng) {
        return Json(serde_json::json!({
            "error": {"message": "Coordinate out of range.", "status": 400, "source": "maps"}
        }));
    }
    Json(serde_json::json!({
        "serviceable": false,
        "zone_id": None::<String>,
        "zone_name": None::<String>,
        "reason": "No Pulse service zones configured yet. Add pulse_service_zones via migration before enabling delivery coverage checks.",
    }))
}

async fn payments_verify(
    State(state): State<Arc<AppState>>,
    axum::extract::Json(body): axum::extract::Json<Value>,
) -> ServiceResult<Json<Value>> {
    let reference = body.get("reference").and_then(|v| v.as_str()).unwrap_or("");
    let transaction_id = body
        .get("transaction_id")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let result = payments::verify(&state.config, reference, transaction_id).await?;
    Ok(Json(result))
}

async fn messaging_whatsapp(
    State(state): State<Arc<AppState>>,
    axum::extract::Json(body): axum::extract::Json<Value>,
) -> ServiceResult<Json<Value>> {
    let to = body.get("to").and_then(|v| v.as_str()).unwrap_or("");
    let body_text = body.get("body").and_then(|v| v.as_str()).unwrap_or("");
    let result = whatsapp_cloud::send_text(&state.config, to, body_text).await?;
    Ok(Json(result))
}

async fn messaging_push(
    State(state): State<Arc<AppState>>,
    axum::extract::Json(body): axum::extract::Json<Value>,
) -> ServiceResult<Json<Value>> {
    let push_token = body
        .get("push_token")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let title = body
        .get("title")
        .and_then(|v| v.as_str())
        .unwrap_or("Pulse");
    let body_text = body.get("body").and_then(|v| v.as_str()).unwrap_or("");
    let result = push::send(&state.config, push_token, title, body_text).await?;
    Ok(Json(result))
}

async fn whatsapp_webhook(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    raw_body: Bytes,
) -> ServiceResult<Json<Value>> {
    let signature = headers
        .get("x-hub-signature-256")
        .and_then(|value| value.to_str().ok())
        .unwrap_or("");
    whatsapp_cloud::verify_webhook(&state.config, &raw_body, signature)?;
    let body: Value = serde_json::from_slice(&raw_body)?;
    let messages = whatsapp_cloud::parse_inbound(&body);
    let drafts: Vec<Value> = messages
        .iter()
        .map(|message| {
            let from = message
                .get("from")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let contact_name = message
                .get("contact_name")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let text = message
                .get("text")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let parsed = whatsapp::parse(&text, None);
            serde_json::json!({
                "from": from,
                "contact_name": contact_name,
                "parsed": parsed,
            })
        })
        .collect();
    Ok(Json(serde_json::json!({
        "verified": true,
        "drafts": drafts,
        "persisted": false,
    })))
}

async fn auth_signin(
    State(state): State<Arc<AppState>>,
    axum::extract::Json(body): axum::extract::Json<Value>,
) -> ServiceResult<Json<Value>> {
    let db = Supabase::new(state.config.clone());
    let email = body.get("email").and_then(|v| v.as_str()).unwrap_or("");
    let password = body.get("password").and_then(|v| v.as_str()).unwrap_or("");
    let result = db.sign_in(email, password).await?;
    Ok(Json(result))
}

async fn oauth_start(
    Path(provider): Path<String>,
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    axum::extract::Json(_body): axum::extract::Json<Value>,
) -> ServiceResult<Json<Value>> {
    let provider = provider.trim().to_lowercase();
    let supabase_provider = match provider.as_str() {
        "google" => "google",
        "microsoft" => "azure",
        _ => {
            return Err(ServiceError::new(
                "Choose Google or Microsoft to continue.",
                StatusCode::BAD_REQUEST,
                "pulse",
            ))
        }
    };
    if !state.config.is_live("supabase") {
        return Err(ServiceError::new(
            "Social sign-in is unavailable until SUPABASE_URL and SUPABASE_ANON_KEY are configured.",
            StatusCode::SERVICE_UNAVAILABLE,
            "supabase-auth",
        ));
    }
    let origin = headers
        .get("origin")
        .and_then(|value| value.to_str().ok())
        .unwrap_or("")
        .trim_end_matches('/');
    let host = headers
        .get("host")
        .and_then(|value| value.to_str().ok())
        .unwrap_or("");
    let parsed_origin = reqwest::Url::parse(origin).ok();
    let parsed_host = parsed_origin
        .as_ref()
        .and_then(|url| reqwest::Url::parse(&format!("{}://{host}", url.scheme())).ok());
    let local_origin = parsed_origin
        .as_ref()
        .and_then(reqwest::Url::host_str)
        .map(|host| {
            matches!(
                host.to_ascii_lowercase().as_str(),
                "localhost" | "127.0.0.1" | "::1"
            )
        })
        .unwrap_or(false);
    let secure_origin = parsed_origin
        .as_ref()
        .map(|url| {
            (url.scheme() == "https" || (local_origin && url.scheme() == "http"))
                && url.username().is_empty()
                && url.password().is_none()
                && url.path() == "/"
                && url.query().is_none()
                && url.fragment().is_none()
        })
        .unwrap_or(false);
    let same_host = parsed_origin
        .as_ref()
        .zip(parsed_host.as_ref())
        .map(|(origin, host)| {
            origin.host_str() == host.host_str()
                && origin.port() == host.port()
                && host.username().is_empty()
                && host.password().is_none()
                && host.path() == "/"
                && host.query().is_none()
                && host.fragment().is_none()
        })
        .unwrap_or(false);
    if !secure_origin || !same_host {
        return Err(ServiceError::new(
            "Social sign-in must be started from this secure Pulse website.",
            StatusCode::BAD_REQUEST,
            "supabase-auth",
        ));
    }

    let mut query_values = HashMap::new();
    query_values.insert("provider".to_string(), supabase_provider.to_string());
    let redirect_origin = parsed_origin
        .as_ref()
        .map(reqwest::Url::origin)
        .map(|origin| origin.ascii_serialization())
        .ok_or_else(|| {
            ServiceError::new(
                "Social sign-in must be started from this secure Pulse website.",
                StatusCode::BAD_REQUEST,
                "supabase-auth",
            )
        })?;
    query_values.insert("redirect_to".to_string(), format!("{redirect_origin}/"));
    query_values.insert("apikey".to_string(), state.config.anon_key());
    if supabase_provider == "azure" {
        query_values.insert("scopes".to_string(), "email".to_string());
    }
    let query = serde_urlencoded::to_string(&query_values).map_err(|error| {
        ServiceError::new(
            format!("Unable to encode OAuth query: {error}"),
            StatusCode::INTERNAL_SERVER_ERROR,
            "supabase-auth",
        )
    })?;

    Ok(Json(serde_json::json!({
        "authorization_url": format!("{}/auth/v1/authorize?{query}", state.config.supabase_url()),
        "provider": provider,
        "note": "This provider must be enabled in Supabase Auth, and this site's redirect URL must be allowed in the Supabase URL configuration.",
    })))
}

async fn oauth_callback(
    State(state): State<Arc<AppState>>,
    axum::extract::Json(body): axum::extract::Json<Value>,
) -> ServiceResult<Json<Value>> {
    if !state.config.is_live("supabase") {
        return Err(ServiceError::new(
            "Social sign-in is unavailable until SUPABASE_URL and SUPABASE_ANON_KEY are configured.",
            StatusCode::SERVICE_UNAVAILABLE,
            "supabase-auth",
        ));
    }
    let code = body
        .get("code")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim();
    if code.is_empty() {
        return Err(ServiceError::new(
            "code is required.",
            StatusCode::BAD_REQUEST,
            "supabase-auth",
        ));
    }
    let db = Supabase::new(state.config.clone());
    let session = db.exchange_code_for_session(code).await?;
    let user = session
        .get("user")
        .and_then(|v| v.as_object())
        .cloned()
        .unwrap_or_default();
    Ok(Json(serde_json::json!({
        "access_token": session.get("access_token"),
        "refresh_token": session.get("refresh_token"),
        "expires_in": session.get("expires_in"),
        "user_id": user.get("id"),
        "email": user.get("email"),
    })))
}

async fn auth_signup(
    State(state): State<Arc<AppState>>,
    axum::extract::Json(body): axum::extract::Json<Value>,
) -> ServiceResult<Json<Value>> {
    let db = Supabase::new(state.config.clone());
    let email = body.get("email").and_then(|v| v.as_str()).unwrap_or("");
    let password = body.get("password").and_then(|v| v.as_str()).unwrap_or("");
    let result = db.sign_up(email, password).await?;
    Ok(Json(result))
}

async fn businesses_list(State(state): State<Arc<AppState>>) -> ServiceResult<Json<Value>> {
    let token = require_token(&state)?;
    if let Some(database) = &state.database {
        let businesses = database.businesses_for_token(&token).await?;
        return Ok(Json(serde_json::json!({
            "businesses": businesses,
            "source": "postgres",
        })));
    }

    let db = Supabase::new(state.config.clone());
    let ids: Value = db
        .rpc("current_business_ids", &Value::Null, Some(&token), false)
        .await?;
    let ids = ids.as_array().cloned().unwrap_or_default();
    if ids.is_empty() {
        return Ok(Json(serde_json::json!({
            "businesses": [],
            "note": "This account belongs to no workspace yet. Create one with the form; create_business() is the only way a business row exists.",
        })));
    }
    let id_filter = in_filter(&ids);
    let rows: Value = db.select(
        "businesses",
        &format!(
            "select=id,name,phone_e164,email,city,country_code,timezone,currency,service_areas,kind,is_active&id={}&order=name.asc",
            id_filter
        ),
        Some(&token),
        false,
    ).await?;
    let members: Value = db
        .select(
            "business_members",
            &format!(
                "select=business_id,role,is_active,joined_at&business_id={}",
                id_filter
            ),
            Some(&token),
            false,
        )
        .await?;
    let mut roles = Map::new();
    if let Some(arr) = members.as_array() {
        for row in arr {
            if let Some(business_id) = row.get("business_id").and_then(|v| v.as_str()) {
                if let Some(role) = row.get("role") {
                    roles.insert(business_id.to_string(), role.clone());
                }
            }
        }
    }
    let businesses = rows.as_array().cloned().unwrap_or_default();
    let mut result_businesses = vec![];
    for row in businesses {
        let mut row = row.clone();
        let id = row
            .get("id")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        row["my_role"] = roles.get(&id).cloned().unwrap_or(Value::Null);
        result_businesses.push(row);
    }
    Ok(Json(serde_json::json!({
        "businesses": result_businesses,
        "source": "supabase",
    })))
}

async fn board(
    Query(params): Query<HashMap<String, String>>,
    State(state): State<Arc<AppState>>,
) -> ServiceResult<Json<Value>> {
    let token = require_token(&state)?;
    let db = Supabase::new(state.config.clone());
    let business_id = params.get("business_id").map(|s| s.trim()).unwrap_or("");
    if business_id.is_empty() {
        return Err(ServiceError::new(
            "business_id is required.",
            StatusCode::BAD_REQUEST,
            "pulse",
        ));
    }
    const BOARD_LIMIT: usize = 50;
    let fetched: Value = db
        .select(
            "orders",
            &format!(
                "select={}&business_id=eq.{}&order=created_at.desc&limit={}",
                ORDER_COLUMNS,
                business_id,
                BOARD_LIMIT + 1
            ),
            Some(&token),
            false,
        )
        .await?;
    let fetched = fetched.as_array().cloned().unwrap_or_default();
    let truncated = fetched.len() > BOARD_LIMIT;
    let orders: Vec<Value> = fetched.into_iter().take(BOARD_LIMIT).collect();

    let customer_ids: Vec<String> = orders
        .iter()
        .filter_map(|o| {
            o.get("customer_id")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
        })
        .collect();
    let order_ids: Vec<String> = orders
        .iter()
        .filter_map(|o| o.get("id").and_then(|v| v.as_str()).map(|s| s.to_string()))
        .collect();

    let customers = if !customer_ids.is_empty() {
        db.select(
            "customers",
            &format!(
                "select=id,display_name,phone_e164,city&id={}",
                in_filter_values(&customer_ids)
            ),
            Some(&token),
            false,
        )
        .await?
    } else {
        Value::Array(vec![])
    };
    let locations = if !orders.is_empty() {
        db.select(
            "locations",
            &format!(
                "select=id,label,address_line,city,lat,lng&business_id=eq.{}&order=label.asc&limit=200",
                business_id
            ),
            Some(&token),
            false,
        ).await?
    } else {
        Value::Array(vec![])
    };
    let assignments = if !order_ids.is_empty() {
        db.select(
            "driver_assignments",
            &format!(
                "select=id,order_id,driver_id,status,assignment_type,is_current,scheduled_start&order_id={}&is_current=is.true",
                in_filter_values(&order_ids)
            ),
            Some(&token),
            false,
        ).await?
    } else {
        Value::Array(vec![])
    };

    let by_customer: HashMap<String, Value> = customers
        .as_array()
        .unwrap_or(&vec![])
        .iter()
        .filter_map(|c| {
            c.get("id")
                .and_then(|v| v.as_str())
                .map(|id| (id.to_string(), c.clone()))
        })
        .collect();
    let by_location: HashMap<String, Value> = locations
        .as_array()
        .unwrap_or(&vec![])
        .iter()
        .filter_map(|c| {
            c.get("id")
                .and_then(|v| v.as_str())
                .map(|id| (id.to_string(), c.clone()))
        })
        .collect();
    let mut by_order: HashMap<String, Vec<Value>> = HashMap::new();
    if let Some(arr) = assignments.as_array() {
        for assignment in arr {
            if let Some(order_id) = assignment.get("order_id").and_then(|v| v.as_str()) {
                by_order
                    .entry(order_id.to_string())
                    .or_default()
                    .push(assignment.clone());
            }
        }
    }

    let driver_ids: Vec<String> = assignments
        .as_array()
        .unwrap_or(&vec![])
        .iter()
        .filter_map(|a| {
            a.get("driver_id")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
        })
        .collect();
    let drivers = if !driver_ids.is_empty() {
        db.select(
            "drivers",
            &format!(
                "select=id,full_name,status,phone_e164,average_rating,completed_order_count,is_active,created_at&id={}",
                in_filter_values(&driver_ids)
            ),
            Some(&token),
            false,
        ).await?
    } else {
        Value::Array(vec![])
    };
    let by_driver: HashMap<String, Value> = drivers
        .as_array()
        .unwrap_or(&vec![])
        .iter()
        .filter_map(|c| {
            c.get("id")
                .and_then(|v| v.as_str())
                .map(|id| (id.to_string(), c.clone()))
        })
        .collect();

    let edges = edges_for(&state, &token, &db).await?;
    let mut counts: HashMap<String, usize> = HashMap::new();
    let mut rows = vec![];
    for order in orders {
        let status = order
            .get("status")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        *counts.entry(status.clone()).or_insert(0) += 1;
        let mut order = order;
        order["customer"] = by_customer
            .get(
                order
                    .get("customer_id")
                    .and_then(|v| v.as_str())
                    .unwrap_or(""),
            )
            .cloned()
            .unwrap_or(Value::Null);
        order["pickup_location"] = by_location
            .get(
                order
                    .get("pickup_location_id")
                    .and_then(|v| v.as_str())
                    .unwrap_or(""),
            )
            .cloned()
            .unwrap_or(Value::Null);
        order["destination_location"] = by_location
            .get(
                order
                    .get("destination_location_id")
                    .and_then(|v| v.as_str())
                    .unwrap_or(""),
            )
            .cloned()
            .unwrap_or(Value::Null);
        order["current_assignments"] = Value::Array(
            by_order
                .get(order.get("id").and_then(|v| v.as_str()).unwrap_or(""))
                .cloned()
                .unwrap_or_default(),
        );
        let driver_names: Vec<String> = order
            .get("current_assignments")
            .and_then(|v| v.as_array())
            .unwrap_or(&vec![])
            .iter()
            .filter_map(|item| {
                item.get("driver_id")
                    .and_then(|v| v.as_str())
                    .and_then(|id| {
                        by_driver.get(id).and_then(|d| {
                            d.get("full_name")
                                .and_then(|v| v.as_str())
                                .map(|s| s.to_string())
                        })
                    })
            })
            .collect();
        order["driver_names"] = Value::Array(driver_names.into_iter().map(Value::String).collect());
        order["allowed_next"] = Value::Array(edges.get(&status).cloned().unwrap_or_default());
        order["driver_stage"] = Value::Bool(DRIVER_STAGES.contains(&status.as_str()));
        rows.push(order);
    }

    let drivers_available: Value = db.select(
        "drivers",
        &format!(
            "select=id,full_name,status,phone_e164&business_id=eq.{}&is_active=is.true&order=full_name.asc",
            business_id
        ),
        Some(&token),
        false,
    ).await?;

    let note = if truncated {
        format!(
            "Only the {BOARD_LIMIT} most recent orders are shown and this workspace has more, so these counts are not the workspace totals. RLS filtered every read with your token; assignments are the current ones only."
        )
    } else {
        "RLS filtered every read with your token. Assignments are the current ones only."
            .to_string()
    };

    Ok(Json(serde_json::json!({
        "business_id": business_id,
        "orders": rows,
        "counts": counts,
        "limit": BOARD_LIMIT,
        "truncated": truncated,
        "transition_source": "order_transition_edges() or local mirror",
        "drivers_available": drivers_available,
        "note": note,
    })))
}

async fn orders_list(
    Query(params): Query<HashMap<String, String>>,
    State(state): State<Arc<AppState>>,
) -> ServiceResult<Json<Value>> {
    let token = require_token(&state)?;
    let db = Supabase::new(state.config.clone());
    let business_id = params.get("business_id").map(|s| s.trim()).unwrap_or("");
    if business_id.is_empty() {
        return Err(ServiceError::new(
            "business_id is required.",
            StatusCode::BAD_REQUEST,
            "pulse",
        ));
    }
    let limit: usize = params
        .get("limit")
        .and_then(|v| v.parse().ok())
        .unwrap_or(25)
        .clamp(1, 100);
    let offset: usize = params
        .get("offset")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    let search = params.get("q").map(|s| s.trim()).unwrap_or("").to_string();
    let status = params
        .get("status")
        .map(|s| s.trim())
        .unwrap_or("")
        .to_string();

    let mut clauses = vec![format!("business_id=eq.{business_id}")];
    if !status.is_empty() {
        clauses.push(format!("status=eq.{status}"));
    }
    let mut query = format!(
        "select={}&{}&order=requested_at.desc,created_at.desc&limit={}&offset={}",
        ORDER_COLUMNS,
        clauses.join("&"),
        limit + 1,
        offset
    );
    if !search.is_empty() {
        if search.len() > 80 {
            return Err(ServiceError::new(
                "Search must be 80 characters or fewer.",
                StatusCode::BAD_REQUEST,
                "pulse",
            ));
        }
        let needle = urlencoding::encode(&format!("%{search}%")).into_owned();
        query.push_str(&format!(
            "&or=(reference.ilike.{needle},description.ilike.{needle},pickup_text.ilike.{needle},destination_text.ilike.{needle})"
        ));
    }

    if let Some(database) = &state.database {
        let business_uuid = uuid::Uuid::parse_str(business_id).map_err(|_| {
            ServiceError::new(
                "business_id must be a UUID.",
                StatusCode::BAD_REQUEST,
                "pulse",
            )
        })?;
        let orders = database
            .orders_for_token(&token, business_uuid, limit, offset, &status, &search)
            .await?;
        let has_more = orders.len() > limit;
        return Ok(Json(serde_json::json!({
            "orders": orders.into_iter().take(limit).collect::<Vec<_>>(),
            "limit": limit,
            "offset": offset,
            "has_more": has_more,
            "note": "RLS filtered every read with your token.",
        })));
    }

    let rows: Value = db.select("orders", &query, Some(&token), false).await?;
    let rows = rows.as_array().cloned().unwrap_or_default();
    let has_more = rows.len() > limit;
    Ok(Json(serde_json::json!({
        "orders": rows.into_iter().take(limit).collect::<Vec<_>>(),
        "limit": limit,
        "offset": offset,
        "has_more": has_more,
        "note": "RLS filtered every read with your token.",
    })))
}

async fn members_list(
    Path(business_id): Path<String>,
    State(state): State<Arc<AppState>>,
) -> ServiceResult<Json<Value>> {
    let token = require_token(&state)?;
    if let Some(database) = &state.database {
        let business_uuid = uuid::Uuid::parse_str(&business_id).map_err(|_| {
            ServiceError::new(
                "business_id must be a UUID.",
                StatusCode::BAD_REQUEST,
                "pulse",
            )
        })?;
        let result = database.members_for_token(&token, business_uuid).await?;
        return Ok(Json(result));
    }

    let db = Supabase::new(state.config.clone());
    let members: Value = db.select(
        "business_members",
        &format!(
            "select=id,business_id,user_id,role,is_active,joined_at&business_id=eq.{}&order=joined_at.asc&limit=200",
            business_id
        ),
        Some(&token),
        false,
    ).await?;
    let ids: Vec<String> = members
        .as_array()
        .unwrap_or(&vec![])
        .iter()
        .filter_map(|r| {
            r.get("user_id")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
        })
        .collect();
    let mut profiles = Map::new();
    if !ids.is_empty() {
        let found: Value = db
            .select(
                "profiles",
                &format!(
                    "select=id,full_name,phone_e164,avatar_url&id={}",
                    in_filter_values(&ids)
                ),
                Some(&token),
                false,
            )
            .await?;
        if let Some(arr) = found.as_array() {
            for row in arr {
                if let Some(id) = row.get("id").and_then(|v| v.as_str()) {
                    profiles.insert(id.to_string(), row.clone());
                }
            }
        }
    }
    let invitations: Value = db.select(
        "business_invitations",
        &format!(
            "select=id,email,role,status,expires_at&business_id=eq.{}&status=eq.pending&order=created_at.desc",
            business_id
        ),
        Some(&token),
        false,
    ).await?;

    let members_arr = members.as_array().cloned().unwrap_or_default();
    let mut result_members = vec![];
    for row in members_arr {
        let mut row = row.clone();
        let user_id = row
            .get("user_id")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        row["profile"] = profiles.get(&user_id).cloned().unwrap_or(Value::Null);
        result_members.push(row);
    }

    Ok(Json(serde_json::json!({
        "members": result_members,
        "pending_invitations": invitations,
        "note": "Roles are read back from business_members; the database decides.",
    })))
}

async fn moving_requests_list(
    Query(params): Query<HashMap<String, String>>,
    State(state): State<Arc<AppState>>,
) -> ServiceResult<Json<Value>> {
    let (token, business_id) = workspace_query(&params, &state)?;
    let db = Supabase::new(state.config.clone());
    let rows: Value = db.select(
        "moving_requests",
        &format!("select=id,business_id,order_id,customer_id,status,origin_text,destination_text,preferred_date,survey_note,requires_survey,requires_packing,requires_unpacking,requires_crate_storage,has_stairs,has_elevator,quote_amount,currency,created_at,updated_at&business_id=eq.{business_id}&order=created_at.desc&limit=101"),
        Some(&token),
        false,
    ).await?;
    let rows = rows.as_array().cloned().unwrap_or_default();
    let has_more = rows.len() > 100;
    let rows: Vec<Value> = rows.into_iter().take(100).collect();
    let request_ids: Vec<String> = rows
        .iter()
        .filter_map(|r| r.get("id").and_then(|v| v.as_str()).map(|s| s.to_string()))
        .collect();
    let items = if !request_ids.is_empty() {
        db.select(
            "moving_items",
            &format!(
                "select=id,moving_request_id,name,quantity,condition_note,handling_instruction,created_at&moving_request_id={}&order=created_at.asc&limit=500",
                in_filter_values(&request_ids)
            ),
            Some(&token),
            false,
        ).await?
    } else {
        Value::Array(vec![])
    };
    let mut by_request: HashMap<String, Vec<Value>> = HashMap::new();
    if let Some(arr) = items.as_array() {
        for item in arr {
            if let Some(mid) = item.get("moving_request_id").and_then(|v| v.as_str()) {
                by_request
                    .entry(mid.to_string())
                    .or_default()
                    .push(item.clone());
            }
        }
    }
    let mut result_rows = vec![];
    for row in rows {
        let mut row = row.clone();
        let id = row
            .get("id")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        row["items"] = Value::Array(by_request.get(&id).cloned().unwrap_or_default());
        result_rows.push(row);
    }
    Ok(Json(serde_json::json!({
        "moving_requests": result_rows,
        "has_more": has_more,
        "note": "Moving requests and captured inventory are read under workspace RLS.",
    })))
}

async fn moving_request_create(
    State(state): State<Arc<AppState>>,
    axum::extract::Json(body): axum::extract::Json<Value>,
) -> ServiceResult<Json<Value>> {
    let token = require_token(&state)?;
    let business_id = body
        .get("business_id")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim();
    if !uuid::Uuid::parse_str(business_id).is_ok() {
        return Err(ServiceError::new(
            "business_id must be a UUID.",
            StatusCode::BAD_REQUEST,
            "pulse",
        ));
    }
    let origin = body
        .get("origin_text")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim();
    let destination = body
        .get("destination_text")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim();
    if origin.len() < 3 || origin.len() > 500 {
        return Err(ServiceError::new(
            "Origin must be between 3 and 500 characters.",
            StatusCode::BAD_REQUEST,
            "pulse",
        ));
    }
    if destination.len() < 3 || destination.len() > 500 {
        return Err(ServiceError::new(
            "Destination must be between 3 and 500 characters.",
            StatusCode::BAD_REQUEST,
            "pulse",
        ));
    }

    let mut payload = Map::new();
    payload.insert(
        "business_id".to_string(),
        Value::String(business_id.to_string()),
    );
    payload.insert("origin_text".to_string(), Value::String(origin.to_string()));
    payload.insert(
        "destination_text".to_string(),
        Value::String(destination.to_string()),
    );

    if let Some(preferred_date) = body.get("preferred_date").and_then(|v| v.as_str()) {
        let preferred_date = preferred_date.trim();
        if !preferred_date.is_empty() {
            chrono::NaiveDate::parse_from_str(preferred_date, "%Y-%m-%d").map_err(|_| {
                ServiceError::new(
                    "preferred_date must be an ISO date.",
                    StatusCode::BAD_REQUEST,
                    "pulse",
                )
            })?;
            payload.insert(
                "preferred_date".to_string(),
                Value::String(preferred_date.to_string()),
            );
        }
    }
    for key in [
        "requires_survey",
        "requires_packing",
        "requires_unpacking",
        "requires_crate_storage",
        "has_stairs",
        "has_elevator",
    ] {
        if let Some(value) = body.get(key) {
            let value_str = value.as_str().unwrap_or("");
            if !matches!(value_str, "unset" | "yes" | "no") {
                return Err(ServiceError::new(
                    format!("{key} must be unset, yes, or no."),
                    StatusCode::BAD_REQUEST,
                    "pulse",
                ));
            }
            payload.insert(key.to_string(), Value::String(value_str.to_string()));
        }
    }
    let currency = body
        .get("currency")
        .and_then(|v| v.as_str())
        .unwrap_or("NGN")
        .trim()
        .to_uppercase();
    if !regex::Regex::new(r"^[A-Z]{3}$")
        .unwrap()
        .is_match(&currency)
    {
        return Err(ServiceError::new(
            "currency must be a three-letter code.",
            StatusCode::BAD_REQUEST,
            "pulse",
        ));
    }
    payload.insert("currency".to_string(), Value::String(currency));

    let db = Supabase::new(state.config.clone());
    let rows: Value = db
        .insert_row("moving_requests", &Value::Object(payload), Some(&token))
        .await?;
    let row = rows
        .as_array()
        .and_then(|arr| arr.first())
        .cloned()
        .unwrap_or(Value::Null);
    if row.get("id").is_none() {
        return Err(ServiceError::new(
            "The database did not return the created moving request.",
            StatusCode::INTERNAL_SERVER_ERROR,
            "supabase",
        ));
    }
    Ok(Json(serde_json::json!({"moving_request": row})))
}

async fn payment_attempts_list(
    Query(params): Query<HashMap<String, String>>,
    State(state): State<Arc<AppState>>,
) -> ServiceResult<Json<Value>> {
    let (token, business_id) = workspace_query(&params, &state)?;
    let db = Supabase::new(state.config.clone());
    let attempts: Value = db.select(
        "payment_attempts",
        &format!("select=id,business_id,order_id,provider,provider_reference,amount,currency,status,failure_reason,initiated_by,confirmed_by,created_at,updated_at,confirmed_at&business_id=eq.{business_id}&order=created_at.desc&limit=101"),
        Some(&token),
        false,
    ).await?;
    let attempts = attempts.as_array().cloned().unwrap_or_default();
    let has_more = attempts.len() > 100;
    let attempts: Vec<Value> = attempts.into_iter().take(100).collect();
    let order_ids: Vec<String> = attempts
        .iter()
        .filter_map(|r| {
            r.get("order_id")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
        })
        .collect();
    let orders = if !order_ids.is_empty() {
        db.select(
            "orders",
            &format!(
                "select=id,reference,status,payment_status&id={}",
                in_filter_values(&order_ids)
            ),
            Some(&token),
            false,
        )
        .await?
    } else {
        Value::Array(vec![])
    };
    let order_map: HashMap<String, Value> = orders
        .as_array()
        .unwrap_or(&vec![])
        .iter()
        .filter_map(|o| {
            o.get("id")
                .and_then(|v| v.as_str())
                .map(|id| (id.to_string(), o.clone()))
        })
        .collect();
    let mut result_attempts = vec![];
    for row in attempts {
        let mut row = row.clone();
        let order_id = row
            .get("order_id")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        row["order"] = order_map.get(&order_id).cloned().unwrap_or(Value::Null);
        result_attempts.push(row);
    }
    Ok(Json(serde_json::json!({
        "payment_attempts": result_attempts,
        "has_more": has_more,
        "note": "These are recorded attempts only. No payment provider is configured.",
    })))
}

async fn notifications_list(
    Query(params): Query<HashMap<String, String>>,
    State(state): State<Arc<AppState>>,
) -> ServiceResult<Json<Value>> {
    let (token, business_id) = workspace_query(&params, &state)?;
    let db = Supabase::new(state.config.clone());
    let rows: Value = db.select(
        "notifications",
        &format!("select=id,order_id,channel,template_key,title,body,status,failure_reason,created_at,sent_at,notification_reads(read_at)&business_id=eq.{business_id}&order=created_at.desc&limit=50"),
        Some(&token),
        false,
    ).await?;
    let rows = rows.as_array().cloned().unwrap_or_default();
    let mut result_rows = vec![];
    for row in rows {
        let mut row = row.clone();
        let is_read = row
            .get("notification_reads")
            .and_then(|v| v.as_array())
            .map(|arr| !arr.is_empty())
            .unwrap_or(false);
        row.as_object_mut().unwrap().remove("notification_reads");
        row["is_read"] = Value::Bool(is_read);
        result_rows.push(row);
    }
    Ok(Json(serde_json::json!({
        "notifications": result_rows,
        "note": "In-app notices record order changes; external delivery depends on provider configuration.",
    })))
}

async fn audit_logs_list(
    Query(params): Query<HashMap<String, String>>,
    State(state): State<Arc<AppState>>,
) -> ServiceResult<Json<Value>> {
    let (token, business_id) = workspace_query(&params, &state)?;
    let db = Supabase::new(state.config.clone());
    let rows: Value = db.select(
        "audit_logs",
        &format!("select=id,actor_user_id,actor_kind,action,target_table,target_id,summary,metadata,occurred_at&business_id=eq.{business_id}&order=occurred_at.desc&limit=100"),
        Some(&token),
        false,
    ).await?;
    Ok(Json(serde_json::json!({
        "audit_logs": rows,
        "note": "Audit history is append-only and limited to rows visible to your role.",
    })))
}

async fn order_feedback_list(
    Query(params): Query<HashMap<String, String>>,
    State(state): State<Arc<AppState>>,
) -> ServiceResult<Json<Value>> {
    let (token, business_id) = workspace_query(&params, &state)?;
    let db = Supabase::new(state.config.clone());
    let feedback: Value = db.select(
        "order_feedback",
        &format!("select=id,order_id,customer_id,driver_id,rating,comment,created_at&business_id=eq.{business_id}&order=created_at.desc&limit=101"),
        Some(&token),
        false,
    ).await?;
    let feedback = feedback.as_array().cloned().unwrap_or_default();
    let has_more = feedback.len() > 100;
    let feedback: Vec<Value> = feedback.into_iter().take(100).collect();
    let order_ids: Vec<String> = feedback
        .iter()
        .filter_map(|r| {
            r.get("order_id")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
        })
        .collect();
    let orders = if !order_ids.is_empty() {
        db.select(
            "orders",
            &format!(
                "select=id,reference,status&id={}",
                in_filter_values(&order_ids)
            ),
            Some(&token),
            false,
        )
        .await?
    } else {
        Value::Array(vec![])
    };
    let order_map: HashMap<String, Value> = orders
        .as_array()
        .unwrap_or(&vec![])
        .iter()
        .filter_map(|o| {
            o.get("id")
                .and_then(|v| v.as_str())
                .map(|id| (id.to_string(), o.clone()))
        })
        .collect();
    let mut result_feedback = vec![];
    for row in feedback {
        let mut row = row.clone();
        let order_id = row
            .get("order_id")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        row["order"] = order_map.get(&order_id).cloned().unwrap_or(Value::Null);
        result_feedback.push(row);
    }
    Ok(Json(serde_json::json!({
        "feedback": result_feedback,
        "has_more": has_more,
        "note": "Ratings are derived only from feedback on completed orders.",
    })))
}

async fn documents_list(
    Query(params): Query<HashMap<String, String>>,
    State(state): State<Arc<AppState>>,
) -> ServiceResult<Json<Value>> {
    let (token, business_id) = workspace_query(&params, &state)?;
    let db = Supabase::new(state.config.clone());
    let shipments: Value = db.select(
        "pulse_shipments",
        &format!("select=id,pulse_shipment_id,order_id,business_id,originator_business_id,created_at&or=(business_id.eq.{business_id},originator_business_id.eq.{business_id})&order=created_at.desc&limit=101"),
        Some(&token),
        false,
    ).await?;
    let shipments = shipments.as_array().cloned().unwrap_or_default();
    let has_more = shipments.len() > 100;
    let shipments: Vec<Value> = shipments.into_iter().take(100).collect();
    let shipment_ids: Vec<String> = shipments
        .iter()
        .filter_map(|r| r.get("id").and_then(|v| v.as_str()).map(|s| s.to_string()))
        .collect();
    let events = if !shipment_ids.is_empty() {
        db.select(
            "pulse_shipment_events",
            "select=event_id,shipment_id,event_type,source_type,occurred_at,received_at,location,verification_status&shipment_id={}&event_type=eq.proof_of_delivery_uploaded&order=occurred_at.desc&limit=500",
            Some(&token),
            false,
        ).await?
    } else {
        Value::Array(vec![])
    };
    let shipment_map: HashMap<String, Value> = shipments
        .iter()
        .filter_map(|s| {
            s.get("id")
                .and_then(|v| v.as_str())
                .map(|id| (id.to_string(), s.clone()))
        })
        .collect();
    let mut documents = vec![];
    if let Some(arr) = events.as_array() {
        for event in arr {
            if let Some(shipment_id) = event.get("shipment_id").and_then(|v| v.as_str()) {
                if shipment_map.contains_key(shipment_id) {
                    let mut doc = event.clone();
                    doc["shipment"] = shipment_map
                        .get(shipment_id)
                        .cloned()
                        .unwrap_or(Value::Null);
                    documents.push(doc);
                }
            }
        }
    }
    Ok(Json(serde_json::json!({
        "documents": documents,
        "shipments_scanned": shipments.len(),
        "has_more": has_more,
        "note": "This index lists recorded proof-of-delivery events; it does not expose private file contents.",
    })))
}

async fn patch_business(
    Path(business_id): Path<String>,
    State(state): State<Arc<AppState>>,
    axum::extract::Json(body): axum::extract::Json<Value>,
) -> ServiceResult<Json<Value>> {
    let token = require_token(&state)?;
    let editable = [
        "name",
        "phone_e164",
        "email",
        "city",
        "country_code",
        "timezone",
        "currency",
        "service_areas",
        "is_active",
    ];
    let mut payload = Map::new();
    let mut dropped = vec![];
    for (key, value) in body.as_object().unwrap_or(&Map::new()) {
        if editable.contains(&key.as_str()) {
            payload.insert(key.clone(), value.clone());
        } else {
            dropped.push(key.clone());
        }
    }
    dropped.sort();
    if payload.is_empty() {
        return Err(
            ServiceError::new("Nothing to update.", StatusCode::BAD_REQUEST, "pulse")
                .with_detail(serde_json::json!({"editable": editable})),
        );
    }
    if let Some(name) = payload.get("name").and_then(|v| v.as_str()) {
        if name.trim().len() < 2 {
            return Err(ServiceError::new(
                "A business name of at least 2 characters is required.",
                StatusCode::BAD_REQUEST,
                "pulse",
            ));
        }
    }
    if let Some(service_areas) = payload.get("service_areas") {
        if !service_areas.is_array() {
            return Err(ServiceError::new(
                "service_areas must be a list of text.",
                StatusCode::BAD_REQUEST,
                "pulse",
            ));
        }
    }

    let db = Supabase::new(state.config.clone());
    let rows: Value = db
        .patch_row(
            "businesses",
            &format!("id=eq.{business_id}"),
            &Value::Object(payload),
            Some(&token),
        )
        .await?;
    Ok(Json(serde_json::json!({
        "businesses": rows,
        "ignored_columns": dropped,
        "note": "businesses_update_owner (0014) decided whether this was allowed.",
    })))
}

async fn drivers_list(
    Query(params): Query<HashMap<String, String>>,
    State(state): State<Arc<AppState>>,
) -> ServiceResult<Json<Value>> {
    let token = require_token(&state)?;
    let db = Supabase::new(state.config.clone());
    let business_id = params.get("business_id").map(|s| s.trim()).unwrap_or("");
    if business_id.is_empty() {
        return Err(ServiceError::new(
            "business_id is required.",
            StatusCode::BAD_REQUEST,
            "pulse",
        ));
    }
    let rows: Value = db.select(
        "drivers",
        &format!(
            "select=id,full_name,phone_e164,status,vehicle_type,home_base,service_areas,average_rating,completed_order_count,is_active,created_at&business_id=eq.{}&order=full_name.asc&limit=200",
            business_id
        ),
        Some(&token),
        false,
    ).await?;
    Ok(Json(serde_json::json!({
        "drivers": rows,
        "note": "Ratings stay NULL until real feedback exists; that is shown, not hidden.",
    })))
}

async fn customers_list(
    Query(params): Query<HashMap<String, String>>,
    State(state): State<Arc<AppState>>,
) -> ServiceResult<Json<Value>> {
    let token = require_token(&state)?;
    let db = Supabase::new(state.config.clone());
    let business_id = params.get("business_id").map(|s| s.trim()).unwrap_or("");
    if !uuid::Uuid::parse_str(business_id).is_ok() {
        return Err(ServiceError::new(
            "business_id must be a UUID.",
            StatusCode::BAD_REQUEST,
            "pulse",
        ));
    }
    let limit: usize = params
        .get("limit")
        .and_then(|v| v.parse().ok())
        .unwrap_or(50)
        .clamp(1, 100);
    let offset: usize = params
        .get("offset")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    let search = params.get("q").map(|s| s.trim()).unwrap_or("").to_string();

    let mut query = format!(
        "select=id,display_name,phone_e164,email,city,source,created_at&business_id=eq.{}&order=display_name.asc,created_at.desc&limit={}&offset={}",
        business_id, limit + 1, offset
    );
    if !search.is_empty() {
        if search.len() > 80 {
            return Err(ServiceError::new(
                "Search must be 80 characters or fewer.",
                StatusCode::BAD_REQUEST,
                "pulse",
            ));
        }
        let needle = urlencoding::encode(&format!("*{search}*")).into_owned();
        query.push_str(&format!(
            "&or=(display_name.ilike.{needle},phone_e164.ilike.{needle},email.ilike.{needle})"
        ));
    }

    let rows: Value = db.select("customers", &query, Some(&token), false).await?;
    let rows = rows.as_array().cloned().unwrap_or_default();
    let has_more = rows.len() > limit;
    Ok(Json(serde_json::json!({
        "customers": rows.into_iter().take(limit).collect::<Vec<_>>(),
        "limit": limit,
        "offset": offset,
        "has_more": has_more,
        "note": "Customer visibility is enforced by Postgres row-level security.",
    })))
}

async fn vehicles_list(
    Query(params): Query<HashMap<String, String>>,
    State(state): State<Arc<AppState>>,
) -> ServiceResult<Json<Value>> {
    let token = require_token(&state)?;
    let db = Supabase::new(state.config.clone());
    let business_id = params.get("business_id").map(|s| s.trim()).unwrap_or("");
    if !uuid::Uuid::parse_str(business_id).is_ok() {
        return Err(ServiceError::new(
            "business_id must be a UUID.",
            StatusCode::BAD_REQUEST,
            "pulse",
        ));
    }
    let rows: Value = db.select(
        "vehicles",
        &format!(
            "select=id,business_id,driver_id,label,registration,type,capacity_note,is_active,created_at&business_id=eq.{}&order=label.asc&limit=200",
            business_id
        ),
        Some(&token),
        false,
    ).await?;
    Ok(Json(serde_json::json!({
        "vehicles": rows,
        "note": "Vehicle visibility is enforced by Postgres row-level security.",
    })))
}

async fn vehicle_create(
    State(state): State<Arc<AppState>>,
    axum::extract::Json(body): axum::extract::Json<Value>,
) -> ServiceResult<Json<Value>> {
    let token = require_token(&state)?;
    let allowed = [
        "business_id",
        "label",
        "registration",
        "type",
        "capacity_note",
    ];
    let mut payload = Map::new();
    let mut unknown = vec![];
    for (key, value) in body.as_object().unwrap_or(&Map::new()) {
        if allowed.contains(&key.as_str()) {
            payload.insert(key.clone(), value.clone());
        } else {
            unknown.push(key.clone());
        }
    }
    unknown.sort();
    if !unknown.is_empty() {
        return Err(ServiceError::new(
            "Unsupported vehicle fields.",
            StatusCode::BAD_REQUEST,
            "pulse",
        )
        .with_detail(serde_json::json!({"unsupported_fields": unknown})));
    }

    let business_id = body
        .get("business_id")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim();
    if !uuid::Uuid::parse_str(business_id).is_ok() {
        return Err(ServiceError::new(
            "business_id must be a UUID.",
            StatusCode::BAD_REQUEST,
            "pulse",
        ));
    }
    let label = body
        .get("label")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim();
    if !(2..=80).contains(&label.len()) {
        return Err(ServiceError::new(
            "Vehicle label must be between 2 and 80 characters.",
            StatusCode::BAD_REQUEST,
            "pulse",
        ));
    }
    let vehicle_type = body
        .get("type")
        .and_then(|v| v.as_str())
        .unwrap_or("other")
        .trim();
    if !matches!(
        vehicle_type,
        "motorbike" | "tricycle" | "van" | "truck" | "bicycle" | "other"
    ) {
        return Err(ServiceError::new(
            "Choose a supported vehicle type.",
            StatusCode::BAD_REQUEST,
            "pulse",
        ));
    }

    payload.insert(
        "business_id".to_string(),
        Value::String(business_id.to_string()),
    );
    payload.insert("label".to_string(), Value::String(label.to_string()));
    payload.insert("type".to_string(), Value::String(vehicle_type.to_string()));

    for (field_name, maximum) in [("registration", 64usize), ("capacity_note", 200usize)] {
        let value = body
            .get(field_name)
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim();
        if value.len() > maximum {
            return Err(ServiceError::new(
                format!(
                    "{} must be {maximum} characters or fewer.",
                    field_name.replace('_', " ")
                ),
                StatusCode::BAD_REQUEST,
                "pulse",
            ));
        }
        if !value.is_empty() {
            payload.insert(field_name.to_string(), Value::String(value.to_string()));
        }
    }

    let db = Supabase::new(state.config.clone());
    let rows: Value = db
        .insert_row("vehicles", &Value::Object(payload), Some(&token))
        .await?;
    let row = rows
        .as_array()
        .and_then(|arr| arr.first())
        .cloned()
        .unwrap_or(Value::Null);
    if row.is_null() {
        return Err(ServiceError::new(
            "The vehicle was not returned after saving.",
            StatusCode::INTERNAL_SERVER_ERROR,
            "supabase",
        ));
    }
    Ok(Json(serde_json::json!({
        "vehicle": row,
        "note": "The database's vehicle write policy decided whether this was allowed.",
    })))
}

async fn carriers_list(
    Query(params): Query<HashMap<String, String>>,
    State(state): State<Arc<AppState>>,
) -> ServiceResult<Json<Value>> {
    let token = require_token(&state)?;
    let db = Supabase::new(state.config.clone());
    let payload = serde_json::json!({
        "p_search": params.get("p_search"),
        "p_city": params.get("p_city"),
        "p_service_area": params.get("p_service_area"),
        "p_min_rating": params.get("p_min_rating"),
    });
    let carriers: Value = db
        .rpc("browse_carriers", &payload, Some(&token), false)
        .await?;
    Ok(Json(serde_json::json!({
        "carriers": carriers,
        "note": "Ratings are live aggregates of real feedback; no rating means no history yet.",
    })))
}

async fn offers_list(
    Query(params): Query<HashMap<String, String>>,
    State(state): State<Arc<AppState>>,
) -> ServiceResult<Json<Value>> {
    let token = require_token(&state)?;
    let db = Supabase::new(state.config.clone());
    let business_id = params.get("business_id").map(|s| s.trim()).unwrap_or("");
    if business_id.is_empty() {
        return Err(ServiceError::new(
            "business_id is required.",
            StatusCode::BAD_REQUEST,
            "pulse",
        ));
    }
    let rows: Value = db.select(
        "delivery_offers",
        &format!(
        "select=id,vendor_business_id,carrier_business_id,status,pickup_text,destination_text,description,service_type,proposed_price,currency,scheduled_at,order_id,decline_reason,expires_at,created_at&or=(vendor_business_id.eq.{business_id},carrier_business_id.eq.{business_id})&order=created_at.desc&limit=100"
        ),
        Some(&token),
        false,
    ).await?;
    Ok(Json(serde_json::json!({
        "offers": rows,
        "note": "Only the two parties to an offer can see it.",
    })))
}

async fn shipments_list(
    Query(params): Query<HashMap<String, String>>,
    State(state): State<Arc<AppState>>,
) -> ServiceResult<Json<Value>> {
    let token = require_token(&state)?;
    let db = Supabase::new(state.config.clone());
    let business_id = params.get("business_id").map(|s| s.trim()).unwrap_or("");
    if !uuid::Uuid::parse_str(business_id).is_ok() {
        return Err(ServiceError::new(
            "business_id must be a UUID.",
            StatusCode::BAD_REQUEST,
            "pulse",
        ));
    }
    let limit: usize = params
        .get("limit")
        .and_then(|v| v.parse().ok())
        .unwrap_or(25)
        .clamp(1, 100);
    let offset: usize = params
        .get("offset")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    let status = params
        .get("status")
        .map(|s| s.trim())
        .unwrap_or("")
        .to_string();
    let search = params.get("q").map(|s| s.trim()).unwrap_or("").to_string();

    let mut query = format!(
        "select={}&or=(business_id.eq.{business_id},originator_business_id.eq.{business_id})&order=created_at.desc&limit={}&offset={}",
        SHIPMENT_COLUMNS, limit + 1, offset
    );
    if !status.is_empty() {
        if !regex::Regex::new(r"^[a-z_]{1,48}$")
            .unwrap()
            .is_match(&status)
        {
            return Err(ServiceError::new(
                "status contains unsupported characters.",
                StatusCode::BAD_REQUEST,
                "pulse",
            ));
        }
        query.push_str(&format!("&current_status=eq.{status}"));
    }
    if !search.is_empty() {
        if search.len() > 80 {
            return Err(ServiceError::new(
                "Search must be 80 characters or fewer.",
                StatusCode::BAD_REQUEST,
                "pulse",
            ));
        }
        let encoded = urlencoding::encode(&format!("*{search}*")).into_owned();
        query.push_str(&format!("&pulse_shipment_id=ilike.{encoded}"));
    }

    let rows: Value = db
        .select("pulse_shipments", &query, Some(&token), false)
        .await?;
    let rows = rows.as_array().cloned().unwrap_or_default();
    let has_more = rows.len() > limit;
    let shipments: Vec<Value> = rows.into_iter().take(limit).collect();
    let order_ids: Vec<String> = shipments
        .iter()
        .filter_map(|r| {
            r.get("order_id")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
        })
        .collect();
    let orders = if !order_ids.is_empty() {
        db.select(
            "orders",
            &format!(
                "select={}&id={}",
                SHIPMENT_ORDER_COLUMNS,
                in_filter_values(&order_ids)
            ),
            Some(&token),
            false,
        )
        .await?
    } else {
        Value::Array(vec![])
    };
    let orders_by_id: HashMap<String, Value> = orders
        .as_array()
        .unwrap_or(&vec![])
        .iter()
        .filter_map(|o| {
            o.get("id")
                .and_then(|v| v.as_str())
                .map(|id| (id.to_string(), o.clone()))
        })
        .collect();
    let mut result_shipments = vec![];
    for shipment in shipments {
        let mut shipment = shipment.clone();
        let order_id = shipment
            .get("order_id")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        shipment["order"] = orders_by_id.get(&order_id).cloned().unwrap_or(Value::Null);
        result_shipments.push(shipment);
    }
    Ok(Json(serde_json::json!({
        "shipments": result_shipments,
        "limit": limit,
        "offset": offset,
        "has_more": has_more,
        "note": "Shipment visibility is enforced by Postgres row-level security.",
    })))
}

async fn shipment_detail(
    Path(shipment_id): Path<String>,
    State(state): State<Arc<AppState>>,
) -> ServiceResult<Json<Value>> {
    let token = require_token(&state)?;
    let db = Supabase::new(state.config.clone());
    if !uuid::Uuid::parse_str(&shipment_id).is_ok() {
        return Err(ServiceError::new(
            "shipment_id must be a UUID.",
            StatusCode::BAD_REQUEST,
            "pulse",
        ));
    }
    let rows: Value = db
        .select(
            "pulse_shipments",
            &format!("select={}&id=eq.{}&limit=1", SHIPMENT_COLUMNS, shipment_id),
            Some(&token),
            false,
        )
        .await?;
    let rows = rows.as_array().cloned().unwrap_or_default();
    if rows.is_empty() {
        return Err(ServiceError::new(
            "No such shipment for this account: row-level security returned nothing, so it is either missing or not yours.",
            StatusCode::NOT_FOUND,
            "supabase",
        ));
    }
    let shipment = rows[0].clone();
    let order_id = shipment
        .get("order_id")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let order_rows: Value = db
        .select(
            "orders",
            &format!(
                "select={}&id=eq.{}&limit=1",
                SHIPMENT_ORDER_COLUMNS, order_id
            ),
            Some(&token),
            false,
        )
        .await?;
    let order = order_rows.as_array().and_then(|arr| arr.first()).cloned();
    let events: Value = db
        .select(
            "pulse_shipment_events",
            &format!(
                "select={}&shipment_id=eq.{}&order=occurred_at.desc,received_at.desc&limit=501",
                SHIPMENT_EVENT_COLUMNS,
                shipment.get("id").and_then(|v| v.as_str()).unwrap_or("")
            ),
            Some(&token),
            false,
        )
        .await?;
    let mut events = events.as_array().cloned().unwrap_or_default();
    let events_truncated = events.len() > 500;
    events.truncate(500);
    events.reverse();
    Ok(Json(serde_json::json!({
        "shipment": shipment,
        "order": order,
        "events": events,
        "events_truncated": events_truncated,
        "note": "Only shipment participants and the originating vendor can read this passport.",
    })))
}

async fn order_detail(
    Path(order_id): Path<String>,
    State(state): State<Arc<AppState>>,
) -> ServiceResult<Json<Value>> {
    let token = require_token(&state)?;
    let db = Supabase::new(state.config.clone());
    let rows: Value = db
        .select(
            "orders",
            &format!("select={}&id=eq.{}&limit=1", ORDER_COLUMNS, order_id),
            Some(&token),
            false,
        )
        .await?;
    let rows = rows.as_array().cloned().unwrap_or_default();
    if rows.is_empty() {
        return Err(ServiceError::new(
            "No such order for this account: row-level security returned nothing, so it is either missing or not yours.",
            StatusCode::NOT_FOUND,
            "supabase",
        ));
    }
    let order = rows[0].clone();
    let history: Value = db.select(
        "order_status_history",
        &format!(
            "select=from_status,to_status,delivery_event,note,actor_role,occurred_at&order_id=eq.{}&order=occurred_at.asc",
            order_id
        ),
        Some(&token),
        false,
    ).await?;
    let assignments: Value = db.select(
        "driver_assignments",
        &format!(
            "select=id,driver_id,status,assignment_type,is_current,assigned_at,accepted_at,declined_at,notes&order_id=eq.{}&order=assigned_at.desc",
            order_id
        ),
        Some(&token),
        false,
    ).await?;
    let edges = edges_for(&state, &token, &db).await?;
    let status = order
        .get("status")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    Ok(Json(serde_json::json!({
        "order": order,
        "history": history,
        "assignments": assignments,
        "allowed_next": Value::Array(edges.get(&status).cloned().unwrap_or_default()),
    })))
}

async fn rpc_forward(
    Path(name): Path<String>,
    State(state): State<Arc<AppState>>,
    axum::extract::Json(body): axum::extract::Json<Value>,
) -> ServiceResult<Json<Value>> {
    if !ALLOWED_RPC.contains(&name.as_str()) {
        return Err(ServiceError::new(
            format!("{name} is not exposed by this portal."),
            StatusCode::FORBIDDEN,
            "pulse",
        )
        .with_detail(serde_json::json!({"allowed": ALLOWED_RPC.iter().collect::<Vec<_>>()})));
    }
    let token = require_token(&state)?;
    let db = Supabase::new(state.config.clone());
    let result = db.rpc(&name, &body, Some(&token), false).await?;
    Ok(Json(result))
}

async fn business_logo(
    Path(business_id): Path<String>,
    State(state): State<Arc<AppState>>,
    axum::extract::Json(body): axum::extract::Json<Value>,
) -> ServiceResult<Json<Value>> {
    let token = require_token(&state)?;
    let content_type = body
        .get("content_type")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let raw = body
        .get("data_base64")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    if raw.is_empty() {
        return Err(ServiceError::new(
            "No image was supplied. Send data_base64 with the file.",
            StatusCode::BAD_REQUEST,
            "storage",
        ));
    }
    let raw = if raw.starts_with("data:") && raw.contains(',') {
        raw.splitn(2, ',').nth(1).unwrap_or("")
    } else {
        raw
    };
    use base64::Engine;
    let data = base64::engine::general_purpose::STANDARD
        .decode(raw)
        .map_err(|_| {
            ServiceError::new(
                "The image data could not be decoded; it may be corrupt.",
                StatusCode::BAD_REQUEST,
                "storage",
            )
        })?;

    let db = Supabase::new(state.config.clone());
    let key = db
        .upload_logo(&business_id, "", content_type, &data, &token)
        .await?;
    db.patch_row(
        "businesses",
        &format!("id=eq.{business_id}"),
        &serde_json::json!({"logo_url": db.storage_public_url(&key)}),
        Some(&token),
    )
    .await?;

    Ok(Json(serde_json::json!({
        "logo_url": db.storage_public_url(&key),
        "key": key,
        "bytes": data.len(),
        "note": "Shown beside Pulse's own mark. Display only — it grants no access.",
    })))
}

async fn issue_driver(
    State(state): State<Arc<AppState>>,
    axum::extract::Json(body): axum::extract::Json<Value>,
) -> ServiceResult<Json<Value>> {
    let token = require_token(&state)?;
    if state.config.service_role_key().is_empty() {
        return Err(ServiceError::new(
            "Issuing driver logins needs SUPABASE_SERVICE_ROLE_KEY on the server. Nothing was created.",
            StatusCode::SERVICE_UNAVAILABLE,
            "supabase",
        ));
    }
    let business_id = body
        .get("business_id")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim();
    let full_name = body
        .get("full_name")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim();
    let phone = body
        .get("phone_e164")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim();
    let password = body.get("password").and_then(|v| v.as_str()).unwrap_or("");
    let prefix = body.get("staff_prefix").and_then(|v| v.as_str());

    if business_id.is_empty() {
        return Err(ServiceError::new(
            "business_id is required.",
            StatusCode::BAD_REQUEST,
            "pulse",
        ));
    }

    let db = Supabase::new(state.config.clone());
    let rows: Value = db
        .rpc(
            "issue_staff_login",
            &serde_json::json!({
                "p_business_id": business_id,
                "p_full_name": full_name,
                "p_phone_e164": if phone.is_empty() { None } else { Some(phone) },
                "p_password": password,
                "p_staff_prefix": prefix.map(|s| s.to_string()),
            }),
            Some(&token),
            true,
        )
        .await?;
    let created = rows
        .as_array()
        .and_then(|arr| arr.first())
        .cloned()
        .unwrap_or_default();
    Ok(Json(serde_json::json!({
        "driver": created,
        "credentials": {
            "staff_id": created.get("staff_id"),
            "password": password,
            "note": "Write this down now. Pulse stores only a hash, so the password cannot be shown again — reset it instead.",
        },
    })))
}

async fn patch_order(
    Path(order_id): Path<String>,
    State(state): State<Arc<AppState>>,
    axum::extract::Json(body): axum::extract::Json<Value>,
) -> ServiceResult<Json<Value>> {
    let token = require_token(&state)?;
    let mut allowed = Map::new();
    let mut dropped = vec![];
    for (key, value) in body.as_object().unwrap_or(&Map::new()) {
        if PATCHABLE_COLUMNS.contains(&key.as_str()) {
            allowed.insert(key.clone(), value.clone());
        } else {
            dropped.push(key.clone());
        }
    }
    dropped.sort();
    if allowed.is_empty() {
        return Err(
            ServiceError::new("Nothing to update.", StatusCode::BAD_REQUEST, "pulse")
                .with_detail(serde_json::json!({"allowed": PATCHABLE_COLUMNS})),
        );
    }

    let db = Supabase::new(state.config.clone());
    let rows: Value = db
        .patch_row(
            "orders",
            &format!("id=eq.{order_id}"),
            &Value::Object(allowed),
            Some(&token),
        )
        .await?;
    Ok(Json(serde_json::json!({
        "orders": rows,
        "ignored_columns": dropped,
        "note": "Postgres validated the transition; this service only forwarded it.",
    })))
}

async fn mail_invitation(
    State(state): State<Arc<AppState>>,
    axum::extract::Json(body): axum::extract::Json<Value>,
) -> ServiceResult<Json<Value>> {
    let _token = require_token(&state)?;
    let to_email = body.get("email").and_then(|v| v.as_str()).unwrap_or("");
    let code = body.get("code").and_then(|v| v.as_str()).unwrap_or("");
    let business_name = body
        .get("business_name")
        .and_then(|v| v.as_str())
        .unwrap_or("Pulse");
    let role = body.get("role").and_then(|v| v.as_str()).unwrap_or("staff");
    let inviter = body
        .get("inviter")
        .and_then(|v| v.as_str())
        .unwrap_or("A workspace owner");
    match mailer::send_invitation(&state.config, to_email, code, business_name, role, inviter).await
    {
        Ok(mut result) => {
            let Some(result_object) = result.as_object_mut() else {
                return Err(ServiceError::new(
                    "The mail provider returned an invalid response.",
                    StatusCode::BAD_GATEWAY,
                    "mail:smtp",
                ));
            };
            result_object.insert("manual_handoff".to_string(), Value::Bool(false));
            Ok(Json(result))
        }
        Err(e) if e.source == "mail:smtp" => Ok(Json(serde_json::json!({
            "delivered": false,
            "manual_handoff": true,
            "reason": e.message,
            "code": code,
            "note": "The invitation already exists in the database; only the email did not go out.",
        }))),
        Err(e) => Err(e),
    }
}

fn require_token(_state: &Arc<AppState>) -> ServiceResult<String> {
    REQUEST_BEARER_TOKEN
        .try_with(Clone::clone)
        .ok()
        .flatten()
        .filter(|token| !token.is_empty())
        .ok_or_else(|| {
            ServiceError::new(
                "Sign in first: this request needs your access token so row-level security can decide what you may see.",
                StatusCode::UNAUTHORIZED,
                "supabase",
            )
        })
}

fn workspace_query(
    params: &HashMap<String, String>,
    state: &Arc<AppState>,
) -> ServiceResult<(String, String)> {
    let token = require_token(state)?;
    let business_id = params
        .get("business_id")
        .map(|s| s.trim())
        .unwrap_or("")
        .to_string();
    if !uuid::Uuid::parse_str(&business_id).is_ok() {
        return Err(ServiceError::new(
            "business_id must be a UUID.",
            StatusCode::BAD_REQUEST,
            "pulse",
        ));
    }
    Ok((token, business_id))
}

fn in_filter(values: &[Value]) -> String {
    let ids: Vec<String> = values
        .iter()
        .filter_map(|v| v.as_str().map(|s| s.to_string()))
        .collect();
    format!("in.({})", ids.join(","))
}

fn in_filter_values(values: &[String]) -> String {
    format!("in.({})", values.join(","))
}

const ORDER_COLUMNS: &str = "id,business_id,reference,status,source,service_type,description,parcel_details,pickup_text,destination_text,pickup_location_id,destination_location_id,requested_at,scheduled_at,promised_at,price_amount,currency,payment_status,payment_method,customer_id,tracking_token,created_at,status_changed_at";
const SHIPMENT_COLUMNS: &str = "id,pulse_shipment_id,order_id,business_id,originator_business_id,current_status,last_verified_event_at,last_verified_location,last_event_received_at,created_at,updated_at";
const SHIPMENT_EVENT_COLUMNS: &str = "event_id,shipment_id,event_type,source_type,occurred_at,received_at,location,latitude,longitude,verification_status,order_status_from,order_status_to,metadata";
const SHIPMENT_ORDER_COLUMNS: &str = "id,reference,status,service_type,pickup_text,destination_text,requested_at,scheduled_at,price_amount,currency";

const MIRROR_EDGES: &[(&str, &[&str])] = &[
    (
        "requested",
        &[
            "under_review",
            "quoted",
            "accepted",
            "assigned",
            "cancelled",
            "failed",
        ],
    ),
    ("under_review", &["quoted", "cancelled", "failed"]),
    (
        "quoted",
        &[
            "awaiting_customer_approval",
            "accepted",
            "cancelled",
            "failed",
        ],
    ),
    (
        "awaiting_customer_approval",
        &["accepted", "cancelled", "failed"],
    ),
    ("accepted", &["assigned", "cancelled", "failed"]),
    ("assigned", &["driver_accepted", "cancelled", "failed"]),
    (
        "driver_accepted",
        &["driver_arrived", "at_pickup", "cancelled", "failed"],
    ),
    (
        "driver_arrived",
        &["at_pickup", "pickup_attempt_failed", "cancelled", "failed"],
    ),
    (
        "at_pickup",
        &["picked_up", "pickup_attempt_failed", "cancelled", "failed"],
    ),
    ("picked_up", &["in_transit", "cancelled", "failed"]),
    (
        "in_transit",
        &["arrival_attempted", "delivered", "cancelled", "failed"],
    ),
    (
        "arrival_attempted",
        &["in_transit", "delivered", "failed", "cancelled"],
    ),
    (
        "pickup_attempt_failed",
        &["requested", "assigned", "cancelled", "failed"],
    ),
    ("delivered", &["completed"]),
    ("completed", &[]),
    ("cancelled", &[]),
    ("failed", &[]),
];

const DRIVER_STAGES: &[&str] = &[
    "assigned",
    "driver_accepted",
    "driver_arrived",
    "at_pickup",
    "picked_up",
    "in_transit",
    "arrival_attempted",
    "delivered",
];

const ALLOWED_RPC: &[&str] = &[
    "create_business",
    "invite_worker",
    "accept_invitation",
    "register_device",
    "create_delivery_order",
    "create_delivery_order_with_locations",
    "assign_driver",
    "cancel_assignment",
    "respond_to_assignment",
    "record_delivery_attempt",
    "capture_proof_of_delivery",
    "set_driver_availability",
    "browse_carriers",
    "create_delivery_offer",
    "respond_to_offer",
    "withdraw_offer",
    "expire_stale_offers",
    "record_shipment_event",
    "mark_notification_read",
];

const PATCHABLE_COLUMNS: &[&str] = &[
    "status",
    "price_amount",
    "currency",
    "payment_status",
    "payment_method",
    "scheduled_at",
    "promised_at",
    "internal_notes",
    "cancel_reason",
];

async fn edges_for(
    _state: &Arc<AppState>,
    token: &str,
    db: &Supabase,
) -> ServiceResult<HashMap<String, Vec<Value>>> {
    match db
        .rpc("order_transition_edges", &Value::Null, Some(token), false)
        .await
    {
        Ok(rows) => {
            let mut edges = HashMap::new();
            if let Some(arr) = rows.as_array() {
                for row in arr {
                    let from = row
                        .get("from_status")
                        .and_then(|v| v.as_str())
                        .unwrap_or("");
                    let to = row.get("to_status").and_then(|v| v.as_str()).unwrap_or("");
                    edges
                        .entry(from.to_string())
                        .or_insert_with(Vec::new)
                        .push(Value::String(to.to_string()));
                }
            }

            Ok(edges)
        }
        Err(_) => {
            let mut edges = HashMap::new();
            for (from, tos) in MIRROR_EDGES {
                edges.insert(
                    from.to_string(),
                    tos.iter().map(|t| Value::String(t.to_string())).collect(),
                );
            }
            Ok(edges)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{body::Body, http::Request};
    use tower::ServiceExt;

    fn test_app_with_env(env: HashMap<String, String>) -> Router {
        let state = Arc::new(AppState {
            config: Arc::new(Config {
                env,
                dotenv_keys: Vec::new(),
            }),
            database: None,
        });
        routes().with_state(state)
    }

    fn test_app() -> Router {
        test_app_with_env(HashMap::new())
    }

    #[tokio::test]
    async fn protected_route_rejects_missing_bearer_token() {
        let response = test_app()
            .oneshot(
                Request::builder()
                    .uri("/api/businesses")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn protected_route_rejects_non_bearer_authorization() {
        let response = test_app()
            .oneshot(
                Request::builder()
                    .uri("/api/businesses")
                    .header(AUTHORIZATION, "Basic dXNlcjpwYXNz")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn whatsapp_webhook_fails_closed_without_a_configured_secret() {
        let response = test_app()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/webhooks/whatsapp")
                    .body(Body::from("{"))
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
    }

    #[tokio::test]
    async fn oauth_start_uses_validated_origin_and_host_headers() {
        let env = HashMap::from([
            (
                "SUPABASE_URL".to_string(),
                "https://demo.supabase.co".to_string(),
            ),
            ("SUPABASE_ANON_KEY".to_string(), "public-key".to_string()),
        ]);
        let response = test_app_with_env(env)
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/auth/oauth/google")
                    .header("origin", "https://app.pulse.test")
                    .header("host", "app.pulse.test")
                    .header("content-type", "application/json")
                    .body(Body::from("{}"))
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::OK);
        let body = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        let body: Value = serde_json::from_slice(&body).unwrap();
        let authorization_url = body
            .get("authorization_url")
            .and_then(Value::as_str)
            .unwrap();
        let parsed_url = reqwest::Url::parse(authorization_url).unwrap();
        assert_eq!(
            parsed_url
                .query_pairs()
                .find(|(key, _)| key == "redirect_to")
                .map(|(_, value)| value.into_owned())
                .as_deref(),
            Some("https://app.pulse.test/")
        );
    }

    #[tokio::test]
    async fn oauth_start_rejects_origin_not_matching_request_host() {
        let env = HashMap::from([
            (
                "SUPABASE_URL".to_string(),
                "https://demo.supabase.co".to_string(),
            ),
            ("SUPABASE_ANON_KEY".to_string(), "public-key".to_string()),
        ]);
        let response = test_app_with_env(env)
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/auth/oauth/google")
                    .header("origin", "https://attacker.example")
                    .header("host", "app.pulse.test")
                    .header("content-type", "application/json")
                    .body(Body::from("{}"))
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    }
}
