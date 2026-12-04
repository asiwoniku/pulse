use std::collections::HashMap;
use std::path::Path;

const PLACEHOLDERS: &[&str] = &["", "changeme", "your-key", "todo", "none", "null", "x"];

fn is_real(value: Option<&str>) -> bool {
    match value {
        Some(v) => {
            let trimmed = v.trim();
            !trimmed.is_empty() && !PLACEHOLDERS.contains(&trimmed.to_lowercase().as_str())
        }
        None => false,
    }
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct ProviderStatus {
    pub key: String,
    pub title: String,
    pub unlocks: String,
    pub state: String,
    pub configured: bool,
    pub missing_env: Vec<String>,
    pub optional_env: Vec<String>,
    pub needs_dependency: Vec<String>,
    pub offline_note: String,
    pub docs: String,
}

#[derive(Debug, Clone)]
pub struct Config {
    pub env: HashMap<String, String>,
    pub dotenv_keys: Vec<String>,
}

impl Config {
    pub fn load() -> Result<Self, Box<dyn std::error::Error>> {
        let here = Path::new(env!("CARGO_MANIFEST_DIR"));
        let repo_root = here.parent().unwrap_or(here);
        let dotenv_paths = [
            here.join(".env"),
            repo_root.join(".env"),
            std::env::current_dir()?.join(".env"),
        ];

        let mut env: HashMap<String, String> = std::env::vars().collect();
        let mut dotenv_keys = Vec::new();

        for path in &dotenv_paths {
            if path.is_file() {
                let contents = std::fs::read_to_string(path)?;
                for raw in contents.lines() {
                    let line = raw.trim();
                    if line.is_empty() || line.starts_with('#') || !line.contains('=') {
                        continue;
                    }
                    let Some((key, value)) = line.split_once('=') else {
                        continue;
                    };
                    let key = key.trim();
                    let value = value.trim().trim_matches('"').trim_matches('\'');
                    if !key.is_empty() && !env.contains_key(key) {
                        env.insert(key.to_string(), value.to_string());
                        dotenv_keys.push(key.to_string());
                    }
                }
            }
        }

        Ok(Config { env, dotenv_keys })
    }

    pub fn get(&self, name: &str) -> String {
        self.env
            .get(name)
            .map(|v| v.trim().to_string())
            .unwrap_or_default()
    }

    pub fn has(&self, name: &str) -> bool {
        is_real(self.env.get(name).map(|s| s.as_str()))
    }

    pub fn supabase_url(&self) -> String {
        self.get("SUPABASE_URL").trim_end_matches('/').to_string()
    }

    pub fn database_url(&self) -> String {
        let url = self.get("DATABASE_URL");
        if url.is_empty() {
            self.get("SUPABASE_DB_URL")
        } else {
            url
        }
    }

    pub fn anon_key(&self) -> String {
        self.get("SUPABASE_ANON_KEY")
    }

    pub fn service_role_key(&self) -> String {
        self.get("SUPABASE_SERVICE_ROLE_KEY")
    }

    pub fn maps_provider(&self) -> String {
        self.get("MAPS_PROVIDER").trim().to_lowercase()
    }

    pub fn provider_status(&self) -> Vec<ProviderStatus> {
        let providers = self.provider_definitions();
        providers.into_iter().map(|p| p.status(&self.env)).collect()
    }

    pub fn is_live(&self, key: &str) -> bool {
        self.provider_definitions()
            .iter()
            .any(|p| p.key == key && p.missing(&self.env).is_empty())
    }

    pub fn public_status(&self) -> serde_json::Value {
        let providers = self.provider_status();
        let live: Vec<String> = providers
            .iter()
            .filter(|p| p.configured)
            .map(|p| p.key.clone())
            .collect();
        let missing: Vec<String> = providers
            .iter()
            .filter(|p| !p.configured)
            .map(|p| p.key.clone())
            .collect();

        serde_json::json!({
            "service": "pulse-local",
            "supabase_configured": self.is_live("supabase"),
            "supabase_url_present": !self.supabase_url().is_empty(),
            "using_service_role": self.has("SUPABASE_SERVICE_ROLE_KEY"),
            "active_maps_provider": self.maps_provider(),
            "providers": providers,
            "live": live,
            "missing": missing,
            "dotenv_keys_loaded": self.dotenv_keys,
        })
    }

    fn provider_definitions(&self) -> Vec<ProviderDef> {
        vec![
            ProviderDef {
                key: "supabase".to_string(),
                title: "Supabase project (Postgres + auth)".to_string(),
                unlocks: "every read and every RPC: orders, assignments, transitions, RLS".to_string(),
                requires: vec!["SUPABASE_URL".to_string(), "SUPABASE_ANON_KEY".to_string()],
                docs: "supabase/README.md".to_string(),
                optional: vec!["SUPABASE_SERVICE_ROLE_KEY".to_string()],
                needs_dependency: vec![],
                offline_note: "Nothing live works without this. Operational views stay empty rather than showing sample orders.".to_string(),
            },
            ProviderDef {
                key: "maps:nominatim".to_string(),
                title: "OpenStreetMap Nominatim geocoder".to_string(),
                unlocks: "address text -> coordinates for pickup and destination".to_string(),
                requires: vec!["NOMINATIM_USER_AGENT".to_string()],
                docs: "https://nominatim.org/release-docs/latest/api/Search/".to_string(),
                optional: vec!["GEO_COUNTRY_CODES".to_string()],
                needs_dependency: vec![],
                offline_note: "Free and keyless, but the usage policy requires a real identifying User-Agent and no more than one request per second.".to_string(),
            },
            ProviderDef {
                key: "maps:mapbox".to_string(),
                title: "Mapbox geocoding + directions".to_string(),
                unlocks: "coordinates, distance, and drive-time ETA for a route".to_string(),
                requires: vec!["MAPBOX_ACCESS_TOKEN".to_string()],
                docs: "https://docs.mapbox.com/api/navigation/directions/".to_string(),
                optional: vec!["MAPS_API_KEY".to_string()],
                needs_dependency: vec![],
                offline_note: "Set MAPS_PROVIDER=mapbox to select it as the active provider.".to_string(),
            },
            ProviderDef {
                key: "maps:google".to_string(),
                title: "Google Maps Routes + Geocoding".to_string(),
                unlocks: "coordinates, distance, and traffic-aware ETA".to_string(),
                requires: vec!["GOOGLE_MAPS_API_KEY".to_string()],
                docs: "https://developers.google.com/maps/documentation/routes".to_string(),
                optional: vec!["MAPS_API_KEY".to_string()],
                needs_dependency: vec![],
                offline_note: "Set MAPS_PROVIDER=google. Needs a billing account, so the free monthly credit is a limit worth watching.".to_string(),
            },
            ProviderDef {
                key: "maps:osrm".to_string(),
                title: "Self-hosted or demo OSRM".to_string(),
                unlocks: "distance and ETA with no key at all".to_string(),
                requires: vec!["OSRM_BASE_URL".to_string()],
                docs: "http://project-osrm.org/docs/v5.24.0/api/".to_string(),
                optional: vec![],
                needs_dependency: vec![],
                offline_note: "Set MAPS_PROVIDER=osrm. The public demo server is fine for development and unacceptable in production.".to_string(),
            },
            ProviderDef {
                key: "payments:paystack".to_string(),
                title: "Paystack transaction verification".to_string(),
                unlocks: "checking a payment reference before a human marks it paid".to_string(),
                requires: vec!["PAYSTACK_SECRET_KEY".to_string()],
                docs: "https://paystack.com/docs/api/transaction/#verify".to_string(),
                optional: vec!["PAYSTACK_WEBHOOK_SECRET".to_string()],
                needs_dependency: vec![],
                offline_note: "Recording a payment is still a staff UPDATE of orders.payment_status, decided by guard_order_columns() (0013) and RLS (0015); this only verifies somebody's claim.".to_string(),
            },
            ProviderDef {
                key: "payments:flutterwave".to_string(),
                title: "Flutterwave transaction verification".to_string(),
                unlocks: "checking a transaction id or tx_ref against the provider".to_string(),
                requires: vec!["FLUTTERWAVE_SECRET_KEY".to_string()],
                docs: "https://developer.flutterwave.com/reference/api-verification".to_string(),
                optional: vec![],
                needs_dependency: vec![],
                offline_note: "Same as Paystack: verification informs a human, it does not silently move payment_status.".to_string(),
            },
            ProviderDef {
                key: "whatsapp:parse".to_string(),
                title: "WhatsApp order text parser".to_string(),
                unlocks: "a customer message becomes an order draft, entirely offline".to_string(),
                requires: vec![],
                docs: "docs/api.md".to_string(),
                optional: vec![],
                needs_dependency: vec![],
                offline_note: "Runs on this machine: E.164 phone detection, pickup and destination, item hints. Output is a draft, never a created order.".to_string(),
            },
            ProviderDef {
                key: "whatsapp:cloud".to_string(),
                title: "WhatsApp Cloud API (outbound + webhook)".to_string(),
                unlocks: "sending job updates and receiving inbound messages signed by Meta".to_string(),
                requires: vec!["WHATSAPP_ACCESS_TOKEN".to_string(), "WHATSAPP_PHONE_NUMBER_ID".to_string()],
                docs: "https://developers.facebook.com/docs/whatsapp/cloud-api".to_string(),
                optional: vec!["WHATSAPP_APP_SECRET".to_string()],
                needs_dependency: vec![],
                offline_note: "Without WHATSAPP_APP_SECRET the webhook cannot verify Meta's signature, so inbound deliveries are refused rather than trusted.".to_string(),
            },
            ProviderDef {
                key: "push:fcm".to_string(),
                title: "Firebase Cloud Messaging v1".to_string(),
                unlocks: "driver and dispatcher notifications on the Android app".to_string(),
                requires: vec!["FCM_PROJECT_ID".to_string(), "FIREBASE_SERVICE_ACCOUNT_FILE".to_string()],
                docs: "https://firebase.google.com/docs/cloud-messaging/http-server-protocol".to_string(),
                needs_dependency: vec!["google-auth".to_string()],
                optional: vec![],
                offline_note: "An OAuth2 access token needs an RS256 signature, which the standard library cannot produce. Install google-auth, or keep devices registered and silent.".to_string(),
            },
            ProviderDef {
                key: "mail:smtp".to_string(),
                title: "SMTP for worker invitations".to_string(),
                unlocks: "invitation codes reach the worker instead of being read aloud".to_string(),
                requires: vec!["SMTP_HOST".to_string(), "SMTP_USERNAME".to_string(), "SMTP_PASSWORD".to_string(), "MAIL_FROM".to_string()],
                docs: "https://docs.python.org/3/library/smtplib.html".to_string(),
                optional: vec!["SMTP_PORT".to_string(), "MAIL_INVITE_URL".to_string()],
                needs_dependency: vec![],
                offline_note: "Codes are always created in the database first. Without SMTP the portal displays the code for hand-off and says delivery is manual.".to_string(),
            },
            ProviderDef {
                key: "realtime".to_string(),
                title: "Supabase realtime publication".to_string(),
                unlocks: "push-on-change board instead of a 20 second poll".to_string(),
                requires: vec!["SUPABASE_URL".to_string(), "SUPABASE_ANON_KEY".to_string(), "REALTIME_ENABLED".to_string()],
                docs: "supabase/migrations/0016_privileges_realtime_storage.sql".to_string(),
                optional: vec![],
                needs_dependency: vec![],
                offline_note: "Until 0016 is applied and the publication lists the watched tables, the portal polls and labels itself polling.".to_string(),
            },
        ]
    }
}

struct ProviderDef {
    key: String,
    title: String,
    unlocks: String,
    requires: Vec<String>,
    docs: String,
    optional: Vec<String>,
    needs_dependency: Vec<String>,
    offline_note: String,
}

impl ProviderDef {
    fn missing(&self, env: &HashMap<String, String>) -> Vec<String> {
        self.requires
            .iter()
            .filter(|name| !is_real(env.get(name.as_str()).map(|s| s.as_str())))
            .cloned()
            .collect()
    }

    fn status(&self, env: &HashMap<String, String>) -> ProviderStatus {
        let missing = self.missing(env);
        let provider = env
            .get("MAPS_PROVIDER")
            .map(|s| s.trim().to_lowercase())
            .unwrap_or_default();
        let missing = if self.key.starts_with("maps:")
            && !provider.is_empty()
            && provider.contains(self.key.as_str())
        {
            missing
                .into_iter()
                .filter(|name| {
                    name.ends_with("_API_KEY")
                        && is_real(env.get("MAPS_API_KEY").map(|s| s.as_str()))
                })
                .collect()
        } else {
            missing
        };

        let configured = missing.is_empty();
        let state = if configured {
            "live".to_string()
        } else if !self.needs_dependency.is_empty() {
            "needs_dependency".to_string()
        } else {
            "unconfigured".to_string()
        };

        ProviderStatus {
            key: self.key.clone(),
            title: self.title.clone(),
            unlocks: self.unlocks.clone(),
            state,
            configured,
            missing_env: missing,
            optional_env: self
                .optional
                .iter()
                .filter(|n| is_real(env.get(n.as_str()).map(|s| s.as_str())))
                .cloned()
                .collect(),
            needs_dependency: self.needs_dependency.clone(),
            offline_note: self.offline_note.clone(),
            docs: self.docs.clone(),
        }
    }
}
