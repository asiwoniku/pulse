use crate::config::Config;
use crate::error::{ServiceError, ServiceResult};
use reqwest::header::AUTHORIZATION;
use serde_json::{json, Value};
use sqlx::{postgres::PgPoolOptions, PgPool, Postgres, Transaction};
use std::sync::Arc;
use uuid::Uuid;

pub struct Database {
    pool: PgPool,
    auth_client: reqwest::Client,
    config: Arc<Config>,
}

impl Database {
    pub async fn connect(config: Arc<Config>) -> ServiceResult<Self> {
        let database_url = config.database_url();
        if database_url.is_empty() {
            return Err(ServiceError::new(
                "Set DATABASE_URL or SUPABASE_DB_URL to enable the Rust PostgreSQL data path.",
                reqwest::StatusCode::SERVICE_UNAVAILABLE,
                "postgres",
            ));
        }
        if !config.is_live("supabase") {
            return Err(ServiceError::new(
                "The Rust PostgreSQL path requires SUPABASE_URL and SUPABASE_ANON_KEY to validate user access tokens.",
                reqwest::StatusCode::SERVICE_UNAVAILABLE,
                "postgres",
            ));
        }

        let pool = PgPoolOptions::new()
            .max_connections(10)
            .connect(&database_url)
            .await
            .map_err(|error| {
                ServiceError::new(
                    format!("Unable to connect to the configured PostgreSQL database: {error}"),
                    reqwest::StatusCode::SERVICE_UNAVAILABLE,
                    "postgres",
                )
            })?;

        Ok(Self {
            pool,
            auth_client: reqwest::Client::new(),
            config,
        })
    }

    pub async fn authenticated_transaction(
        &self,
        access_token: &str,
    ) -> ServiceResult<Transaction<'_, Postgres>> {
        if access_token.trim().is_empty() {
            return Err(ServiceError::new(
                "Sign in first: this request needs your access token so row-level security can decide what you may see.",
                reqwest::StatusCode::UNAUTHORIZED,
                "supabase",
            ));
        }

        let response = self
            .auth_client
            .get(format!("{}/auth/v1/user", self.config.supabase_url()))
            .header("apikey", self.config.anon_key())
            .header(AUTHORIZATION, format!("Bearer {access_token}"))
            .send()
            .await
            .map_err(|error| {
                ServiceError::new(
                    format!("Unable to validate the access token with Supabase Auth: {error}"),
                    reqwest::StatusCode::BAD_GATEWAY,
                    "supabase-auth",
                )
            })?;

        if !response.status().is_success() {
            return Err(ServiceError::new(
                "The access token is invalid or expired.",
                reqwest::StatusCode::UNAUTHORIZED,
                "supabase-auth",
            ));
        }

        let user: Value = response.json().await.map_err(|error| {
            ServiceError::new(
                format!("Supabase Auth returned an invalid user response: {error}"),
                reqwest::StatusCode::BAD_GATEWAY,
                "supabase-auth",
            )
        })?;
        let (user_id, claims) = claims_for_user(&user)?;

        let mut transaction = self.pool.begin().await.map_err(database_error)?;
        sqlx::query("SET LOCAL ROLE authenticated")
            .execute(&mut *transaction)
            .await
            .map_err(database_error)?;
        sqlx::query(
            "SELECT set_config('request.jwt.claim.sub', $1, true), \
                    set_config('request.jwt.claims', $2, true)",
        )
        .bind(user_id.to_string())
        .bind(claims.to_string())
        .execute(&mut *transaction)
        .await
        .map_err(database_error)?;

        Ok(transaction)
    }

    pub async fn businesses_for_token(&self, access_token: &str) -> ServiceResult<Vec<Value>> {
        let mut transaction = self.authenticated_transaction(access_token).await?;
        let business_ids = sqlx::query_scalar::<_, Uuid>("SELECT public.current_business_ids()")
            .fetch_all(&mut *transaction)
            .await
            .map_err(database_error)?;

        let businesses = if business_ids.is_empty() {
            Vec::new()
        } else {
            sqlx::query_scalar::<_, Value>(
                "SELECT jsonb_build_object(\
                    'id', business.id, \
                    'name', business.name, \
                    'phone_e164', business.phone_e164, \
                    'email', business.email, \
                    'city', business.city, \
                    'country_code', business.country_code, \
                    'timezone', business.timezone, \
                    'currency', business.currency, \
                    'service_areas', business.service_areas, \
                    'kind', business.kind, \
                    'is_active', business.is_active, \
                    'my_role', membership.role\
                ) \
                FROM public.businesses AS business \
                LEFT JOIN public.business_members AS membership \
                    ON membership.business_id = business.id \
                    AND membership.user_id = public.current_user_id() \
                    AND membership.is_active \
                WHERE business.id = ANY($1) \
                ORDER BY business.name ASC",
            )
            .bind(&business_ids)
            .fetch_all(&mut *transaction)
            .await
            .map_err(database_error)?
        };

        transaction.commit().await.map_err(database_error)?;
        Ok(businesses)
    }

    pub async fn members_for_token(
        &self,
        access_token: &str,
        business_id: Uuid,
    ) -> ServiceResult<Value> {
        let mut transaction = self.authenticated_transaction(access_token).await?;
        let members = sqlx::query_scalar::<_, Value>(
            "SELECT jsonb_build_object(\
                'id', member.id, \
                'business_id', member.business_id, \
                'user_id', member.user_id, \
                'role', member.role, \
                'is_active', member.is_active, \
                'joined_at', member.joined_at, \
                'profile', CASE \
                    WHEN profile.id IS NULL THEN 'null'::jsonb \
                    ELSE jsonb_build_object(\
                        'id', profile.id, \
                        'full_name', profile.full_name, \
                        'phone_e164', profile.phone_e164, \
                        'avatar_url', profile.avatar_url\
                    ) \
                END\
            ) \
            FROM public.business_members AS member \
            LEFT JOIN public.profiles AS profile ON profile.id = member.user_id \
            WHERE member.business_id = $1 \
            ORDER BY member.joined_at ASC \
            LIMIT 200",
        )
        .bind(business_id)
        .fetch_all(&mut *transaction)
        .await
        .map_err(database_error)?;

        let invitations = sqlx::query_scalar::<_, Value>(
            "SELECT jsonb_build_object(\
                'id', invitation.id, \
                'email', invitation.email, \
                'role', invitation.role, \
                'status', invitation.status, \
                'expires_at', invitation.expires_at\
            ) \
            FROM public.business_invitations AS invitation \
            WHERE invitation.business_id = $1 \
                AND invitation.status = 'pending' \
            ORDER BY invitation.created_at DESC",
        )
        .bind(business_id)
        .fetch_all(&mut *transaction)
        .await
        .map_err(database_error)?;

        transaction.commit().await.map_err(database_error)?;
        Ok(json!({
            "members": members,
            "pending_invitations": invitations,
            "note": "Roles are read back from business_members; the database decides.",
        }))
    }

    pub async fn orders_for_token(
        &self,
        access_token: &str,
        business_id: Uuid,
        limit: usize,
        offset: usize,
        status: &str,
        search: &str,
    ) -> ServiceResult<Vec<Value>> {
        let query_limit = i64::try_from(limit.saturating_add(1)).map_err(|_| {
            ServiceError::new(
                "The requested order page is too large.",
                reqwest::StatusCode::BAD_REQUEST,
                "pulse",
            )
        })?;
        let query_offset = i64::try_from(offset).map_err(|_| {
            ServiceError::new(
                "The requested order offset is too large.",
                reqwest::StatusCode::BAD_REQUEST,
                "pulse",
            )
        })?;
        let mut transaction = self.authenticated_transaction(access_token).await?;
        let mut query = sqlx::QueryBuilder::<Postgres>::new(
            "SELECT jsonb_build_object(\
                'id', orders.id, \
                'business_id', orders.business_id, \
                'reference', orders.reference, \
                'status', orders.status, \
                'source', orders.source, \
                'service_type', orders.service_type, \
                'description', orders.description, \
                'parcel_details', orders.parcel_details, \
                'pickup_text', orders.pickup_text, \
                'destination_text', orders.destination_text, \
                'pickup_location_id', orders.pickup_location_id, \
                'destination_location_id', orders.destination_location_id, \
                'requested_at', orders.requested_at, \
                'scheduled_at', orders.scheduled_at, \
                'promised_at', orders.promised_at, \
                'price_amount', orders.price_amount, \
                'currency', orders.currency, \
                'payment_status', orders.payment_status, \
                'payment_method', orders.payment_method, \
                'customer_id', orders.customer_id, \
                'tracking_token', orders.tracking_token, \
                'created_at', orders.created_at, \
                'status_changed_at', orders.status_changed_at\
            ) \
            FROM public.orders AS orders \
            WHERE orders.business_id = ",
        );
        query.push_bind(business_id);
        if !status.is_empty() {
            query.push(" AND orders.status::text = ");
            query.push_bind(status);
        }
        if !search.is_empty() {
            let pattern = format!("%{search}%");
            query.push(" AND (orders.reference ILIKE ");
            query.push_bind(pattern.clone());
            query.push(" OR orders.description ILIKE ");
            query.push_bind(pattern.clone());
            query.push(" OR orders.pickup_text ILIKE ");
            query.push_bind(pattern.clone());
            query.push(" OR orders.destination_text ILIKE ");
            query.push_bind(pattern);
            query.push(")");
        }
        query.push(" ORDER BY orders.requested_at DESC, orders.created_at DESC LIMIT ");
        query.push_bind(query_limit);
        query.push(" OFFSET ");
        query.push_bind(query_offset);

        let orders = query
            .build_query_scalar::<Value>()
            .fetch_all(&mut *transaction)
            .await
            .map_err(database_error)?;
        transaction.commit().await.map_err(database_error)?;
        Ok(orders)
    }
}

fn claims_for_user(user: &Value) -> ServiceResult<(Uuid, Value)> {
    let user_id = user
        .get("id")
        .and_then(Value::as_str)
        .and_then(|id| Uuid::parse_str(id).ok())
        .ok_or_else(|| {
            ServiceError::new(
                "Supabase Auth returned a user without a valid UUID.",
                reqwest::StatusCode::BAD_GATEWAY,
                "supabase-auth",
            )
        })?;

    let app_metadata = user
        .get("app_metadata")
        .filter(|metadata| metadata.is_object())
        .cloned()
        .unwrap_or_else(|| json!({}));
    let user_metadata = user
        .get("user_metadata")
        .filter(|metadata| metadata.is_object())
        .cloned()
        .unwrap_or_else(|| json!({}));
    let mut claims = json!({
        "sub": user_id.to_string(),
        "role": "authenticated",
        "app_metadata": app_metadata,
        "user_metadata": user_metadata,
    });
    if let Some(email) = user.get("email").and_then(Value::as_str) {
        claims["email"] = Value::String(email.to_string());
    }

    Ok((user_id, claims))
}

fn database_error(error: sqlx::Error) -> ServiceError {
    ServiceError::new(
        format!("PostgreSQL request failed: {error}"),
        reqwest::StatusCode::BAD_GATEWAY,
        "postgres",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auth_user_claims_preserve_only_server_validated_identity_metadata() {
        let user = json!({
            "id": "a1d52cf9-7ea4-4f2e-bccd-37a86c31c2f0",
            "email": "dispatcher@example.test",
            "app_metadata": {"platform_admin": true},
            "user_metadata": {"full_name": "Dispatcher"},
        });

        let (id, claims) = claims_for_user(&user).unwrap();
        assert_eq!(id.to_string(), user["id"]);
        assert_eq!(claims["role"], "authenticated");
        assert_eq!(claims["app_metadata"]["platform_admin"], true);
        assert_eq!(claims["email"], "dispatcher@example.test");
    }

    #[test]
    fn auth_user_claims_reject_missing_or_invalid_user_id() {
        assert!(claims_for_user(&json!({"id": "not-a-uuid"})).is_err());
        assert!(claims_for_user(&json!({})).is_err());
    }
}
