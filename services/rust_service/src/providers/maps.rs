use crate::config::Config;
use crate::error::{ServiceError, ServiceResult};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

const NOMINATIM_SEARCH: &str = "https://nominatim.openstreetmap.org/search";
const NOMINATIM_REVERSE: &str = "https://nominatim.openstreetmap.org/reverse";
const MAPBOX_GEO: &str = "https://api.mapbox.com/geocoding/v5/mapbox.places/{q}.json";
const MAPBOX_AUTOCOMPLETE: &str =
    "https://api.mapbox.com/geocoding/v5/mapbox.places-autocomplete/{q}.json";
const MAPBOX_ROUTE: &str = "https://api.mapbox.com/directions/v5/mapbox/driving/{coords}";
const GOOGLE_GEO: &str = "https://maps.googleapis.com/maps/api/geocode/json";
const GOOGLE_ROUTE: &str = "https://maps.googleapis.com/maps/api/directions/json";

static LAST_NOMINATIM: Mutex<Option<Instant>> = Mutex::new(None);

fn throttle_nominatim() -> ServiceResult<()> {
    let now = Instant::now();
    let mut last_request = LAST_NOMINATIM.lock().map_err(|_| {
        ServiceError::new(
            "Nominatim request limiter is unavailable.",
            reqwest::StatusCode::INTERNAL_SERVER_ERROR,
            "maps:nominatim",
        )
    })?;
    if let Some(last) = *last_request {
        let elapsed = now.duration_since(last);
        if elapsed < Duration::from_millis(1100) {
            let wait = Duration::from_millis(1100) - elapsed;
            return Err(ServiceError::new(
                format!(
                    "Nominatim's usage policy allows one request per second; retry in {:.1}s.",
                    wait.as_secs_f64()
                ),
                reqwest::StatusCode::TOO_MANY_REQUESTS,
                "maps:nominatim",
            ));
        }
    }
    *last_request = Some(now);
    Ok(())
}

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

fn token(cfg: &Config, primary: &str, key: &str, key_name: &str) -> ServiceResult<String> {
    let token = cfg.get(primary);
    let fallback = if primary.to_lowercase().contains(key) {
        String::new()
    } else {
        cfg.get(key_name)
    };
    let token = if !token.is_empty() { token } else { fallback };
    if token.is_empty() {
        return Err(ServiceError::new(
            format!("maps:{key} is not configured: set {primary}"),
            reqwest::StatusCode::SERVICE_UNAVAILABLE,
            format!("maps:{key}"),
        ));
    }
    Ok(token)
}

pub async fn geocode(cfg: &Config, text: &str) -> ServiceResult<Value> {
    let query = text.trim();
    if query.len() < 3 {
        return Err(ServiceError::new(
            "Give at least 3 characters of address text.",
            reqwest::StatusCode::BAD_REQUEST,
            "maps",
        ));
    }

    let client = reqwest::Client::new();
    let provider = cfg.maps_provider();

    match provider.as_str() {
        "mapbox" => geo_mapbox(&client, cfg, query).await,
        "google" => geo_google(&client, cfg, query).await,
        "osrm" => Err(ServiceError::new(
            "OSRM routes but does not geocode. Set MAPS_PROVIDER=nominatim for address lookup, or use mapbox/google for both.",
            reqwest::StatusCode::NOT_IMPLEMENTED,
            "maps:osrm",
        )),
        _ => geo_nominatim(&client, cfg, query).await,
    }
}

pub async fn suggest(cfg: &Config, text: &str, limit: usize) -> ServiceResult<Value> {
    let query = text.trim();
    let limit = limit.clamp(1, 10);
    let provider = cfg.maps_provider();

    if query.len() < 3 {
        return Ok(serde_json::json!({
            "provider": provider,
            "query": query,
            "candidates": [],
            "note": "Type at least 3 characters.",
        }));
    }

    let candidates = match provider.as_str() {
        "mapbox" => suggest_mapbox(&client(), cfg, query, limit).await?,
        "google" => suggest_google(&client(), cfg, query, limit).await?,
        "osrm" => {
            return Ok(serde_json::json!({
                "provider": "osrm",
                "query": query,
                "candidates": [],
                "note": "Address lookup is off because MAPS_PROVIDER=osrm, which routes but cannot geocode. Use nominatim, mapbox or google for suggestions.",
            }));
        }
        _ => suggest_nominatim(&client(), cfg, query, limit).await?,
    };

    Ok(serde_json::json!({
        "provider": provider,
        "query": query,
        "candidates": candidates,
    }))
}

fn client() -> reqwest::Client {
    reqwest::Client::new()
}

async fn suggest_nominatim(
    client: &reqwest::Client,
    cfg: &Config,
    query: &str,
    limit: usize,
) -> ServiceResult<Vec<Value>> {
    let user_agent = cfg.get("NOMINATIM_USER_AGENT");
    if user_agent.is_empty() {
        return Err(ServiceError::new(
            "maps:nominatim is not configured: set NOMINATIM_USER_AGENT",
            reqwest::StatusCode::SERVICE_UNAVAILABLE,
            "maps:nominatim",
        ));
    }
    throttle_nominatim()?;

    let mut params: HashMap<&str, String> = HashMap::new();
    params.insert("q", query.to_string());
    params.insert("format", "jsonv2".to_string());
    params.insert("addressdetails", "1".to_string());
    params.insert("limit", limit.to_string());
    if !cfg.get("GEO_COUNTRY_CODES").is_empty() {
        params.insert("countrycodes", cfg.get("GEO_COUNTRY_CODES"));
    }

    let response = client
        .get(NOMINATIM_SEARCH)
        .header("User-Agent", &user_agent)
        .query(&params)
        .send()
        .await
        .map_err(|e| {
            ServiceError::new(
                format!("Nominatim suggest unreachable: {e}"),
                reqwest::StatusCode::BAD_GATEWAY,
                "maps:nominatim",
            )
        })?;

    if response.status() != reqwest::StatusCode::OK {
        return Ok(vec![]);
    }

    let body: Value = response.json().await.unwrap_or(Value::Null);
    let hits = body.as_array().cloned().unwrap_or_default();

    Ok(hits
        .iter()
        .filter_map(|hit| {
            let lat = hit.get("lat")?.as_str()?.parse::<f64>().ok()?;
            let lng = hit.get("lon")?.as_str()?.parse::<f64>().ok()?;
            Some(serde_json::json!({
                "label": hit.get("display_name")?.as_str().unwrap_or(query),
                "lat": lat,
                "lng": lng,
                "kind": hit.get("type")?.as_str().unwrap_or("place"),
                "provider": "nominatim",
            }))
        })
        .collect())
}

async fn suggest_mapbox(
    client: &reqwest::Client,
    cfg: &Config,
    query: &str,
    limit: usize,
) -> ServiceResult<Vec<Value>> {
    let token = token(cfg, "MAPBOX_ACCESS_TOKEN", "mapbox", "MAPS_API_KEY")?;
    let url = MAPBOX_AUTOCOMPLETE.replace("{q}", &urlencoding::encode(query));
    let mut params: HashMap<&str, String> = HashMap::new();
    params.insert("access_token", token);
    params.insert("autocomplete", "true".to_string());
    params.insert("limit", limit.to_string());
    if !cfg.get("GEO_COUNTRY_CODES").is_empty() {
        params.insert("country", cfg.get("GEO_COUNTRY_CODES"));
    }

    let response = client.get(&url).query(&params).send().await.map_err(|e| {
        ServiceError::new(
            format!("Mapbox suggest unreachable: {e}"),
            reqwest::StatusCode::BAD_GATEWAY,
            "maps:mapbox",
        )
    })?;

    if response.status() != reqwest::StatusCode::OK {
        return Ok(vec![]);
    }

    let body: Value = response.json().await.unwrap_or(Value::Null);
    let features = body
        .get("features")
        .and_then(|f| f.as_array())
        .map(Vec::as_slice)
        .unwrap_or(&[]);

    Ok(features
        .iter()
        .filter_map(|feature| {
            let centre = feature.get("center")?.as_array()?;
            if centre.len() < 2 {
                return None;
            }
            let lng = centre[0].as_f64()?;
            let lat = centre[1].as_f64()?;
            let place_type = feature
                .get("place_type")
                .and_then(|p| p.as_array())
                .and_then(|arr| arr.first())
                .and_then(|t| t.as_str())
                .unwrap_or("place");
            Some(serde_json::json!({
                "label": feature.get("place_name")?.as_str().unwrap_or(query),
                "lat": lat,
                "lng": lng,
                "kind": place_type,
                "provider": "mapbox",
            }))
        })
        .collect())
}

async fn suggest_google(
    client: &reqwest::Client,
    cfg: &Config,
    query: &str,
    limit: usize,
) -> ServiceResult<Vec<Value>> {
    let key = token(cfg, "GOOGLE_MAPS_API_KEY", "google", "MAPS_API_KEY")?;
    let mut params: HashMap<&str, String> = HashMap::new();
    params.insert("address", query.to_string());
    params.insert("key", key);

    let response = client
        .get(GOOGLE_GEO)
        .query(&params)
        .send()
        .await
        .map_err(|e| {
            ServiceError::new(
                format!("Google suggest unreachable: {e}"),
                reqwest::StatusCode::BAD_GATEWAY,
                "maps:google",
            )
        })?;

    if response.status() != reqwest::StatusCode::OK {
        return Ok(vec![]);
    }

    let body: Value = response.json().await.unwrap_or(Value::Null);
    let results = body
        .get("results")
        .and_then(|r| r.as_array())
        .map(Vec::as_slice)
        .unwrap_or(&[]);

    Ok(results
        .iter()
        .take(limit)
        .filter_map(|item| {
            let location = item.get("geometry")?.get("location")?;
            let lat = location.get("lat")?.as_f64()?;
            let lng = location.get("lng")?.as_f64()?;
            let types = item
                .get("types")
                .and_then(|t| t.as_array())
                .and_then(|arr| arr.first())
                .and_then(|t| t.as_str())
                .unwrap_or("place");
            Some(serde_json::json!({
                "label": item.get("formatted_address")?.as_str().unwrap_or(query),
                "lat": lat,
                "lng": lng,
                "kind": types,
                "provider": "google",
            }))
        })
        .collect())
}

async fn geo_nominatim(
    client: &reqwest::Client,
    cfg: &Config,
    query: &str,
) -> ServiceResult<Value> {
    let user_agent = cfg.get("NOMINATIM_USER_AGENT");
    if user_agent.is_empty() {
        return Err(ServiceError::new(
            "maps:nominatim is not configured: set NOMINATIM_USER_AGENT",
            reqwest::StatusCode::SERVICE_UNAVAILABLE,
            "maps:nominatim",
        ));
    }
    throttle_nominatim()?;

    let mut params: HashMap<&str, String> = HashMap::new();
    params.insert("q", query.to_string());
    params.insert("format", "jsonv2".to_string());
    params.insert("limit", "1".to_string());
    if !cfg.get("GEO_COUNTRY_CODES").is_empty() {
        params.insert("countrycodes", cfg.get("GEO_COUNTRY_CODES"));
    }

    let response = client
        .get(NOMINATIM_SEARCH)
        .header("User-Agent", &user_agent)
        .query(&params)
        .send()
        .await
        .map_err(|e| {
            ServiceError::new(
                format!("Nominatim geocode unreachable: {e}"),
                reqwest::StatusCode::BAD_GATEWAY,
                "maps:nominatim",
            )
        })?;

    if response.status() != reqwest::StatusCode::OK {
        return Err(ServiceError::new(
            format!("Nominatim found no match for {query:?}"),
            reqwest::StatusCode::NOT_FOUND,
            "maps:nominatim",
        ));
    }

    let body: Value = response.json().await.unwrap_or(Value::Null);
    let hits = body.as_array().cloned().unwrap_or_default();
    let hit = hits.first().ok_or_else(|| {
        ServiceError::new(
            format!("Nominatim found no match for {query:?}"),
            reqwest::StatusCode::NOT_FOUND,
            "maps:nominatim",
        )
    })?;

    let lat = hit
        .get("lat")
        .and_then(Value::as_str)
        .and_then(|value| value.parse::<f64>().ok())
        .ok_or_else(|| {
            ServiceError::new(
                "Nominatim returned an invalid latitude.",
                reqwest::StatusCode::BAD_GATEWAY,
                "maps:nominatim",
            )
        })?;
    let lng = hit
        .get("lon")
        .and_then(Value::as_str)
        .and_then(|value| value.parse::<f64>().ok())
        .ok_or_else(|| {
            ServiceError::new(
                "Nominatim returned an invalid longitude.",
                reqwest::StatusCode::BAD_GATEWAY,
                "maps:nominatim",
            )
        })?;
    Ok(serde_json::json!({
        "provider": "nominatim",
        "query": query,
        "lat": lat,
        "lng": lng,
        "display_name": hit.get("display_name"),
        "mode": "provider_geocode",
    }))
}

async fn geo_mapbox(client: &reqwest::Client, cfg: &Config, query: &str) -> ServiceResult<Value> {
    let token = token(cfg, "MAPBOX_ACCESS_TOKEN", "mapbox", "MAPS_API_KEY")?;
    let url = MAPBOX_GEO.replace("{q}", &urlencoding::encode(query));
    let mut params: HashMap<&str, String> = HashMap::new();
    params.insert("access_token", token);
    params.insert("limit", "1".to_string());
    params.insert("types", "address,street,place".to_string());

    let response = client.get(&url).query(&params).send().await.map_err(|e| {
        ServiceError::new(
            format!("Mapbox geocode unreachable: {e}"),
            reqwest::StatusCode::BAD_GATEWAY,
            "maps:mapbox",
        )
    })?;

    if response.status() != reqwest::StatusCode::OK {
        let body: Value = response.json().await.unwrap_or(Value::Null);
        let message = body
            .get("error")
            .and_then(|e| e.get("message"))
            .and_then(|m| m.as_str())
            .unwrap_or("Mapbox returned no match")
            .to_string();
        return Err(ServiceError::new(
            message,
            reqwest::StatusCode::BAD_GATEWAY,
            "maps:mapbox",
        ));
    }

    let body: Value = response.json().await.unwrap_or(Value::Null);
    let features = body
        .get("features")
        .and_then(|f| f.as_array())
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let feature = features.first().ok_or_else(|| {
        ServiceError::new(
            "Mapbox returned no match",
            reqwest::StatusCode::BAD_GATEWAY,
            "maps:mapbox",
        )
    })?;
    let centre = feature
        .get("center")
        .and_then(|c| c.as_array())
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    if centre.len() != 2 {
        return Err(ServiceError::new(
            "Mapbox returned no match",
            reqwest::StatusCode::BAD_GATEWAY,
            "maps:mapbox",
        ));
    }

    Ok(serde_json::json!({
        "provider": "mapbox",
        "query": query,
        "lat": centre[1],
        "lng": centre[0],
        "display_name": feature.get("place_name"),
        "mode": "provider_geocode",
    }))
}

async fn geo_google(client: &reqwest::Client, cfg: &Config, query: &str) -> ServiceResult<Value> {
    let key = token(cfg, "GOOGLE_MAPS_API_KEY", "google", "MAPS_API_KEY")?;
    let mut params: HashMap<&str, String> = HashMap::new();
    params.insert("address", query.to_string());
    params.insert("key", key);

    let response = client
        .get(GOOGLE_GEO)
        .query(&params)
        .send()
        .await
        .map_err(|e| {
            ServiceError::new(
                format!("Google geocode unreachable: {e}"),
                reqwest::StatusCode::BAD_GATEWAY,
                "maps:google",
            )
        })?;

    if response.status() != reqwest::StatusCode::OK {
        let body: Value = response.json().await.unwrap_or(Value::Null);
        let message = body
            .get("error_message")
            .and_then(|m| m.as_str())
            .unwrap_or("Google geocoding failed")
            .to_string();
        return Err(ServiceError::new(
            message,
            reqwest::StatusCode::BAD_GATEWAY,
            "maps:google",
        ));
    }

    let body: Value = response.json().await.unwrap_or(Value::Null);
    let results = body
        .get("results")
        .and_then(|r| r.as_array())
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let result = results.first().ok_or_else(|| {
        ServiceError::new(
            "Google geocoding failed",
            reqwest::StatusCode::BAD_GATEWAY,
            "maps:google",
        )
    })?;
    let location = result
        .get("geometry")
        .and_then(|g| g.get("location"))
        .unwrap_or(&Value::Null);

    Ok(serde_json::json!({
        "provider": "google",
        "query": query,
        "lat": location.get("lat"),
        "lng": location.get("lng"),
        "display_name": result.get("formatted_address"),
        "mode": "provider_geocode",
    }))
}

pub async fn route(cfg: &Config, origin: &Value, destination: &Value) -> ServiceResult<Value> {
    let origin_lat = origin.get("lat").and_then(|v| v.as_f64()).ok_or_else(|| {
        ServiceError::new(
            "origin has no coordinates.",
            reqwest::StatusCode::BAD_REQUEST,
            "maps",
        )
    })?;
    let origin_lng = origin.get("lng").and_then(|v| v.as_f64()).ok_or_else(|| {
        ServiceError::new(
            "origin has no coordinates.",
            reqwest::StatusCode::BAD_REQUEST,
            "maps",
        )
    })?;
    let dest_lat = destination
        .get("lat")
        .and_then(|v| v.as_f64())
        .ok_or_else(|| {
            ServiceError::new(
                "destination has no coordinates.",
                reqwest::StatusCode::BAD_REQUEST,
                "maps",
            )
        })?;
    let dest_lng = destination
        .get("lng")
        .and_then(|v| v.as_f64())
        .ok_or_else(|| {
            ServiceError::new(
                "destination has no coordinates.",
                reqwest::StatusCode::BAD_REQUEST,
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
                reqwest::StatusCode::BAD_REQUEST,
                "maps",
            ));
        }
    }

    let provider = cfg.maps_provider();
    let client = client();

    let result = match provider.as_str() {
        "mapbox" => route_mapbox(&client, cfg, origin_lng, origin_lat, dest_lng, dest_lat).await?,
        "google" => route_google(&client, cfg, origin_lat, origin_lng, dest_lat, dest_lng).await?,
        "osrm" => route_osrm(&client, cfg, origin_lng, origin_lat, dest_lng, dest_lat).await?,
        _ => straight_line(origin_lat, origin_lng, dest_lat, dest_lng),
    };

    Ok(result)
}

async fn route_mapbox(
    client: &reqwest::Client,
    cfg: &Config,
    origin_lng: f64,
    origin_lat: f64,
    dest_lng: f64,
    dest_lat: f64,
) -> ServiceResult<Value> {
    let token = token(cfg, "MAPBOX_ACCESS_TOKEN", "mapbox", "MAPS_API_KEY")?;
    let coords = format!("{origin_lng},{origin_lat};{dest_lng},{dest_lat}");
    let url = MAPBOX_ROUTE.replace("{coords}", &coords);
    let mut params: HashMap<&str, String> = HashMap::new();
    params.insert("access_token", token);
    params.insert("overview", "false".to_string());

    let response = client.get(&url).query(&params).send().await.map_err(|e| {
        ServiceError::new(
            format!("Mapbox route unreachable: {e}"),
            reqwest::StatusCode::BAD_GATEWAY,
            "maps:mapbox",
        )
    })?;

    if response.status() != reqwest::StatusCode::OK {
        let body: Value = response.json().await.unwrap_or(Value::Null);
        let message = body
            .get("message")
            .and_then(|m| m.as_str())
            .unwrap_or("Mapbox directions failed")
            .to_string();
        return Err(ServiceError::new(
            message,
            reqwest::StatusCode::BAD_GATEWAY,
            "maps:mapbox",
        ));
    }

    let body: Value = response.json().await.unwrap_or(Value::Null);
    let routes = body
        .get("routes")
        .and_then(|r| r.as_array())
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let route = routes.first().ok_or_else(|| {
        ServiceError::new(
            "Mapbox returned no route",
            reqwest::StatusCode::BAD_GATEWAY,
            "maps:mapbox",
        )
    })?;

    let distance = route
        .get("distance")
        .and_then(|d| d.as_f64())
        .unwrap_or(0.0)
        / 1000.0;
    let duration = route
        .get("duration")
        .and_then(|d| d.as_f64())
        .unwrap_or(0.0)
        / 60.0;

    Ok(shape("mapbox", distance, duration))
}

async fn route_google(
    client: &reqwest::Client,
    cfg: &Config,
    origin_lat: f64,
    origin_lng: f64,
    dest_lat: f64,
    dest_lng: f64,
) -> ServiceResult<Value> {
    let key = token(cfg, "GOOGLE_MAPS_API_KEY", "google", "MAPS_API_KEY")?;
    let mut params = HashMap::new();
    params.insert("origin", format!("{origin_lat},{origin_lng}"));
    params.insert("destination", format!("{dest_lat},{dest_lng}"));
    params.insert("key", key);

    let response = client
        .get(GOOGLE_ROUTE)
        .query(&params)
        .send()
        .await
        .map_err(|e| {
            ServiceError::new(
                format!("Google route unreachable: {e}"),
                reqwest::StatusCode::BAD_GATEWAY,
                "maps:google",
            )
        })?;

    if response.status() != reqwest::StatusCode::OK {
        let body: Value = response.json().await.unwrap_or(Value::Null);
        let message = body
            .get("error_message")
            .and_then(|m| m.as_str())
            .unwrap_or("Google routes failed")
            .to_string();
        return Err(ServiceError::new(
            message,
            reqwest::StatusCode::BAD_GATEWAY,
            "maps:google",
        ));
    }

    let body: Value = response.json().await.unwrap_or(Value::Null);
    let legs = body
        .get("routes")
        .and_then(|r| r.as_array())
        .and_then(|arr| arr.first())
        .and_then(|r| r.get("legs"))
        .and_then(|l| l.as_array())
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let leg = legs.first().ok_or_else(|| {
        ServiceError::new(
            "Google returned no route legs",
            reqwest::StatusCode::BAD_GATEWAY,
            "maps:google",
        )
    })?;
    let distance = leg
        .get("distance")
        .and_then(|d| d.get("value"))
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0)
        / 1000.0;
    let duration = leg
        .get("duration_in_traffic")
        .or_else(|| leg.get("duration"))
        .and_then(|d| d.get("value"))
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0)
        / 60.0;

    Ok(shape("google", distance, duration))
}

async fn route_osrm(
    client: &reqwest::Client,
    cfg: &Config,
    origin_lng: f64,
    origin_lat: f64,
    dest_lng: f64,
    dest_lat: f64,
) -> ServiceResult<Value> {
    let base = cfg.get("OSRM_BASE_URL");
    if base.is_empty() {
        return Err(ServiceError::new(
            "maps:osrm is not configured: set OSRM_BASE_URL",
            reqwest::StatusCode::SERVICE_UNAVAILABLE,
            "maps:osrm",
        ));
    }
    let base = base.trim_end_matches('/');
    let coords = format!("{origin_lng},{origin_lat};{dest_lng},{dest_lat}");
    let url = format!("{base}/route/v1/driving/{coords}");
    let mut params = HashMap::new();
    params.insert("overview", "false");

    let response = client.get(&url).query(&params).send().await.map_err(|e| {
        ServiceError::new(
            format!("OSRM route unreachable: {e}"),
            reqwest::StatusCode::BAD_GATEWAY,
            "maps:osrm",
        )
    })?;

    if response.status() != reqwest::StatusCode::OK {
        return Err(ServiceError::new(
            "OSRM returned no route",
            reqwest::StatusCode::BAD_GATEWAY,
            "maps:osrm",
        ));
    }

    let body: Value = response.json().await.unwrap_or(Value::Null);
    let routes = body
        .get("routes")
        .and_then(|r| r.as_array())
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let route = routes.first().ok_or_else(|| {
        ServiceError::new(
            "OSRM returned no route",
            reqwest::StatusCode::BAD_GATEWAY,
            "maps:osrm",
        )
    })?;

    let distance = route
        .get("distance")
        .and_then(|d| d.as_f64())
        .unwrap_or(0.0)
        / 1000.0;
    let duration = route
        .get("duration")
        .and_then(|d| d.as_f64())
        .unwrap_or(0.0)
        / 60.0;

    Ok(shape("osrm", distance, duration))
}

fn straight_line(origin_lat: f64, origin_lng: f64, dest_lat: f64, dest_lng: f64) -> Value {
    let km = great_circle_km((origin_lat, origin_lng), (dest_lat, dest_lng));
    serde_json::json!({
        "provider": "none",
        "distance_km": (km * 100.0).round() / 100.0,
        "duration_minutes": None::<f64>,
        "mode": "straight_line_estimate",
        "note": "No routing provider configured, so this is straight-line distance only and there is no ETA. Set MAPS_PROVIDER plus MAPBOX_ACCESS_TOKEN, GOOGLE_MAPS_API_KEY, or OSRM_BASE_URL.",
    })
}

fn shape(provider: &str, km: f64, minutes: f64) -> Value {
    serde_json::json!({
        "provider": provider,
        "distance_km": (km * 100.0).round() / 100.0,
        "duration_minutes": (minutes * 10.0).round() / 10.0,
        "mode": "provider_route",
        "note": "Road routing from the configured provider.",
    })
}

fn great_circle_km(a: (f64, f64), b: (f64, f64)) -> f64 {
    let lat1 = a.0.to_radians();
    let lon1 = a.1.to_radians();
    let lat2 = b.0.to_radians();
    let lon2 = b.1.to_radians();
    let dlat = lat2 - lat1;
    let dlon = lon2 - lon1;
    let h = (dlat / 2.0).sin().powi(2) + lat1.cos() * lat2.cos() * (dlon / 2.0).sin().powi(2);
    2.0 * 6371.0 * h.sqrt().asin()
}

pub async fn reverse(cfg: &Config, lat: f64, lng: f64) -> ServiceResult<Value> {
    let provider = cfg.maps_provider();
    match provider.as_str() {
        "nominatim" => reverse_nominatim(&client(), cfg, lat, lng).await,
        "mapbox" => reverse_mapbox(&client(), cfg, lat, lng).await,
        _ => Err(ServiceError::new(
            format!("Reverse geocoding is not supported for provider {provider:?}. Set MAPS_PROVIDER=nominatim or mapbox."),
            reqwest::StatusCode::NOT_IMPLEMENTED,
            "maps",
        )),
    }
}

async fn reverse_nominatim(
    client: &reqwest::Client,
    cfg: &Config,
    lat: f64,
    lng: f64,
) -> ServiceResult<Value> {
    let user_agent = cfg.get("NOMINATIM_USER_AGENT");
    if user_agent.is_empty() {
        return Err(ServiceError::new(
            "maps:nominatim is not configured: set NOMINATIM_USER_AGENT",
            reqwest::StatusCode::SERVICE_UNAVAILABLE,
            "maps:nominatim",
        ));
    }
    throttle_nominatim()?;

    let mut params: HashMap<&str, String> = HashMap::new();
    params.insert("lat", lat.to_string());
    params.insert("lon", lng.to_string());
    params.insert("format", "jsonv2".to_string());
    params.insert("zoom", "18".to_string());
    params.insert("addressdetails", "1".to_string());

    let response = client
        .get(NOMINATIM_REVERSE)
        .header("User-Agent", &user_agent)
        .query(&params)
        .send()
        .await
        .map_err(|e| {
            ServiceError::new(
                format!("Nominatim reverse unreachable: {e}"),
                reqwest::StatusCode::BAD_GATEWAY,
                "maps:nominatim",
            )
        })?;

    if response.status() != reqwest::StatusCode::OK {
        return Err(ServiceError::new(
            "Nominatim reverse geocode failed",
            reqwest::StatusCode::BAD_GATEWAY,
            "maps:nominatim",
        ));
    }

    let body: Value = response.json().await.unwrap_or(Value::Null);
    let address = body.get("address").unwrap_or(&Value::Null);

    Ok(serde_json::json!({
        "provider": "nominatim",
        "latitude": lat,
        "longitude": lng,
        "label": body.get("display_name").and_then(|d| d.as_str()).unwrap_or(&format!("{lat:.5}, {lng:.5}")),
        "components": {
            "house_number": address.get("house_number"),
            "road": address.get("road"),
            "suburb": address.get("suburb"),
            "city": address.get("city").or_else(|| address.get("town")),
            "state": address.get("state"),
            "postcode": address.get("postcode"),
            "country": address.get("country"),
        },
        "confidence": body.get("importance"),
    }))
}

async fn reverse_mapbox(
    client: &reqwest::Client,
    cfg: &Config,
    lat: f64,
    lng: f64,
) -> ServiceResult<Value> {
    let token = token(cfg, "MAPBOX_ACCESS_TOKEN", "mapbox", "MAPS_API_KEY")?;
    let url = format!("https://api.mapbox.com/geocoding/v5/mapbox.places/{lng},{lat}.json");
    let mut params: HashMap<&str, String> = HashMap::new();
    params.insert("access_token", token);
    params.insert("limit", "1".to_string());

    let response = client.get(&url).query(&params).send().await.map_err(|e| {
        ServiceError::new(
            format!("Mapbox reverse unreachable: {e}"),
            reqwest::StatusCode::BAD_GATEWAY,
            "maps:mapbox",
        )
    })?;

    if response.status() != reqwest::StatusCode::OK {
        return Err(ServiceError::new(
            "Mapbox reverse geocode failed",
            reqwest::StatusCode::BAD_GATEWAY,
            "maps:mapbox",
        ));
    }

    let body: Value = response.json().await.unwrap_or(Value::Null);
    let features = body
        .get("features")
        .and_then(|f| f.as_array())
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let feature = features.first().ok_or_else(|| {
        ServiceError::new(
            "Mapbox returned no reverse match",
            reqwest::StatusCode::BAD_GATEWAY,
            "maps:mapbox",
        )
    })?;

    Ok(serde_json::json!({
        "provider": "mapbox",
        "latitude": lat,
        "longitude": lng,
        "label": feature.get("place_name").and_then(|p| p.as_str()).unwrap_or(&format!("{lat:.5}, {lng:.5}")),
        "components": {},
        "confidence": None::<f64>,
    }))
}
