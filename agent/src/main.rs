use argon2::{Argon2, PasswordHash, PasswordHasher, PasswordVerifier, password_hash::SaltString};
use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode, header::SET_COOKIE},
    routing::{get, post, put},
};
use rand_core::OsRng;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
#[cfg(test)]
use sqlx::SqliteConnection;
use sqlx::{
    SqlitePool,
    sqlite::{SqliteConnectOptions, SqlitePoolOptions},
};
use std::{str::FromStr, time::Duration};
use tower_http::trace::TraceLayer;
use uuid::Uuid;
mod mcp_oauth;
mod sync_bus;

#[derive(Clone)]
struct AppState {
    db: SqlitePool,
    branch_id: String,
    central_url: String,
    central_agent_token: String,
    client: reqwest::Client,
    offline_session_ttl_seconds: i64,
    secure_session_cookie: bool,
}

#[derive(Deserialize)]
struct CreateWorkOrder {
    description: String,
}

#[derive(Debug, Deserialize)]
struct RetryWorkOrderInput {
    reason: String,
}

#[derive(Debug, Serialize)]
struct SyncDecision {
    id: i64,
    previous_operation_id: String,
    replacement_operation_id: String,
    actor_email: String,
    reason: String,
    decided_at: String,
}

#[derive(Debug, Deserialize)]
struct WorkOrderPage {
    limit: Option<i64>,
    offset: Option<i64>,
}

#[derive(Debug, Deserialize)]
struct NotificationPage {
    limit: Option<i64>,
}

#[derive(Debug, Serialize)]
struct Notification {
    id: i64,
    event_type: String,
    work_order_id: Option<String>,
    detail: Option<String>,
    created_at: String,
    read_at: Option<String>,
}

#[derive(Debug, Serialize)]
struct NotificationList {
    items: Vec<Notification>,
    unread_count: i64,
}

#[derive(Debug, Deserialize, Serialize)]
struct CachedIdentity {
    id: i64,
    email: String,
    name: String,
    password_hash: String,
    roles: Vec<String>,
}

#[derive(Debug, Serialize)]
struct BootstrapIdentity {
    email: String,
    name: String,
    password_hash: String,
    roles: Vec<String>,
}

#[derive(Debug, Serialize)]
struct CreateGlobalIdentity {
    email: String,
    name: String,
    password: String,
    roles: Vec<String>,
}

#[derive(Debug, Serialize)]
struct AgentRuntimeStatus {
    pending_count: i64,
    rejected_count: i64,
    last_sync_at: Option<String>,
    identity_cache_synced_at: Option<String>,
    roles: Vec<String>,
}

#[derive(Debug, Serialize)]
struct IdentityCacheStatus {
    last_synced_at: Option<String>,
    age_seconds: Option<i64>,
    max_age_seconds: i64,
}

#[derive(Debug, Serialize)]
struct AgentSecurityEvent {
    event_id: String,
    event_type: String,
    actor_email: Option<String>,
    detail: serde_json::Value,
    occurred_at: String,
}

#[derive(Debug, Serialize)]
struct WorkOrder {
    id: Uuid,
    branch_id: String,
    description: String,
    sync_status: String,
    sync_error: Option<String>,
    sync_attempts: i64,
    sync_created_at: String,
    sync_last_attempt_at: Option<String>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum CountBand {
    None,
    Few,
    Several,
    Many,
}

impl CountBand {
    fn from_count(count: usize) -> Self {
        match count {
            0 => Self::None,
            1..=4 => Self::Few,
            5..=19 => Self::Several,
            _ => Self::Many,
        }
    }
}

#[derive(Debug, Serialize)]
struct SyncInsightInput {
    pending: CountBand,
    sending: CountBand,
    confirmed: CountBand,
    rejected: CountBand,
    sequence_conflicts: CountBand,
    authorization_errors: CountBand,
    unsupported_operations: CountBand,
    other_errors: CountBand,
}

#[derive(Debug, Serialize, Deserialize)]
struct SyncInsightResponse {
    summary: String,
    provider: String,
    model: String,
}

#[derive(Debug, Serialize, Deserialize)]
struct InventoryItem {
    id: String,
    name: String,
    unit: String,
    quota: i64,
    consumed: i64,
    pending: i64,
    available: i64,
    over_quota: bool,
}

#[derive(Debug, Deserialize)]
struct CentralInventoryItem {
    id: String,
    name: String,
    unit: String,
    quota: i64,
    consumed: i64,
}

#[derive(Debug, Deserialize)]
struct ConsumeInventoryInput {
    item_id: String,
    quantity: i64,
}

#[derive(Serialize)]
struct Operation {
    operation_id: Uuid,
    branch_id: String,
    sequence: i64,
    operation_type: String,
    payload: serde_json::Value,
}

#[derive(Deserialize)]
struct Receipt {
    operation_id: Uuid,
    outcome: String,
    detail: String,
}

#[derive(Debug, Deserialize)]
struct LoginInput {
    login: String,
    password: String,
}

#[derive(Debug, Serialize)]
struct SessionUser {
    id: i64,
    email: String,
    name: String,
    avatar: Option<String>,
    preferences: UserPreferences,
    branch_id: String,
    roles: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct UserPreferences {
    theme: String,
    font: String,
    density: String,
    #[serde(default = "default_display_items")]
    items: Vec<String>,
}

fn default_display_items() -> Vec<String> {
    vec!["recents".into(), "home".into()]
}

impl Default for UserPreferences {
    fn default() -> Self {
        Self {
            theme: "system".into(),
            font: "system".into(),
            density: "comfortable".into(),
            items: default_display_items(),
        }
    }
}

#[derive(Debug, Serialize)]
struct SessionPayload {
    user: SessionUser,
    permissions: Vec<String>,
    roles: Vec<String>,
}

#[derive(Debug, Serialize)]
struct AdminUser {
    id: i64,
    email: String,
    name: String,
    avatar: Option<String>,
    roles: Vec<String>,
    created_at: String,
}

#[derive(Debug, Serialize)]
struct AdminRole {
    id: i64,
    name: String,
    is_system: bool,
    permissions: Vec<String>,
    users_count: i64,
}

#[derive(Debug, Serialize)]
struct AdminPermission {
    id: i64,
    name: String,
    description: String,
    roles_count: i64,
}

#[derive(Deserialize)]
struct CreateAdminUser {
    email: String,
    name: String,
    password: String,
    roles: Vec<String>,
}

#[derive(Deserialize)]
struct UpdateAdminUser {
    email: String,
    name: String,
    password: Option<String>,
    roles: Vec<String>,
}

#[derive(Deserialize)]
struct SaveRole {
    name: String,
    permissions: Vec<String>,
}

#[derive(Deserialize)]
struct SavePermission {
    name: String,
    description: Option<String>,
}

#[derive(Deserialize)]
struct SaveAvatar {
    avatar: Option<String>,
}

#[derive(Deserialize)]
struct SavePreferences {
    theme: String,
    font: String,
    density: String,
    #[serde(default = "default_display_items")]
    items: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct BranchSetting {
    id: String,
    name: String,
    city: String,
    code: String,
    enabled: bool,
    provisioned: bool,
    sort_order: i32,
}

#[derive(Debug, Deserialize, Serialize)]
struct BranchUpdate {
    id: String,
    name: String,
    city: String,
    code: String,
    enabled: bool,
    sort_order: i32,
}

#[derive(Debug, Serialize)]
struct RegisterBranch {
    id: String,
    name: String,
    city: String,
    code: String,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt()
        .with_env_filter(std::env::var("RUST_LOG").unwrap_or_else(|_| "branch_agent=info".into()))
        .init();
    let branch_id = std::env::var("BRANCH_ID").unwrap_or_else(|_| "branch-1".into());
    let branch_registration = RegisterBranch {
        id: branch_id.clone(),
        name: std::env::var("BRANCH_NAME").unwrap_or_else(|_| branch_id.clone()),
        city: std::env::var("BRANCH_CITY").unwrap_or_else(|_| "Sede".into()),
        code: std::env::var("BRANCH_CODE").unwrap_or_else(|_| "BR".into()),
    };
    let db_path = std::env::var("SQLITE_PATH").unwrap_or_else(|_| "branch.db".into());
    let db = open_database(&db_path).await?;
    let identity_bootstrap_complete: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM app_meta WHERE key = 'identity_bootstrap_complete' AND value = 'true')",
    )
    .fetch_one(&db)
    .await?;
    if !identity_bootstrap_complete
        && let (Ok(email), Ok(password)) = (
            std::env::var("DEMO_USER_EMAIL"),
            std::env::var("DEMO_USER_PASSWORD"),
        )
    {
        seed_demo_user(&db, &email, &password).await?;
        if std::env::var("DEMO_NOTIFICATION").is_ok_and(|value| value == "true") {
            seed_demo_notification(&db, &email).await?;
        }
    }
    let central_url =
        std::env::var("CENTRAL_URL").unwrap_or_else(|_| "http://localhost:8000".into());
    let production =
        std::env::var("FIELDWORK_ENV").unwrap_or_else(|_| "production".into()) == "production";
    mcp_oauth::validate_config(production).map_err(std::io::Error::other)?;
    let central_agent_token =
        std::env::var("CENTRAL_AGENT_TOKEN").unwrap_or_else(|_| match branch_id.as_str() {
            "branch-1" => "fieldwork-local-agent-1".into(),
            "branch-2" => "fieldwork-local-agent-2".into(),
            "branch-3" => "fieldwork-local-agent-3".into(),
            _ => format!("fieldwork-local-agent-{branch_id}"),
        });
    let offline_session_ttl_seconds = std::env::var("FIELDWORK_OFFLINE_SESSION_TTL_SECONDS")
        .unwrap_or_else(|_| "28800".into())
        .parse::<i64>()?;
    if !(60..=28_800).contains(&offline_session_ttl_seconds) {
        return Err("FIELDWORK_OFFLINE_SESSION_TTL_SECONDS must be between 60 and 28800".into());
    }
    let client = reqwest::Client::new();
    tokio::spawn(register_branch_with_central(
        client.clone(),
        central_url.clone(),
        central_agent_token.clone(),
        branch_registration,
    ));
    let state = AppState {
        db,
        branch_id,
        central_url,
        central_agent_token,
        client,
        offline_session_ttl_seconds,
        secure_session_cookie: production,
    };
    tokio::spawn(identity_cache_loop(state.clone()));
    tokio::spawn(runtime_status_loop(state.clone()));
    tokio::spawn(sync_loop(state.clone()));
    let app = Router::new()
        .merge(mcp_oauth::routes())
        .route("/health", get(|| async { "ok" }))
        .route("/api/v1/auth/login", post(login))
        .route("/api/v1/auth/me", get(me))
        .route("/api/v1/auth/logout", post(logout))
        .route("/api/v1/auth/cache-status", get(identity_cache_status))
        .route("/api/v1/auth/avatar", put(update_avatar))
        .route("/api/v1/auth/preferences", put(update_preferences))
        .route(
            "/api/v1/admin/users",
            get(list_admin_users).post(create_admin_user),
        )
        .route(
            "/api/v1/admin/users/:id",
            put(update_admin_user).delete(delete_admin_user),
        )
        .route(
            "/api/v1/admin/roles",
            get(list_admin_roles).post(create_admin_role),
        )
        .route(
            "/api/v1/admin/roles/:id",
            put(update_admin_role).delete(delete_admin_role),
        )
        .route(
            "/api/v1/admin/permissions",
            get(list_admin_permissions).post(create_admin_permission),
        )
        .route(
            "/api/v1/admin/permissions/:id",
            put(update_admin_permission).delete(delete_admin_permission),
        )
        .route(
            "/api/v1/admin/identities",
            get(proxy_global_identities)
                .post(proxy_global_identity_create)
                .put(proxy_global_identity_update)
                .delete(proxy_global_identity_delete),
        )
        .route(
            "/api/v1/admin/audit-events",
            get(proxy_identity_audit_events),
        )
        .route(
            "/api/v1/admin/branches",
            get(list_admin_branches).put(update_admin_branches),
        )
        .route(
            "/api/v1/work-orders",
            post(create_work_order).get(list_work_orders),
        )
        .route("/api/v1/ai/sync-insight", post(generate_sync_insight))
        .route("/api/v1/work-orders/:id/retry", post(retry_work_order))
        .route(
            "/api/v1/work-orders/:id/sync-history",
            get(work_order_sync_history),
        )
        .route(
            "/api/v1/inventory",
            get(list_inventory).post(consume_inventory),
        )
        .route("/api/v1/notifications", get(list_notifications))
        .route(
            "/api/v1/notifications/:id/read",
            post(mark_notification_read),
        )
        .route(
            "/api/v1/notifications/read-all",
            post(mark_all_notifications_read),
        )
        .route("/api/v1/sync", post(sync_now))
        .layer(TraceLayer::new_for_http())
        .with_state(state);
    let listener = tokio::net::TcpListener::bind("0.0.0.0:8100").await?;
    tracing::info!("branch agent listening on 0.0.0.0:8100");
    axum::serve(listener, app).await?;
    Ok(())
}

async fn register_branch_with_central(
    client: reqwest::Client,
    central_url: String,
    agent_token: String,
    branch: RegisterBranch,
) {
    loop {
        match client
            .post(format!("{central_url}/api/v1/branches/register"))
            .header("x-fieldwork-agent-token", &agent_token)
            .json(&branch)
            .send()
            .await
        {
            Ok(response) if response.status().is_success() => {
                tracing::info!(branch_id = %branch.id, "branch registered with central");
                return;
            }
            Ok(response) if response.status().is_client_error() => {
                tracing::error!(
                    branch_id = %branch.id,
                    status = %response.status(),
                    "branch registration permanently rejected by central; stopping retries"
                );
                return;
            }
            Ok(response) => tracing::warn!(
                branch_id = %branch.id,
                status = %response.status(),
                "branch registration failed; retrying"
            ),
            Err(error) => tracing::warn!(
                branch_id = %branch.id,
                %error,
                "could not register branch with central; retrying"
            ),
        }
        tokio::time::sleep(Duration::from_secs(5)).await;
    }
}

async fn identity_cache_loop(state: AppState) {
    loop {
        match sync_identity_cache(&state).await {
            Ok(()) => tokio::time::sleep(Duration::from_secs(30)).await,
            Err(error) => {
                tracing::warn!(branch_id = %state.branch_id, %error, "identity cache sync failed");
                tokio::time::sleep(Duration::from_secs(10)).await;
            }
        }
    }
}

async fn runtime_status_loop(state: AppState) {
    loop {
        let payload = async {
            let pending_count: i64 =
                sqlx::query_scalar("SELECT COUNT(*) FROM outbox WHERE status = 'pending'")
                    .fetch_one(&state.db)
                    .await
                    .map_err(|error| error.to_string())?;
            let rejected_count: i64 =
                sqlx::query_scalar("SELECT COUNT(*) FROM outbox WHERE status = 'rejected'")
                    .fetch_one(&state.db)
                    .await
                    .map_err(|error| error.to_string())?;
            let roles: Vec<String> = sqlx::query_scalar("SELECT name FROM roles ORDER BY name")
                .fetch_all(&state.db)
                .await
                .map_err(|error| error.to_string())?;
            let last_sync_at = app_meta(&state.db, "last_sync_at")
                .await
                .map_err(|error| error.to_string())?;
            let identity_cache_synced_at = app_meta(&state.db, "identity_cache_synced_at")
                .await
                .map_err(|error| error.to_string())?;
            Ok::<_, String>(AgentRuntimeStatus {
                pending_count,
                rejected_count,
                last_sync_at,
                identity_cache_synced_at,
                roles,
            })
        }
        .await;

        match payload {
            Ok(payload) => {
                if let Err(error) = state
                    .client
                    .post(format!("{}/api/v1/agent/status", state.central_url))
                    .header("x-fieldwork-agent-token", &state.central_agent_token)
                    .json(&payload)
                    .send()
                    .await
                    .and_then(reqwest::Response::error_for_status)
                {
                    tracing::debug!(branch_id = %state.branch_id, %error, "runtime status publish failed");
                }
            }
            Err(error) => {
                tracing::warn!(branch_id = %state.branch_id, %error, "runtime status read failed");
            }
        }
        if let Err(error) = publish_security_audit_events(&state).await {
            tracing::debug!(branch_id = %state.branch_id, %error, "security audit publish failed");
        }
        tokio::time::sleep(Duration::from_secs(15)).await;
    }
}

async fn publish_security_audit_events(state: &AppState) -> Result<(), String> {
    let rows = sqlx::query_as::<_, (String, String, Option<String>, String, String)>(
        "SELECT event_id, event_type, actor_email, detail, occurred_at
         FROM security_audit_outbox ORDER BY occurred_at, event_id LIMIT 100",
    )
    .fetch_all(&state.db)
    .await
    .map_err(|error| error.to_string())?;
    if rows.is_empty() {
        return Ok(());
    }
    let event_ids: Vec<String> = rows.iter().map(|row| row.0.clone()).collect();
    let events: Vec<AgentSecurityEvent> = rows
        .into_iter()
        .map(|(event_id, event_type, actor_email, detail, occurred_at)| {
            Ok(AgentSecurityEvent {
                event_id,
                event_type,
                actor_email,
                detail: serde_json::from_str(&detail).map_err(|error| error.to_string())?,
                occurred_at,
            })
        })
        .collect::<Result<_, String>>()?;
    let response = state
        .client
        .post(format!("{}/api/v1/agent/audit-events", state.central_url))
        .header("x-fieldwork-agent-token", &state.central_agent_token)
        .json(&events)
        .send()
        .await
        .map_err(|error| error.to_string())?;
    if !response.status().is_success() {
        return Err(format!(
            "central audit ingestion returned {}",
            response.status()
        ));
    }
    for event_id in event_ids {
        sqlx::query("DELETE FROM security_audit_outbox WHERE event_id = ?")
            .bind(event_id)
            .execute(&state.db)
            .await
            .map_err(|error| error.to_string())?;
    }
    Ok(())
}

async fn sync_identity_cache(state: &AppState) -> Result<(), String> {
    let bootstrapped: Option<String> =
        sqlx::query_scalar("SELECT value FROM app_meta WHERE key = 'identity_bootstrap_complete'")
            .fetch_optional(&state.db)
            .await
            .map_err(|error| error.to_string())?;
    if bootstrapped.as_deref() != Some("true") {
        let users = sqlx::query_as::<_, (String, String, String)>(
            "SELECT email, name, password_hash FROM users ORDER BY email",
        )
        .fetch_all(&state.db)
        .await
        .map_err(|error| error.to_string())?;
        for (email, name, password_hash) in users {
            let roles = sqlx::query_scalar(
                "SELECT roles.name FROM roles JOIN user_roles ON user_roles.role_id = roles.id
                 JOIN users ON users.id = user_roles.user_id WHERE users.email = ? ORDER BY roles.name",
            )
            .bind(&email)
            .fetch_all(&state.db)
            .await
            .map_err(|error| error.to_string())?;
            let response = state
                .client
                .post(format!(
                    "{}/api/v1/agent/identity-users/bootstrap",
                    state.central_url
                ))
                .header("x-fieldwork-agent-token", &state.central_agent_token)
                .json(&BootstrapIdentity {
                    email: email.clone(),
                    name,
                    password_hash,
                    roles,
                })
                .send()
                .await
                .map_err(|error| error.to_string())?;
            if !response.status().is_success() {
                return Err(format!(
                    "central identity bootstrap returned {}",
                    response.status()
                ));
            }
            let identity: CachedIdentity =
                response.json().await.map_err(|error| error.to_string())?;
            sqlx::query(
                "UPDATE users SET central_identity_id = ?, password_hash = ? WHERE email = ?",
            )
            .bind(identity.id)
            .bind(identity.password_hash)
            .bind(email)
            .execute(&state.db)
            .await
            .map_err(|error| error.to_string())?;
        }
        sqlx::query(
            "INSERT INTO app_meta (key, value) VALUES ('identity_bootstrap_complete', 'true')
             ON CONFLICT(key) DO UPDATE SET value = 'true'",
        )
        .execute(&state.db)
        .await
        .map_err(|error| error.to_string())?;
    }

    let response = state
        .client
        .get(format!("{}/api/v1/agent/identity-users", state.central_url))
        .header("x-fieldwork-agent-token", &state.central_agent_token)
        .send()
        .await
        .map_err(|error| error.to_string())?;
    if !response.status().is_success() {
        return Err(format!(
            "central identity cache returned {}",
            response.status()
        ));
    }
    let identities: Vec<CachedIdentity> =
        response.json().await.map_err(|error| error.to_string())?;
    let valid_ids: std::collections::HashSet<i64> =
        identities.iter().map(|identity| identity.id).collect();
    for identity in identities {
        let local_user: Option<(i64, String)> = sqlx::query_as(
            "SELECT id, password_hash FROM users
             WHERE central_identity_id = ? OR email = ?
             ORDER BY central_identity_id IS NULL LIMIT 1",
        )
        .bind(identity.id)
        .bind(&identity.email)
        .fetch_optional(&state.db)
        .await
        .map_err(|error| error.to_string())?;
        let user_id = if let Some((local_id, current_password_hash)) = local_user {
            revoke_sessions_if_password_changed(
                &state.db,
                local_id,
                &current_password_hash,
                &identity.password_hash,
            )
            .await
            .map_err(|error| error.to_string())?;
            sqlx::query(
                "UPDATE users SET email = ?, name = ?, password_hash = ?, central_identity_id = ?
                 WHERE id = ?",
            )
            .bind(&identity.email)
            .bind(&identity.name)
            .bind(&identity.password_hash)
            .bind(identity.id)
            .bind(local_id)
            .execute(&state.db)
            .await
            .map_err(|error| error.to_string())?;
            local_id
        } else {
            let result = sqlx::query(
                "INSERT INTO users (email, name, password_hash, central_identity_id)
                 VALUES (?, ?, ?, ?)",
            )
            .bind(&identity.email)
            .bind(&identity.name)
            .bind(&identity.password_hash)
            .bind(identity.id)
            .execute(&state.db)
            .await
            .map_err(|error| error.to_string())?;
            result.last_insert_rowid()
        };
        let role_ids = resolve_role_ids(&state.db, &identity.roles)
            .await
            .map_err(|(_, error)| error)?;
        replace_user_roles(&state.db, user_id, &role_ids)
            .await
            .map_err(|(_, error)| error)?;
    }
    let local_ids: Vec<(i64, i64)> = sqlx::query_as(
        "SELECT id, central_identity_id FROM users WHERE central_identity_id IS NOT NULL",
    )
    .fetch_all(&state.db)
    .await
    .map_err(|error| error.to_string())?;
    for (local_id, central_id) in local_ids {
        if !valid_ids.contains(&central_id) {
            sqlx::query("DELETE FROM users WHERE id = ?")
                .bind(local_id)
                .execute(&state.db)
                .await
                .map_err(|error| error.to_string())?;
        }
    }
    sqlx::query(
        "INSERT INTO app_meta (key, value)
         VALUES ('identity_cache_synced_at', strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
    )
    .execute(&state.db)
    .await
    .map_err(|error| error.to_string())?;
    Ok(())
}

async fn app_meta(db: &SqlitePool, key: &str) -> Result<Option<String>, sqlx::Error> {
    sqlx::query_scalar("SELECT value FROM app_meta WHERE key = ?")
        .bind(key)
        .fetch_optional(db)
        .await
}

async fn revoke_sessions_if_password_changed(
    db: &SqlitePool,
    user_id: i64,
    current_password_hash: &str,
    next_password_hash: &str,
) -> Result<(), sqlx::Error> {
    if current_password_hash != next_password_hash {
        sqlx::query("DELETE FROM sessions WHERE user_id = ?")
            .bind(user_id)
            .execute(db)
            .await?;
    }
    Ok(())
}

async fn central_identity_upsert(
    state: &AppState,
    input: &CreateGlobalIdentity,
) -> Result<CachedIdentity, (StatusCode, String)> {
    let response = state
        .client
        .post(format!("{}/api/v1/agent/identity-users", state.central_url))
        .header("x-fieldwork-agent-token", &state.central_agent_token)
        .json(input)
        .send()
        .await
        .map_err(|error| (StatusCode::BAD_GATEWAY, error.to_string()))?;
    if !response.status().is_success() {
        let status = response.status();
        let detail = response.text().await.unwrap_or_default();
        return Err((
            if status == StatusCode::CONFLICT {
                StatusCode::CONFLICT
            } else {
                StatusCode::BAD_GATEWAY
            },
            if detail.is_empty() {
                "Could not register the global identity".into()
            } else {
                detail
            },
        ));
    }
    response
        .json()
        .await
        .map_err(|error| (StatusCode::BAD_GATEWAY, error.to_string()))
}

async fn central_identity_update(
    state: &AppState,
    current_email: &str,
    email: &str,
    name: &str,
    password: Option<&str>,
    roles: &[String],
) -> Result<CachedIdentity, (StatusCode, String)> {
    let response = state
        .client
        .put(format!("{}/api/v1/agent/identity-users", state.central_url))
        .header("x-fieldwork-agent-token", &state.central_agent_token)
        .json(&serde_json::json!({
            "current_email": current_email,
            "email": email,
            "name": name,
            "password": password,
            "roles": roles,
        }))
        .send()
        .await
        .map_err(|error| (StatusCode::BAD_GATEWAY, error.to_string()))?;
    if !response.status().is_success() {
        let status = response.status();
        let detail = response.text().await.unwrap_or_default();
        return Err((
            if matches!(status, StatusCode::CONFLICT | StatusCode::NOT_FOUND) {
                status
            } else {
                StatusCode::BAD_GATEWAY
            },
            if detail.is_empty() {
                "Could not update the global identity".into()
            } else {
                detail
            },
        ));
    }
    response
        .json()
        .await
        .map_err(|error| (StatusCode::BAD_GATEWAY, error.to_string()))
}

async fn central_identity_delete(
    state: &AppState,
    email: &str,
) -> Result<(), (StatusCode, String)> {
    let response = state
        .client
        .request(
            reqwest::Method::DELETE,
            format!("{}/api/v1/agent/identity-users", state.central_url),
        )
        .header("x-fieldwork-agent-token", &state.central_agent_token)
        .json(&serde_json::json!({ "email": email }))
        .send()
        .await
        .map_err(|error| (StatusCode::BAD_GATEWAY, error.to_string()))?;
    if response.status().is_success() {
        return Ok(());
    }
    let status = response.status();
    let detail = response.text().await.unwrap_or_default();
    Err((
        if status == StatusCode::NOT_FOUND {
            StatusCode::NOT_FOUND
        } else {
            StatusCode::BAD_GATEWAY
        },
        if detail.is_empty() {
            "Could not remove the branch membership".into()
        } else {
            detail
        },
    ))
}

async fn list_admin_branches(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Vec<BranchSetting>>, (StatusCode, String)> {
    require_branch_admin_permission(&state, &headers, "users:read").await?;
    let response = state
        .client
        .get(format!("{}/api/v1/admin/branches", state.central_url))
        .header("x-fieldwork-agent-token", &state.central_agent_token)
        .send()
        .await
        .map_err(|error| (StatusCode::BAD_GATEWAY, error.to_string()))?;
    if !response.status().is_success() {
        return Err((
            StatusCode::BAD_GATEWAY,
            "Could not load branch configuration".into(),
        ));
    }
    response
        .json::<Vec<BranchSetting>>()
        .await
        .map(Json)
        .map_err(|error| (StatusCode::BAD_GATEWAY, error.to_string()))
}

async fn update_admin_branches(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(input): Json<Vec<BranchUpdate>>,
) -> Result<Json<Vec<BranchSetting>>, (StatusCode, String)> {
    require_branch_admin_permission(&state, &headers, "users:update").await?;
    let response = state
        .client
        .put(format!("{}/api/v1/admin/branches", state.central_url))
        .header("x-fieldwork-agent-token", &state.central_agent_token)
        .json(&input)
        .send()
        .await
        .map_err(|error| (StatusCode::BAD_GATEWAY, error.to_string()))?;
    if !response.status().is_success() {
        let status = response.status();
        let detail = response.text().await.unwrap_or_default();
        return Err((
            if status.is_client_error() {
                status
            } else {
                StatusCode::BAD_GATEWAY
            },
            if detail.is_empty() {
                "Could not save branch configuration".into()
            } else {
                detail
            },
        ));
    }
    response
        .json::<Vec<BranchSetting>>()
        .await
        .map(Json)
        .map_err(|error| (StatusCode::BAD_GATEWAY, error.to_string()))
}

async fn proxy_global_identities(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    require_branch_admin_permission(&state, &headers, "identities:manage").await?;
    let response = central_admin_proxy(
        &state,
        &headers,
        reqwest::Method::GET,
        "/api/v1/admin/identities",
        None,
    )
    .await?;
    proxy_json_response(response)
        .await
        .map(|(_, json)| Json(json))
}

async fn proxy_global_identity_create(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<serde_json::Value>,
) -> Result<(StatusCode, Json<serde_json::Value>), (StatusCode, String)> {
    require_branch_admin_permission(&state, &headers, "identities:manage").await?;
    let response = central_admin_proxy(
        &state,
        &headers,
        reqwest::Method::POST,
        "/api/v1/admin/identities",
        Some(body),
    )
    .await?;
    proxy_json_response(response)
        .await
        .map(|(status, value)| (status, Json(value)))
}

async fn proxy_global_identity_update(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<serde_json::Value>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    require_branch_admin_permission(&state, &headers, "identities:manage").await?;
    let response = central_admin_proxy(
        &state,
        &headers,
        reqwest::Method::PUT,
        "/api/v1/admin/identities",
        Some(body),
    )
    .await?;
    proxy_json_response(response)
        .await
        .map(|(_, json)| Json(json))
}

async fn proxy_global_identity_delete(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<serde_json::Value>,
) -> Result<StatusCode, (StatusCode, String)> {
    require_branch_admin_permission(&state, &headers, "identities:manage").await?;
    let response = central_admin_proxy(
        &state,
        &headers,
        reqwest::Method::DELETE,
        "/api/v1/admin/identities",
        Some(body),
    )
    .await?;
    if response.status() == StatusCode::NO_CONTENT {
        return Ok(StatusCode::NO_CONTENT);
    }
    let (status, _) = proxy_json_response(response).await?;
    Ok(status)
}

async fn proxy_identity_audit_events(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    require_branch_admin_permission(&state, &headers, "identities:manage").await?;
    let response = central_admin_proxy(
        &state,
        &headers,
        reqwest::Method::GET,
        "/api/v1/admin/audit-events",
        None,
    )
    .await?;
    proxy_json_response(response)
        .await
        .map(|(_, json)| Json(json))
}

async fn central_admin_proxy(
    state: &AppState,
    headers: &HeaderMap,
    method: reqwest::Method,
    path: &str,
    body: Option<serde_json::Value>,
) -> Result<reqwest::Response, (StatusCode, String)> {
    let actor = authenticated_user(state, headers).await?;
    let mut request = state
        .client
        .request(method, format!("{}{}", state.central_url, path))
        .header("x-fieldwork-agent-token", &state.central_agent_token)
        .header("x-fieldwork-actor-email", actor.1)
        .header("x-fieldwork-actor-branch", &state.branch_id);
    if let Some(body) = body {
        request = request.json(&body);
    }
    request
        .send()
        .await
        .map_err(|error| (StatusCode::BAD_GATEWAY, error.to_string()))
}

async fn proxy_json_response(
    response: reqwest::Response,
) -> Result<(StatusCode, serde_json::Value), (StatusCode, String)> {
    let status = response.status();
    let body = response
        .text()
        .await
        .map_err(|error| (StatusCode::BAD_GATEWAY, error.to_string()))?;
    let json =
        serde_json::from_str(&body).unwrap_or_else(|_| serde_json::json!({ "message": body }));
    if !status.is_success() {
        return Err((
            status,
            json.get("message")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("Central administration request failed")
                .to_owned(),
        ));
    }
    Ok((status, json))
}

async fn open_database(path: &str) -> Result<SqlitePool, sqlx::Error> {
    let options = SqliteConnectOptions::from_str(&format!("sqlite://{path}"))
        .expect("SQLite path is valid")
        .create_if_missing(true)
        .foreign_keys(true);
    let db = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(options)
        .await?;
    sqlx::query("PRAGMA journal_mode=WAL").execute(&db).await?;
    sqlx::query("CREATE TABLE IF NOT EXISTS work_orders (id TEXT PRIMARY KEY, description TEXT NOT NULL, sync_status TEXT NOT NULL DEFAULT 'pending', sync_error TEXT)")
        .execute(&db).await?;
    let has_sync_error: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM pragma_table_info('work_orders') WHERE name = 'sync_error'",
    )
    .fetch_one(&db)
    .await?;
    if has_sync_error == 0 {
        sqlx::query("ALTER TABLE work_orders ADD COLUMN sync_error TEXT")
            .execute(&db)
            .await?;
    }
    sqlx::query("CREATE TABLE IF NOT EXISTS outbox (operation_id TEXT PRIMARY KEY, sequence INTEGER NOT NULL UNIQUE, operation_type TEXT NOT NULL, payload TEXT NOT NULL, status TEXT NOT NULL DEFAULT 'pending', attempts INTEGER NOT NULL DEFAULT 0, last_error TEXT, created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP)")
        .execute(&db).await?;
    let has_last_attempt_at: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM pragma_table_info('outbox') WHERE name = 'last_attempt_at'",
    )
    .fetch_one(&db)
    .await?;
    if has_last_attempt_at == 0 {
        sqlx::query("ALTER TABLE outbox ADD COLUMN last_attempt_at TEXT")
            .execute(&db)
            .await?;
    }
    sqlx::query(
        "CREATE TABLE IF NOT EXISTS inventory_cache (
            item_id TEXT PRIMARY KEY,
            name TEXT NOT NULL,
            unit TEXT NOT NULL,
            quota INTEGER NOT NULL CHECK (quota >= 0),
            consumed INTEGER NOT NULL DEFAULT 0 CHECK (consumed >= 0),
            active INTEGER NOT NULL DEFAULT 1
        )",
    )
    .execute(&db)
    .await?;
    sqlx::query(
        "CREATE TABLE IF NOT EXISTS inventory_consumptions (
            id TEXT PRIMARY KEY,
            item_id TEXT NOT NULL,
            quantity INTEGER NOT NULL CHECK (quantity > 0),
            sync_status TEXT NOT NULL DEFAULT 'pending',
            created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
        )",
    )
    .execute(&db)
    .await?;
    sqlx::query("CREATE TABLE IF NOT EXISTS users (id INTEGER PRIMARY KEY AUTOINCREMENT, email TEXT NOT NULL UNIQUE, name TEXT NOT NULL, password_hash TEXT NOT NULL, created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP)")
        .execute(&db).await?;
    let has_central_identity_id: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM pragma_table_info('users') WHERE name = 'central_identity_id'",
    )
    .fetch_one(&db)
    .await?;
    if has_central_identity_id == 0 {
        sqlx::query("ALTER TABLE users ADD COLUMN central_identity_id INTEGER")
            .execute(&db)
            .await?;
    }
    sqlx::query(
        "CREATE UNIQUE INDEX IF NOT EXISTS users_central_identity_idx
         ON users(central_identity_id) WHERE central_identity_id IS NOT NULL",
    )
    .execute(&db)
    .await?;
    sqlx::query("CREATE TABLE IF NOT EXISTS app_meta (key TEXT PRIMARY KEY, value TEXT NOT NULL)")
        .execute(&db)
        .await?;
    sqlx::query(
        "CREATE TABLE IF NOT EXISTS security_audit_outbox (
            event_id TEXT PRIMARY KEY,
            event_type TEXT NOT NULL,
            actor_email TEXT,
            detail TEXT NOT NULL DEFAULT '{}',
            occurred_at TEXT NOT NULL
        )",
    )
    .execute(&db)
    .await?;
    let has_avatar: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM pragma_table_info('users') WHERE name = 'avatar'")
            .fetch_one(&db)
            .await?;
    if has_avatar == 0 {
        sqlx::query("ALTER TABLE users ADD COLUMN avatar TEXT")
            .execute(&db)
            .await?;
    }
    let has_preferences: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM pragma_table_info('users') WHERE name = 'preferences'",
    )
    .fetch_one(&db)
    .await?;
    if has_preferences == 0 {
        sqlx::query("ALTER TABLE users ADD COLUMN preferences TEXT NOT NULL DEFAULT '{}'")
            .execute(&db)
            .await?;
    }
    sqlx::query("CREATE TABLE IF NOT EXISTS sessions (token_hash TEXT PRIMARY KEY, user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE, expires_at INTEGER NOT NULL, created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP)")
        .execute(&db).await?;
    sqlx::query("CREATE TABLE IF NOT EXISTS mcp_oauth_clients (client_id TEXT PRIMARY KEY, client_name TEXT NOT NULL, redirect_uris TEXT NOT NULL, created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP)")
        .execute(&db).await?;
    sqlx::query("CREATE TABLE IF NOT EXISTS mcp_oauth_codes (code_hash TEXT PRIMARY KEY, client_id TEXT NOT NULL REFERENCES mcp_oauth_clients(client_id) ON DELETE CASCADE, user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE, redirect_uri TEXT NOT NULL, code_challenge TEXT NOT NULL, oauth_state TEXT NOT NULL DEFAULT '', csrf_hash TEXT NOT NULL DEFAULT '', scopes TEXT NOT NULL, expires_at INTEGER NOT NULL)")
        .execute(&db).await?;
    sqlx::query(
        "CREATE INDEX IF NOT EXISTS mcp_oauth_codes_expiry_idx ON mcp_oauth_codes(expires_at)",
    )
    .execute(&db)
    .await?;
    sqlx::query("CREATE TABLE IF NOT EXISTS mcp_oauth_tokens (token_hash TEXT PRIMARY KEY, client_id TEXT NOT NULL REFERENCES mcp_oauth_clients(client_id) ON DELETE CASCADE, user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE, token_type TEXT NOT NULL CHECK (token_type IN ('access','refresh')), scopes TEXT NOT NULL, expires_at INTEGER NOT NULL, created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP)")
        .execute(&db).await?;
    sqlx::query(
        "CREATE INDEX IF NOT EXISTS mcp_oauth_tokens_expiry_idx ON mcp_oauth_tokens(expires_at)",
    )
    .execute(&db)
    .await?;
    sqlx::query(
        "CREATE TABLE IF NOT EXISTS notifications (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
            event_key TEXT NOT NULL,
            event_type TEXT NOT NULL,
            work_order_id TEXT,
            detail TEXT,
            created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
            read_at TEXT,
            UNIQUE(user_id, event_key)
        )",
    )
    .execute(&db)
    .await?;
    sqlx::query(
        "CREATE TABLE IF NOT EXISTS sync_decisions (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            work_order_id TEXT NOT NULL,
            previous_operation_id TEXT NOT NULL,
            replacement_operation_id TEXT NOT NULL,
            actor_user_id INTEGER NOT NULL,
            actor_email TEXT NOT NULL,
            reason TEXT NOT NULL,
            decided_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
        )",
    )
    .execute(&db)
    .await?;
    sqlx::query(
        "CREATE INDEX IF NOT EXISTS notifications_user_created_idx
         ON notifications(user_id, created_at DESC)",
    )
    .execute(&db)
    .await?;
    sqlx::query("CREATE TABLE IF NOT EXISTS roles (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL UNIQUE, is_system INTEGER NOT NULL DEFAULT 0)")
        .execute(&db).await?;
    sqlx::query("CREATE TABLE IF NOT EXISTS permissions (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL UNIQUE, description TEXT NOT NULL DEFAULT '')")
        .execute(&db).await?;
    sqlx::query("CREATE TABLE IF NOT EXISTS role_permissions (role_id INTEGER NOT NULL REFERENCES roles(id) ON DELETE CASCADE, permission_id INTEGER NOT NULL REFERENCES permissions(id) ON DELETE CASCADE, PRIMARY KEY(role_id, permission_id))")
        .execute(&db).await?;
    sqlx::query("CREATE TABLE IF NOT EXISTS user_roles (user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE, role_id INTEGER NOT NULL REFERENCES roles(id) ON DELETE CASCADE, PRIMARY KEY(user_id, role_id))")
        .execute(&db).await?;
    seed_access_catalog(&db).await?;
    Ok(db)
}

async fn seed_access_catalog(db: &SqlitePool) -> Result<(), sqlx::Error> {
    let permissions = [
        ("work_orders:read", "Consultar partes de trabajo"),
        ("work_orders:create", "Crear partes de trabajo"),
        ("inventory:read", "Consultar catálogo y cuotas de stock"),
        ("inventory:consume", "Registrar consumo local de stock"),
        ("sync:run", "Solicitar sincronización"),
        ("users:read", "Consultar usuarios de la sede"),
        ("users:create", "Crear usuarios de la sede"),
        ("users:update", "Editar usuarios de la sede"),
        ("users:delete", "Eliminar usuarios de la sede"),
        ("roles:read", "Consultar roles"),
        ("roles:create", "Crear roles"),
        ("roles:update", "Editar roles"),
        ("roles:delete", "Eliminar roles"),
        ("permissions:read", "Consultar permisos disponibles"),
        ("permissions:create", "Crear permisos"),
        ("permissions:update", "Editar permisos"),
        ("permissions:delete", "Eliminar permisos"),
        (
            "identities:manage",
            "Administrar identidades y accesos globales",
        ),
    ];
    for (name, description) in permissions {
        sqlx::query("INSERT OR IGNORE INTO permissions(name, description) VALUES (?, ?)")
            .bind(name)
            .bind(description)
            .execute(db)
            .await?;
    }
    sqlx::query("INSERT OR IGNORE INTO roles(name, is_system) VALUES ('branch_operator', 1), ('branch_admin', 1)")
        .execute(db)
        .await?;
    sqlx::query(
        "INSERT OR IGNORE INTO role_permissions(role_id, permission_id)
         SELECT roles.id, permissions.id FROM roles, permissions
         WHERE roles.name = 'branch_operator'
           AND permissions.name IN ('work_orders:read', 'work_orders:create', 'inventory:read', 'inventory:consume', 'sync:run')",
    )
    .execute(db)
    .await?;
    sqlx::query(
        "INSERT OR IGNORE INTO role_permissions(role_id, permission_id)
         SELECT roles.id, permissions.id FROM roles, permissions
         WHERE roles.name = 'branch_admin'",
    )
    .execute(db)
    .await?;
    Ok(())
}

async fn seed_demo_user(db: &SqlitePool, email: &str, password: &str) -> Result<(), sqlx::Error> {
    let salt = SaltString::generate(&mut OsRng);
    let password_hash = Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map_err(|error| sqlx::Error::Protocol(error.to_string()))?
        .to_string();
    let name = email
        .split('@')
        .next()
        .unwrap_or("Operator")
        .replace(['.', '_'], " ");
    sqlx::query(
        "INSERT INTO users (email, name, password_hash) VALUES (?, ?, ?)
         ON CONFLICT(email) DO UPDATE SET name = excluded.name, password_hash = excluded.password_hash",
    )
    .bind(email.to_lowercase())
    .bind(name)
    .bind(password_hash)
    .execute(db)
    .await?;
    let user_id: i64 = sqlx::query_scalar("SELECT id FROM users WHERE email = ?")
        .bind(email.to_lowercase())
        .fetch_one(db)
        .await?;
    let role_id: i64 = sqlx::query_scalar("SELECT id FROM roles WHERE name = 'branch_admin'")
        .fetch_one(db)
        .await?;
    sqlx::query("INSERT OR IGNORE INTO user_roles(user_id, role_id) VALUES (?, ?)")
        .bind(user_id)
        .bind(role_id)
        .execute(db)
        .await?;
    Ok(())
}

async fn seed_demo_notification(db: &SqlitePool, email: &str) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT OR IGNORE INTO notifications (user_id, event_key, event_type, detail)
         SELECT id, 'demo:notification-center', 'demo.sample', NULL
         FROM users WHERE email = ?",
    )
    .bind(email.trim().to_lowercase())
    .execute(db)
    .await?;
    Ok(())
}

async fn login(
    State(state): State<AppState>,
    Json(input): Json<LoginInput>,
) -> Result<([(axum::http::HeaderName, String); 1], Json<SessionPayload>), (StatusCode, String)> {
    let login_email = input.login.trim().to_lowercase();
    let user = sqlx::query_as::<_, (i64, String, String, String, Option<String>)>(
        "SELECT id, email, name, password_hash, avatar FROM users WHERE email = ?",
    )
    .bind(&login_email)
    .fetch_optional(&state.db)
    .await
    .map_err(internal)?;
    let Some(user) = user else {
        record_security_event(
            &state,
            "branch.session.failed",
            Some(&login_email),
            serde_json::json!({}),
        )
        .await?;
        return Err((StatusCode::UNAUTHORIZED, "Invalid email or password".into()));
    };

    let parsed_hash = PasswordHash::new(&user.3).map_err(|_| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            "invalid password hash".into(),
        )
    })?;
    if Argon2::default()
        .verify_password(input.password.as_bytes(), &parsed_hash)
        .is_err()
    {
        record_security_event(
            &state,
            "branch.session.failed",
            Some(&login_email),
            serde_json::json!({}),
        )
        .await?;
        return Err((StatusCode::UNAUTHORIZED, "Invalid email or password".into()));
    }

    let token = Uuid::new_v4().simple().to_string();
    sqlx::query(
        "INSERT INTO sessions (token_hash, user_id, expires_at) VALUES (?, ?, unixepoch() + ?)",
    )
    .bind(token_digest(&token))
    .bind(user.0)
    .bind(state.offline_session_ttl_seconds)
    .execute(&state.db)
    .await
    .map_err(internal)?;
    record_security_event(
        &state,
        "branch.session.created",
        Some(&user.1),
        serde_json::json!({}),
    )
    .await?;
    let payload = session_payload(&state, user.0, user.1, user.2, user.4).await?;
    let cookie_name = session_cookie_name(&state.branch_id);
    let secure = if state.secure_session_cookie {
        "; Secure"
    } else {
        ""
    };
    let cookie = format!(
        "{cookie_name}={token}; HttpOnly; Path=/; SameSite=Lax; Max-Age={}{secure}",
        state.offline_session_ttl_seconds
    );
    Ok(([(SET_COOKIE, cookie)], Json(payload)))
}

async fn record_security_event(
    state: &AppState,
    event_type: &str,
    actor_email: Option<&str>,
    detail: serde_json::Value,
) -> Result<(), (StatusCode, String)> {
    sqlx::query(
        "INSERT INTO security_audit_outbox
            (event_id, event_type, actor_email, detail, occurred_at)
         VALUES (?, ?, ?, ?, strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))",
    )
    .bind(Uuid::new_v4().to_string())
    .bind(event_type)
    .bind(actor_email)
    .bind(detail.to_string())
    .execute(&state.db)
    .await
    .map_err(internal)?;
    Ok(())
}

async fn me(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<SessionPayload>, (StatusCode, String)> {
    let user = authenticated_user(&state, &headers).await?;
    Ok(Json(
        session_payload(&state, user.0, user.1, user.2, user.3).await?,
    ))
}

async fn identity_cache_status(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<IdentityCacheStatus>, (StatusCode, String)> {
    authenticated_user(&state, &headers).await?;
    let cached_at: Option<(String, Option<i64>)> = sqlx::query_as(
        "SELECT value,
                CAST(strftime('%s', 'now') - strftime('%s', value) AS INTEGER)
         FROM app_meta WHERE key = 'identity_cache_synced_at'",
    )
    .fetch_optional(&state.db)
    .await
    .map_err(internal)?;
    let (last_synced_at, age_seconds) = cached_at
        .map(|(value, age)| (Some(value), age))
        .unwrap_or((None, None));
    Ok(Json(IdentityCacheStatus {
        last_synced_at,
        age_seconds,
        max_age_seconds: 90,
    }))
}

async fn logout(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> (StatusCode, [(axum::http::HeaderName, String); 1]) {
    if let Some(token) = read_session_cookie(&headers, &state.branch_id) {
        let _ = sqlx::query("DELETE FROM sessions WHERE token_hash = ?")
            .bind(token_digest(token))
            .execute(&state.db)
            .await;
    }
    let secure = if state.secure_session_cookie {
        "; Secure"
    } else {
        ""
    };
    let cookie = format!(
        "{}=; HttpOnly; Path=/; SameSite=Lax; Max-Age=0{secure}",
        session_cookie_name(&state.branch_id)
    );
    (StatusCode::NO_CONTENT, [(SET_COOKIE, cookie)])
}

async fn session_payload(
    state: &AppState,
    id: i64,
    email: String,
    name: String,
    avatar: Option<String>,
) -> Result<SessionPayload, (StatusCode, String)> {
    let roles = user_roles(&state.db, id).await.map_err(internal)?;
    let permissions = user_permissions(&state.db, id).await.map_err(internal)?;
    let preferences_json: String = sqlx::query_scalar("SELECT preferences FROM users WHERE id = ?")
        .bind(id)
        .fetch_one(&state.db)
        .await
        .map_err(internal)?;
    let preferences = serde_json::from_str(&preferences_json).unwrap_or_default();
    let user = SessionUser {
        id,
        email,
        name,
        avatar,
        preferences,
        branch_id: state.branch_id.clone(),
        roles: roles.clone(),
    };
    Ok(SessionPayload {
        user,
        permissions,
        roles,
    })
}

async fn authenticated_user(
    state: &AppState,
    headers: &HeaderMap,
) -> Result<(i64, String, String, Option<String>), (StatusCode, String)> {
    let token = read_session_cookie(headers, &state.branch_id)
        .ok_or((StatusCode::UNAUTHORIZED, "Authentication required".into()))?;
    sqlx::query_as::<_, (i64, String, String, Option<String>)>(
        "SELECT users.id, users.email, users.name, users.avatar FROM sessions
         JOIN users ON users.id = sessions.user_id
         WHERE sessions.token_hash = ? AND sessions.expires_at > unixepoch()",
    )
    .bind(token_digest(token))
    .fetch_optional(&state.db)
    .await
    .map_err(internal)?
    .ok_or((StatusCode::UNAUTHORIZED, "Session expired".into()))
}

async fn user_roles(db: &SqlitePool, user_id: i64) -> Result<Vec<String>, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT roles.name FROM roles JOIN user_roles ON user_roles.role_id = roles.id
         WHERE user_roles.user_id = ? ORDER BY roles.name",
    )
    .bind(user_id)
    .fetch_all(db)
    .await
}

async fn user_permissions(db: &SqlitePool, user_id: i64) -> Result<Vec<String>, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT DISTINCT permissions.name FROM permissions
         JOIN role_permissions ON role_permissions.permission_id = permissions.id
         JOIN user_roles ON user_roles.role_id = role_permissions.role_id
         WHERE user_roles.user_id = ? ORDER BY permissions.name",
    )
    .bind(user_id)
    .fetch_all(db)
    .await
}

async fn require_permission(
    state: &AppState,
    headers: &HeaderMap,
    permission: &str,
) -> Result<(i64, String, String, Option<String>), (StatusCode, String)> {
    let user = authenticated_user(state, headers).await?;
    let permissions = user_permissions(&state.db, user.0)
        .await
        .map_err(internal)?;
    if !permissions.iter().any(|current| current == permission) {
        return Err((StatusCode::FORBIDDEN, "Permission denied".into()));
    }
    Ok(user)
}

async fn require_branch_admin_permission(
    state: &AppState,
    headers: &HeaderMap,
    permission: &str,
) -> Result<(i64, String, String, Option<String>), (StatusCode, String)> {
    let user = authenticated_user(state, headers).await?;
    let roles = user_roles(&state.db, user.0).await.map_err(internal)?;
    if !roles.iter().any(|role| role == "branch_admin") {
        return Err((StatusCode::FORBIDDEN, "Administrator role required".into()));
    }
    require_permission(state, headers, permission).await
}

async fn list_admin_users(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Vec<AdminUser>>, (StatusCode, String)> {
    require_branch_admin_permission(&state, &headers, "users:read").await?;
    let users = sqlx::query_as::<_, (i64, String, String, Option<String>, String)>(
        "SELECT id, email, name, avatar, created_at FROM users ORDER BY name, email",
    )
    .fetch_all(&state.db)
    .await
    .map_err(internal)?;
    let mut result = Vec::with_capacity(users.len());
    for (id, email, name, avatar, created_at) in users {
        result.push(AdminUser {
            id,
            email,
            name,
            avatar,
            roles: user_roles(&state.db, id).await.map_err(internal)?,
            created_at,
        });
    }
    Ok(Json(result))
}

async fn create_admin_user(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(input): Json<CreateAdminUser>,
) -> Result<(StatusCode, Json<AdminUser>), (StatusCode, String)> {
    require_branch_admin_permission(&state, &headers, "users:create").await?;
    let email = input.email.trim().to_lowercase();
    let name = input.name.trim();
    if !email.contains('@') || email.len() > 254 || name.is_empty() || name.len() > 120 {
        return Err((
            StatusCode::UNPROCESSABLE_ENTITY,
            "Invalid name or email".into(),
        ));
    }
    if input.password.len() < 10 || input.password.len() > 256 {
        return Err((
            StatusCode::UNPROCESSABLE_ENTITY,
            "Password must be 10-256 characters".into(),
        ));
    }
    let role_ids = resolve_role_ids(&state.db, &input.roles).await?;
    let local_email_exists: bool =
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM users WHERE email = ?)")
            .bind(&email)
            .fetch_one(&state.db)
            .await
            .map_err(internal)?;
    if local_email_exists {
        return Err((
            StatusCode::CONFLICT,
            "Email already exists in this branch".into(),
        ));
    }
    let identity = central_identity_upsert(
        &state,
        &CreateGlobalIdentity {
            email: email.clone(),
            name: name.into(),
            password: input.password,
            roles: input.roles.clone(),
        },
    )
    .await?;
    let result = sqlx::query(
        "INSERT INTO users(email, name, password_hash, central_identity_id) VALUES (?, ?, ?, ?)",
    )
    .bind(&email)
    .bind(name)
    .bind(&identity.password_hash)
    .bind(identity.id)
    .execute(&state.db)
    .await
    .map_err(|error| {
        if error.to_string().contains("UNIQUE constraint failed") {
            (StatusCode::CONFLICT, "Email already exists".into())
        } else {
            internal(error)
        }
    })?;
    let id = result.last_insert_rowid();
    replace_user_roles(&state.db, id, &role_ids).await?;
    Ok((
        StatusCode::CREATED,
        Json(AdminUser {
            id,
            email,
            name: name.into(),
            avatar: None,
            roles: input.roles,
            created_at: sqlx::query_scalar("SELECT created_at FROM users WHERE id = ?")
                .bind(id)
                .fetch_one(&state.db)
                .await
                .map_err(internal)?,
        }),
    ))
}

async fn update_admin_user(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
    Json(input): Json<UpdateAdminUser>,
) -> Result<Json<AdminUser>, (StatusCode, String)> {
    require_branch_admin_permission(&state, &headers, "users:update").await?;
    sync_identity_cache(&state)
        .await
        .map_err(|error| (StatusCode::BAD_GATEWAY, error))?;
    let email = input.email.trim().to_lowercase();
    let name = input.name.trim();
    if !email.contains('@') || email.len() > 254 || name.is_empty() || name.len() > 120 {
        return Err((
            StatusCode::UNPROCESSABLE_ENTITY,
            "Invalid name or email".into(),
        ));
    }
    if input
        .password
        .as_ref()
        .is_some_and(|password| password.len() < 10 || password.len() > 256)
    {
        return Err((
            StatusCode::UNPROCESSABLE_ENTITY,
            "Password must be 10-256 characters".into(),
        ));
    }
    let role_ids = resolve_role_ids(&state.db, &input.roles).await?;
    let current_email: String = sqlx::query_scalar("SELECT email FROM users WHERE id = ?")
        .bind(id)
        .fetch_optional(&state.db)
        .await
        .map_err(internal)?
        .ok_or((StatusCode::NOT_FOUND, "User not found".into()))?;
    let password = input
        .password
        .as_ref()
        .filter(|password| !password.is_empty())
        .map(String::as_str);
    let identity =
        central_identity_update(&state, &current_email, &email, name, password, &input.roles)
            .await?;
    let result = sqlx::query(
        "UPDATE users SET email = ?, name = ?, password_hash = ?, central_identity_id = ?
         WHERE id = ?",
    )
    .bind(&identity.email)
    .bind(&identity.name)
    .bind(&identity.password_hash)
    .bind(identity.id)
    .bind(id)
    .execute(&state.db)
    .await
    .map_err(|error| {
        if error.to_string().contains("UNIQUE constraint failed") {
            (StatusCode::CONFLICT, "Email already exists".into())
        } else {
            internal(error)
        }
    })?;
    if result.rows_affected() == 0 {
        return Err((StatusCode::NOT_FOUND, "User not found".into()));
    }
    replace_user_roles(&state.db, id, &role_ids).await?;
    let user = sqlx::query_as::<_, (String, String, Option<String>, String)>(
        "SELECT email, name, avatar, created_at FROM users WHERE id = ?",
    )
    .bind(id)
    .fetch_one(&state.db)
    .await
    .map_err(internal)?;
    Ok(Json(AdminUser {
        id,
        email: user.0,
        name: user.1,
        avatar: user.2,
        roles: input.roles,
        created_at: user.3,
    }))
}

async fn delete_admin_user(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> Result<StatusCode, (StatusCode, String)> {
    let current = require_branch_admin_permission(&state, &headers, "users:delete").await?;
    if current.0 == id {
        return Err((
            StatusCode::CONFLICT,
            "You cannot delete your own account".into(),
        ));
    }
    sync_identity_cache(&state)
        .await
        .map_err(|error| (StatusCode::BAD_GATEWAY, error))?;
    let email: String = sqlx::query_scalar("SELECT email FROM users WHERE id = ?")
        .bind(id)
        .fetch_optional(&state.db)
        .await
        .map_err(internal)?
        .ok_or((StatusCode::NOT_FOUND, "User not found".into()))?;
    central_identity_delete(&state, &email).await?;
    let result = sqlx::query("DELETE FROM users WHERE id = ?")
        .bind(id)
        .execute(&state.db)
        .await
        .map_err(internal)?;
    if result.rows_affected() == 0 {
        return Err((StatusCode::NOT_FOUND, "User not found".into()));
    }
    Ok(StatusCode::NO_CONTENT)
}

async fn resolve_role_ids(
    db: &SqlitePool,
    names: &[String],
) -> Result<Vec<i64>, (StatusCode, String)> {
    let mut result = Vec::new();
    for name in names {
        let id = sqlx::query_scalar("SELECT id FROM roles WHERE name = ?")
            .bind(name.trim())
            .fetch_optional(db)
            .await
            .map_err(internal)?
            .ok_or((
                StatusCode::UNPROCESSABLE_ENTITY,
                format!("Unknown role: {name}"),
            ))?;
        result.push(id);
    }
    Ok(result)
}

async fn replace_user_roles(
    db: &SqlitePool,
    user_id: i64,
    role_ids: &[i64],
) -> Result<(), (StatusCode, String)> {
    let mut tx = db.begin().await.map_err(internal)?;
    sqlx::query("DELETE FROM user_roles WHERE user_id = ?")
        .bind(user_id)
        .execute(&mut *tx)
        .await
        .map_err(internal)?;
    for role_id in role_ids {
        sqlx::query("INSERT INTO user_roles(user_id, role_id) VALUES (?, ?)")
            .bind(user_id)
            .bind(role_id)
            .execute(&mut *tx)
            .await
            .map_err(internal)?;
    }
    tx.commit().await.map_err(internal)?;
    Ok(())
}

async fn list_admin_roles(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Vec<AdminRole>>, (StatusCode, String)> {
    require_branch_admin_permission(&state, &headers, "roles:read").await?;
    let rows = sqlx::query_as::<_, (i64, String, bool)>(
        "SELECT id, name, is_system FROM roles ORDER BY name",
    )
    .fetch_all(&state.db)
    .await
    .map_err(internal)?;
    let mut roles = Vec::with_capacity(rows.len());
    for (id, name, is_system) in rows {
        let permissions = sqlx::query_scalar(
            "SELECT permissions.name FROM permissions JOIN role_permissions
             ON role_permissions.permission_id = permissions.id
             WHERE role_permissions.role_id = ? ORDER BY permissions.name",
        )
        .bind(id)
        .fetch_all(&state.db)
        .await
        .map_err(internal)?;
        let users_count = sqlx::query_scalar("SELECT COUNT(*) FROM user_roles WHERE role_id = ?")
            .bind(id)
            .fetch_one(&state.db)
            .await
            .map_err(internal)?;
        roles.push(AdminRole {
            id,
            name,
            is_system,
            permissions,
            users_count,
        });
    }
    Ok(Json(roles))
}

async fn save_role(
    state: &AppState,
    id: Option<i64>,
    input: SaveRole,
) -> Result<AdminRole, (StatusCode, String)> {
    let name = input.name.trim();
    if name.is_empty() || name.len() > 80 {
        return Err((
            StatusCode::UNPROCESSABLE_ENTITY,
            "Role name must be 1-80 characters".into(),
        ));
    }
    let mut tx = state.db.begin().await.map_err(internal)?;
    let role_id = if let Some(id) = id {
        let result = sqlx::query("UPDATE roles SET name = ? WHERE id = ? AND is_system = 0")
            .bind(name)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(internal)?;
        if result.rows_affected() == 0 {
            return Err((StatusCode::NOT_FOUND, "Role not found or protected".into()));
        }
        id
    } else {
        sqlx::query("INSERT INTO roles(name, is_system) VALUES (?, 0)")
            .bind(name)
            .execute(&mut *tx)
            .await
            .map_err(|error| {
                if error.to_string().contains("UNIQUE constraint failed") {
                    (StatusCode::CONFLICT, "Role already exists".into())
                } else {
                    internal(error)
                }
            })?
            .last_insert_rowid()
    };
    sqlx::query("DELETE FROM role_permissions WHERE role_id = ?")
        .bind(role_id)
        .execute(&mut *tx)
        .await
        .map_err(internal)?;
    for permission in &input.permissions {
        let permission_id: i64 = sqlx::query_scalar("SELECT id FROM permissions WHERE name = ?")
            .bind(permission)
            .fetch_optional(&mut *tx)
            .await
            .map_err(internal)?
            .ok_or((
                StatusCode::UNPROCESSABLE_ENTITY,
                format!("Unknown permission: {permission}"),
            ))?;
        sqlx::query("INSERT INTO role_permissions(role_id, permission_id) VALUES (?, ?)")
            .bind(role_id)
            .bind(permission_id)
            .execute(&mut *tx)
            .await
            .map_err(internal)?;
    }
    tx.commit().await.map_err(internal)?;
    let permissions = sqlx::query_scalar(
        "SELECT permissions.name FROM permissions JOIN role_permissions
         ON role_permissions.permission_id = permissions.id WHERE role_permissions.role_id = ? ORDER BY permissions.name",
    ).bind(role_id).fetch_all(&state.db).await.map_err(internal)?;
    let users_count = sqlx::query_scalar("SELECT COUNT(*) FROM user_roles WHERE role_id = ?")
        .bind(role_id)
        .fetch_one(&state.db)
        .await
        .map_err(internal)?;
    Ok(AdminRole {
        id: role_id,
        name: name.into(),
        is_system: false,
        permissions,
        users_count,
    })
}

async fn create_admin_role(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(input): Json<SaveRole>,
) -> Result<(StatusCode, Json<AdminRole>), (StatusCode, String)> {
    require_branch_admin_permission(&state, &headers, "roles:create").await?;
    Ok((
        StatusCode::CREATED,
        Json(save_role(&state, None, input).await?),
    ))
}

async fn update_admin_role(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
    Json(input): Json<SaveRole>,
) -> Result<Json<AdminRole>, (StatusCode, String)> {
    require_branch_admin_permission(&state, &headers, "roles:update").await?;
    Ok(Json(save_role(&state, Some(id), input).await?))
}

async fn delete_admin_role(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> Result<StatusCode, (StatusCode, String)> {
    require_branch_admin_permission(&state, &headers, "roles:delete").await?;
    let result = sqlx::query("DELETE FROM roles WHERE id = ? AND is_system = 0")
        .bind(id)
        .execute(&state.db)
        .await
        .map_err(internal)?;
    if result.rows_affected() == 0 {
        return Err((StatusCode::NOT_FOUND, "Role not found or protected".into()));
    }
    Ok(StatusCode::NO_CONTENT)
}

async fn list_admin_permissions(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Vec<AdminPermission>>, (StatusCode, String)> {
    require_branch_admin_permission(&state, &headers, "permissions:read").await?;
    let rows = sqlx::query_as::<_, (i64, String, String, i64)>(
        "SELECT permissions.id, permissions.name, permissions.description, COUNT(role_permissions.role_id)
         FROM permissions LEFT JOIN role_permissions ON role_permissions.permission_id = permissions.id
         GROUP BY permissions.id ORDER BY permissions.name",
    ).fetch_all(&state.db).await.map_err(internal)?;
    Ok(Json(
        rows.into_iter()
            .map(|(id, name, description, roles_count)| AdminPermission {
                id,
                name,
                description,
                roles_count,
            })
            .collect(),
    ))
}

async fn create_admin_permission(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(input): Json<SavePermission>,
) -> Result<(StatusCode, Json<AdminPermission>), (StatusCode, String)> {
    require_branch_admin_permission(&state, &headers, "permissions:create").await?;
    let name = input.name.trim();
    if name.is_empty() || name.len() > 100 || !name.contains(':') {
        return Err((
            StatusCode::UNPROCESSABLE_ENTITY,
            "Permission must use a namespace:action name".into(),
        ));
    }
    let description = input.description.unwrap_or_default();
    let result = sqlx::query("INSERT INTO permissions(name, description) VALUES (?, ?)")
        .bind(name)
        .bind(description.trim())
        .execute(&state.db)
        .await
        .map_err(|error| {
            if error.to_string().contains("UNIQUE constraint failed") {
                (StatusCode::CONFLICT, "Permission already exists".into())
            } else {
                internal(error)
            }
        })?;
    Ok((
        StatusCode::CREATED,
        Json(AdminPermission {
            id: result.last_insert_rowid(),
            name: name.into(),
            description,
            roles_count: 0,
        }),
    ))
}

async fn update_admin_permission(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
    Json(input): Json<SavePermission>,
) -> Result<Json<AdminPermission>, (StatusCode, String)> {
    require_branch_admin_permission(&state, &headers, "permissions:update").await?;
    let name = input.name.trim();
    if name.is_empty() || name.len() > 100 || !name.contains(':') {
        return Err((
            StatusCode::UNPROCESSABLE_ENTITY,
            "Permission must use a namespace:action name".into(),
        ));
    }
    let existing_name: Option<String> =
        sqlx::query_scalar("SELECT name FROM permissions WHERE id = ?")
            .bind(id)
            .fetch_optional(&state.db)
            .await
            .map_err(internal)?;
    let existing_name =
        existing_name.ok_or((StatusCode::NOT_FOUND, "Permission not found".into()))?;
    if is_protected_permission(&existing_name) {
        return Err((
            StatusCode::FORBIDDEN,
            "System permission is protected".into(),
        ));
    }
    let result = sqlx::query("UPDATE permissions SET name = ?, description = ? WHERE id = ?")
        .bind(name)
        .bind(input.description.unwrap_or_default().trim())
        .bind(id)
        .execute(&state.db)
        .await
        .map_err(|error| {
            if error.to_string().contains("UNIQUE constraint failed") {
                (StatusCode::CONFLICT, "Permission already exists".into())
            } else {
                internal(error)
            }
        })?;
    if result.rows_affected() == 0 {
        return Err((StatusCode::NOT_FOUND, "Permission not found".into()));
    }
    let (description, roles_count): (String, i64) = sqlx::query_as(
        "SELECT permissions.description, COUNT(role_permissions.role_id) FROM permissions
         LEFT JOIN role_permissions ON role_permissions.permission_id = permissions.id
         WHERE permissions.id = ? GROUP BY permissions.id",
    )
    .bind(id)
    .fetch_one(&state.db)
    .await
    .map_err(internal)?;
    Ok(Json(AdminPermission {
        id,
        name: name.into(),
        description,
        roles_count,
    }))
}

async fn delete_admin_permission(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> Result<StatusCode, (StatusCode, String)> {
    require_branch_admin_permission(&state, &headers, "permissions:delete").await?;
    let existing_name: Option<String> =
        sqlx::query_scalar("SELECT name FROM permissions WHERE id = ?")
            .bind(id)
            .fetch_optional(&state.db)
            .await
            .map_err(internal)?;
    let existing_name =
        existing_name.ok_or((StatusCode::NOT_FOUND, "Permission not found".into()))?;
    if is_protected_permission(&existing_name) {
        return Err((
            StatusCode::FORBIDDEN,
            "System permission is protected".into(),
        ));
    }
    let result = sqlx::query("DELETE FROM permissions WHERE id = ?")
        .bind(id)
        .execute(&state.db)
        .await
        .map_err(internal)?;
    if result.rows_affected() == 0 {
        return Err((StatusCode::NOT_FOUND, "Permission not found".into()));
    }
    Ok(StatusCode::NO_CONTENT)
}

fn is_protected_permission(name: &str) -> bool {
    matches!(
        name,
        "work_orders:read"
            | "work_orders:create"
            | "sync:run"
            | "users:read"
            | "users:create"
            | "users:update"
            | "users:delete"
            | "roles:read"
            | "roles:create"
            | "roles:update"
            | "roles:delete"
            | "permissions:read"
            | "permissions:create"
            | "permissions:update"
            | "permissions:delete"
    )
}

async fn update_avatar(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(input): Json<SaveAvatar>,
) -> Result<Json<SessionPayload>, (StatusCode, String)> {
    let user = authenticated_user(&state, &headers).await?;
    if let Some(avatar) = &input.avatar
        && (avatar.len() > 1_500_000
            || !(avatar.starts_with("data:image/png;base64,")
                || avatar.starts_with("data:image/jpeg;base64,")
                || avatar.starts_with("data:image/webp;base64,")))
    {
        return Err((
            StatusCode::UNPROCESSABLE_ENTITY,
            "Avatar must be a PNG, JPEG, or WebP under 1 MB".into(),
        ));
    }
    sqlx::query("UPDATE users SET avatar = ? WHERE id = ?")
        .bind(&input.avatar)
        .bind(user.0)
        .execute(&state.db)
        .await
        .map_err(internal)?;
    Ok(Json(
        session_payload(&state, user.0, user.1, user.2, input.avatar).await?,
    ))
}

async fn update_preferences(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(input): Json<SavePreferences>,
) -> Result<Json<SessionPayload>, (StatusCode, String)> {
    let user = authenticated_user(&state, &headers).await?;
    if !matches!(input.theme.as_str(), "light" | "dark" | "system")
        || !matches!(input.font.as_str(), "inter" | "manrope" | "system")
        || !matches!(input.density.as_str(), "comfortable" | "compact")
        || input.items.is_empty()
        || input.items.iter().any(|item| {
            !matches!(
                item.as_str(),
                "recents" | "home" | "applications" | "desktop" | "downloads" | "documents"
            )
        })
    {
        return Err((
            StatusCode::UNPROCESSABLE_ENTITY,
            "Invalid display preference".into(),
        ));
    }
    let preferences = UserPreferences {
        theme: input.theme,
        font: input.font,
        density: input.density,
        items: input.items,
    };
    let encoded = serde_json::to_string(&preferences).map_err(|error| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Could not encode preferences: {error}"),
        )
    })?;
    sqlx::query("UPDATE users SET preferences = ? WHERE id = ?")
        .bind(encoded)
        .bind(user.0)
        .execute(&state.db)
        .await
        .map_err(internal)?;
    Ok(Json(
        session_payload(&state, user.0, user.1, user.2, user.3).await?,
    ))
}

fn session_cookie_name(branch_id: &str) -> String {
    format!("fieldwork_session_{}", branch_id.replace('-', "_"))
}

fn read_session_cookie<'a>(headers: &'a HeaderMap, branch_id: &str) -> Option<&'a str> {
    let name = session_cookie_name(branch_id);
    headers
        .get(axum::http::header::COOKIE)?
        .to_str()
        .ok()?
        .split(';')
        .map(str::trim)
        .find_map(|cookie| cookie.strip_prefix(&format!("{name}=")))
}

fn token_digest(token: &str) -> String {
    format!("{:x}", Sha256::digest(token.as_bytes()))
}

async fn create_work_order(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(input): Json<CreateWorkOrder>,
) -> Result<(StatusCode, Json<WorkOrder>), (StatusCode, String)> {
    require_permission(&state, &headers, "work_orders:create").await?;
    let description = input.description.trim();
    if description.is_empty() || description.len() > 500 {
        return Err((
            StatusCode::UNPROCESSABLE_ENTITY,
            "description must be 1-500 characters".into(),
        ));
    }
    let id = Uuid::new_v4();
    let operation_id = Uuid::new_v4();
    let mut tx = state.db.begin().await.map_err(internal)?;
    let sequence: i64 = sqlx::query_scalar("SELECT COALESCE(MAX(sequence), 0) + 1 FROM outbox")
        .fetch_one(&mut *tx)
        .await
        .map_err(internal)?;
    sqlx::query("INSERT INTO work_orders (id, description, sync_status) VALUES (?, ?, 'pending')")
        .bind(id.to_string())
        .bind(description)
        .execute(&mut *tx)
        .await
        .map_err(internal)?;
    let payload = serde_json::json!({"work_order_id": id, "description": description});
    sqlx::query("INSERT INTO outbox (operation_id, sequence, operation_type, payload) VALUES (?, ?, 'work_order.created', ?)")
        .bind(operation_id.to_string()).bind(sequence).bind(payload.to_string())
        .execute(&mut *tx).await.map_err(internal)?;
    tx.commit().await.map_err(internal)?;
    Ok((
        StatusCode::CREATED,
        Json(WorkOrder {
            id,
            branch_id: state.branch_id.clone(),
            description: description.into(),
            sync_status: "pending".into(),
            sync_error: None,
            sync_attempts: 0,
            sync_created_at: time::OffsetDateTime::now_utc()
                .format(&time::format_description::well_known::Rfc3339)
                .unwrap_or_default(),
            sync_last_attempt_at: None,
        }),
    ))
}

async fn list_work_orders(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(page): Query<WorkOrderPage>,
) -> Result<Json<Vec<WorkOrder>>, (StatusCode, String)> {
    require_permission(&state, &headers, "work_orders:read").await?;
    let limit = page.limit.unwrap_or(200).clamp(1, 200);
    let offset = page.offset.unwrap_or(0).max(0);
    let rows = sqlx::query_as::<
        _,
        (
            String,
            String,
            String,
            Option<String>,
            i64,
            String,
            Option<String>,
        ),
    >(
        "SELECT w.id, w.description, w.sync_status, w.sync_error,
                COALESCE(o.attempts,0), COALESCE(o.created_at,''), o.last_attempt_at
         FROM work_orders w LEFT JOIN outbox o
           ON json_extract(o.payload,'$.work_order_id')=w.id
         ORDER BY w.rowid DESC LIMIT ? OFFSET ?",
    )
    .bind(limit)
    .bind(offset)
    .fetch_all(&state.db)
    .await
    .map_err(internal)?;
    let result = rows
        .into_iter()
        .filter_map(
            |(
                id,
                description,
                sync_status,
                sync_error,
                sync_attempts,
                sync_created_at,
                sync_last_attempt_at,
            )| {
                Uuid::parse_str(&id).ok().map(|id| WorkOrder {
                    id,
                    branch_id: state.branch_id.clone(),
                    description,
                    sync_status,
                    sync_error,
                    sync_attempts,
                    sync_created_at,
                    sync_last_attempt_at,
                })
            },
        )
        .collect();
    Ok(Json(result))
}

async fn generate_sync_insight(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<SyncInsightResponse>, (StatusCode, String)> {
    require_permission(&state, &headers, "work_orders:read").await?;
    let rows = sqlx::query_as::<_, (String, Option<String>)>(
        "SELECT sync_status, sync_error
         FROM work_orders ORDER BY rowid DESC LIMIT 200",
    )
    .fetch_all(&state.db)
    .await
    .map_err(internal)?;

    let mut pending = 0;
    let mut sending = 0;
    let mut confirmed = 0;
    let mut rejected = 0;
    let mut sequence_conflicts = 0;
    let mut authorization_errors = 0;
    let mut unsupported_operations = 0;
    let mut other_errors = 0;
    for (status, error) in &rows {
        match status.as_str() {
            "pending" => pending += 1,
            "sending" => sending += 1,
            "confirmed" => confirmed += 1,
            "rejected" => {
                rejected += 1;
                match classify_sync_failure(error.as_deref().unwrap_or_default()) {
                    SyncFailureCategory::SequenceConflict => sequence_conflicts += 1,
                    SyncFailureCategory::Authorization => authorization_errors += 1,
                    SyncFailureCategory::UnsupportedOperation => unsupported_operations += 1,
                    SyncFailureCategory::Other => other_errors += 1,
                }
            }
            _ => {}
        }
    }

    let input = SyncInsightInput {
        pending: CountBand::from_count(pending),
        sending: CountBand::from_count(sending),
        confirmed: CountBand::from_count(confirmed),
        rejected: CountBand::from_count(rejected),
        sequence_conflicts: CountBand::from_count(sequence_conflicts),
        authorization_errors: CountBand::from_count(authorization_errors),
        unsupported_operations: CountBand::from_count(unsupported_operations),
        other_errors: CountBand::from_count(other_errors),
    };
    let response = state
        .client
        .post(format!(
            "{}/api/v1/ai/sync-insight",
            state.central_url.trim_end_matches('/')
        ))
        .timeout(std::time::Duration::from_secs(40))
        .header("x-fieldwork-agent-token", &state.central_agent_token)
        .json(&input)
        .send()
        .await
        .map_err(|_| {
            (
                StatusCode::SERVICE_UNAVAILABLE,
                "AI assistance is temporarily unavailable".into(),
            )
        })?;
    if response.status() == StatusCode::TOO_MANY_REQUESTS {
        return Err((
            StatusCode::TOO_MANY_REQUESTS,
            "AI assistance is rate-limited; try again shortly".into(),
        ));
    }
    if !response.status().is_success() {
        return Err((
            StatusCode::SERVICE_UNAVAILABLE,
            "AI assistance is temporarily unavailable".into(),
        ));
    }
    response.json().await.map(Json).map_err(|_| {
        (
            StatusCode::BAD_GATEWAY,
            "AI assistance returned an invalid response".into(),
        )
    })
}

#[derive(Debug, PartialEq, Eq)]
enum SyncFailureCategory {
    SequenceConflict,
    Authorization,
    UnsupportedOperation,
    Other,
}

fn classify_sync_failure(error: &str) -> SyncFailureCategory {
    let normalized = error.to_ascii_lowercase();
    if normalized.contains("sequence") || normalized.contains("conflict") {
        SyncFailureCategory::SequenceConflict
    } else if normalized.contains("unauthorized")
        || normalized.contains("forbidden")
        || normalized.contains("credential")
    {
        SyncFailureCategory::Authorization
    } else if normalized.contains("unsupported") || normalized.contains("invalid operation") {
        SyncFailureCategory::UnsupportedOperation
    } else {
        SyncFailureCategory::Other
    }
}

async fn refresh_inventory_cache(state: &AppState) -> Result<(), (StatusCode, String)> {
    let response = state
        .client
        .get(format!("{}/api/v1/inventory", state.central_url))
        .header("x-fieldwork-agent-token", &state.central_agent_token)
        .send()
        .await
        .map_err(|error| (StatusCode::BAD_GATEWAY, error.to_string()))?;
    if !response.status().is_success() {
        return Err((
            StatusCode::BAD_GATEWAY,
            "Central inventory is unavailable".into(),
        ));
    }
    let items: Vec<CentralInventoryItem> = response
        .json()
        .await
        .map_err(|error| (StatusCode::BAD_GATEWAY, error.to_string()))?;
    let mut tx = state.db.begin().await.map_err(internal)?;
    sqlx::query("UPDATE inventory_cache SET active = 0")
        .execute(&mut *tx)
        .await
        .map_err(internal)?;
    for item in items {
        let local_pending: i64 = sqlx::query_scalar(
            "SELECT COALESCE(SUM(quantity),0) FROM inventory_consumptions WHERE item_id=? AND sync_status='pending'",
        ).bind(&item.id).fetch_one(&mut *tx).await.map_err(internal)?;
        // Central may already have applied an operation whose receipt was lost.
        // Keep it counted as pending locally until the receipt is durably recorded.
        let baseline = item.consumed.saturating_sub(local_pending);
        sqlx::query(
            "INSERT INTO inventory_cache (item_id,name,unit,quota,consumed,active)
             VALUES (?,?,?,?,?,1)
             ON CONFLICT(item_id) DO UPDATE SET name=excluded.name, unit=excluded.unit,
               quota=excluded.quota, consumed=MAX(inventory_cache.consumed, excluded.consumed), active=1",
        ).bind(item.id).bind(item.name).bind(item.unit).bind(item.quota).bind(baseline)
         .execute(&mut *tx).await.map_err(internal)?;
    }
    tx.commit().await.map_err(internal)?;
    Ok(())
}

async fn list_inventory(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Vec<InventoryItem>>, (StatusCode, String)> {
    require_permission(&state, &headers, "inventory:read").await?;
    // Keep serving the durable local snapshot when central is offline.
    let _ = refresh_inventory_cache(&state).await;
    let rows = sqlx::query_as::<_, (String, String, String, i64, i64)>(
        "SELECT item_id,name,unit,quota,consumed FROM inventory_cache WHERE active=1 ORDER BY name",
    )
    .fetch_all(&state.db)
    .await
    .map_err(internal)?;
    let mut result = Vec::with_capacity(rows.len());
    for (id, name, unit, quota, consumed) in rows {
        let pending: i64 = sqlx::query_scalar(
            "SELECT COALESCE(SUM(quantity),0) FROM inventory_consumptions WHERE item_id=? AND sync_status='pending'",
        ).bind(&id).fetch_one(&state.db).await.map_err(internal)?;
        result.push(InventoryItem {
            id,
            name,
            unit,
            quota,
            consumed,
            pending,
            available: quota.saturating_sub(consumed).saturating_sub(pending),
            over_quota: consumed.saturating_add(pending) > quota,
        });
    }
    Ok(Json(result))
}

async fn consume_inventory(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(input): Json<ConsumeInventoryInput>,
) -> Result<(StatusCode, Json<serde_json::Value>), (StatusCode, String)> {
    require_permission(&state, &headers, "inventory:consume").await?;
    if input.quantity <= 0 {
        return Err((
            StatusCode::UNPROCESSABLE_ENTITY,
            "quantity must be a positive integer".into(),
        ));
    }
    let item_id = Uuid::parse_str(&input.item_id)
        .map_err(|_| (StatusCode::UNPROCESSABLE_ENTITY, "invalid item_id".into()))?;
    let _ = refresh_inventory_cache(&state).await;
    let id = Uuid::new_v4();
    let operation_id = Uuid::new_v4();
    let mut tx = state.db.begin().await.map_err(internal)?;
    let item: Option<(i64, i64)> =
        sqlx::query_as("SELECT quota,consumed FROM inventory_cache WHERE item_id=? AND active=1")
            .bind(item_id.to_string())
            .fetch_optional(&mut *tx)
            .await
            .map_err(internal)?;
    let (quota, consumed) = item.ok_or((
        StatusCode::NOT_FOUND,
        "inventory item is not available at this branch".into(),
    ))?;
    let pending: i64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(quantity),0) FROM inventory_consumptions WHERE item_id=? AND sync_status='pending'",
    ).bind(item_id.to_string()).fetch_one(&mut *tx).await.map_err(internal)?;
    if quota.saturating_sub(consumed).saturating_sub(pending) < input.quantity {
        return Err((StatusCode::CONFLICT, "insufficient local quota".into()));
    }
    let sequence: i64 = sqlx::query_scalar("SELECT COALESCE(MAX(sequence),0)+1 FROM outbox")
        .fetch_one(&mut *tx)
        .await
        .map_err(internal)?;
    let payload = serde_json::json!({
        "consumption_id": id,
        "item_id": item_id,
        "quantity": input.quantity
    });
    sqlx::query("INSERT INTO inventory_consumptions (id,item_id,quantity) VALUES (?,?,?)")
        .bind(id.to_string())
        .bind(item_id.to_string())
        .bind(input.quantity)
        .execute(&mut *tx)
        .await
        .map_err(internal)?;
    sqlx::query("INSERT INTO outbox (operation_id,sequence,operation_type,payload) VALUES (?,?, 'inventory.consumed', ?)")
        .bind(operation_id.to_string()).bind(sequence).bind(payload.to_string())
        .execute(&mut *tx).await.map_err(internal)?;
    tx.commit().await.map_err(internal)?;
    Ok((
        StatusCode::CREATED,
        Json(serde_json::json!({
            "id": id, "item_id": item_id, "quantity": input.quantity, "sync_status": "pending"
        })),
    ))
}

async fn list_notifications(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(page): Query<NotificationPage>,
) -> Result<Json<NotificationList>, (StatusCode, String)> {
    let (user_id, _, _, _) = authenticated_user(&state, &headers).await?;
    let limit = page.limit.unwrap_or(50).clamp(1, 100);
    let rows = sqlx::query_as::<
        _,
        (
            i64,
            String,
            Option<String>,
            Option<String>,
            String,
            Option<String>,
        ),
    >(
        "SELECT id, event_type, work_order_id, detail, created_at, read_at
         FROM notifications WHERE user_id = ? ORDER BY created_at DESC, id DESC LIMIT ?",
    )
    .bind(user_id)
    .bind(limit)
    .fetch_all(&state.db)
    .await
    .map_err(internal)?;
    let unread_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM notifications WHERE user_id = ? AND read_at IS NULL",
    )
    .bind(user_id)
    .fetch_one(&state.db)
    .await
    .map_err(internal)?;
    Ok(Json(NotificationList {
        items: rows
            .into_iter()
            .map(
                |(id, event_type, work_order_id, detail, created_at, read_at)| Notification {
                    id,
                    event_type,
                    work_order_id,
                    detail,
                    created_at,
                    read_at,
                },
            )
            .collect(),
        unread_count,
    }))
}

async fn mark_notification_read(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(notification_id): Path<i64>,
) -> Result<StatusCode, (StatusCode, String)> {
    let (user_id, _, _, _) = authenticated_user(&state, &headers).await?;
    let result = sqlx::query(
        "UPDATE notifications SET read_at = COALESCE(read_at, CURRENT_TIMESTAMP)
         WHERE id = ? AND user_id = ?",
    )
    .bind(notification_id)
    .bind(user_id)
    .execute(&state.db)
    .await
    .map_err(internal)?;
    if result.rows_affected() == 0 {
        return Err((StatusCode::NOT_FOUND, "Notification not found".into()));
    }
    Ok(StatusCode::NO_CONTENT)
}

async fn mark_all_notifications_read(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<StatusCode, (StatusCode, String)> {
    let (user_id, _, _, _) = authenticated_user(&state, &headers).await?;
    sqlx::query(
        "UPDATE notifications SET read_at = CURRENT_TIMESTAMP
         WHERE user_id = ? AND read_at IS NULL",
    )
    .bind(user_id)
    .execute(&state.db)
    .await
    .map_err(internal)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn retry_work_order(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(input): Json<RetryWorkOrderInput>,
) -> Result<Json<WorkOrder>, (StatusCode, String)> {
    let actor = require_permission(&state, &headers, "work_orders:create").await?;
    let reason = input.reason.trim();
    if reason.is_empty() || reason.len() > 500 {
        return Err((
            StatusCode::BAD_REQUEST,
            "Resolution reason must be between 1 and 500 characters".into(),
        ));
    }
    let id_string = id.to_string();
    let mut tx = state.db.begin().await.map_err(internal)?;
    let order = sqlx::query_as::<_, (String, String)>(
        "SELECT description, sync_status FROM work_orders WHERE id = ?",
    )
    .bind(&id_string)
    .fetch_optional(&mut *tx)
    .await
    .map_err(internal)?
    .ok_or((StatusCode::NOT_FOUND, "Work order not found".into()))?;
    if order.1 != "rejected" {
        return Err((
            StatusCode::CONFLICT,
            "Only rejected work orders can be retried".into(),
        ));
    }
    let previous_operation_id: String = sqlx::query_scalar(
        "SELECT operation_id FROM outbox
         WHERE status='rejected' AND json_extract(payload,'$.work_order_id')=?
         ORDER BY sequence DESC LIMIT 1",
    )
    .bind(&id_string)
    .fetch_optional(&mut *tx)
    .await
    .map_err(internal)?
    .ok_or((
        StatusCode::CONFLICT,
        "Rejected operation history is missing".into(),
    ))?;

    let sequence: i64 = sqlx::query_scalar("SELECT COALESCE(MAX(sequence), 0) + 1 FROM outbox")
        .fetch_one(&mut *tx)
        .await
        .map_err(internal)?;
    let operation_id = Uuid::new_v4();
    let payload = serde_json::json!({
        "work_order_id": id,
        "description": order.0,
    });
    sqlx::query(
        "UPDATE outbox SET status = 'superseded' WHERE status = 'rejected' AND json_extract(payload, '$.work_order_id') = ?",
    )
    .bind(&id_string)
    .execute(&mut *tx)
    .await
    .map_err(internal)?;
    sqlx::query(
        "INSERT INTO sync_decisions
         (work_order_id, previous_operation_id, replacement_operation_id,
          actor_user_id, actor_email, reason)
         VALUES (?, ?, ?, ?, ?, ?)",
    )
    .bind(&id_string)
    .bind(previous_operation_id)
    .bind(operation_id.to_string())
    .bind(actor.0)
    .bind(actor.1)
    .bind(reason)
    .execute(&mut *tx)
    .await
    .map_err(internal)?;
    sqlx::query(
        "INSERT INTO outbox (operation_id, sequence, operation_type, payload) VALUES (?, ?, 'work_order.created', ?)",
    )
    .bind(operation_id.to_string())
    .bind(sequence)
    .bind(payload.to_string())
    .execute(&mut *tx)
    .await
    .map_err(internal)?;
    sqlx::query("UPDATE work_orders SET sync_status = 'pending', sync_error = NULL WHERE id = ?")
        .bind(&id_string)
        .execute(&mut *tx)
        .await
        .map_err(internal)?;
    tx.commit().await.map_err(internal)?;

    Ok(Json(WorkOrder {
        id,
        branch_id: state.branch_id.clone(),
        description: order.0,
        sync_status: "pending".into(),
        sync_error: None,
        sync_attempts: 0,
        sync_created_at: time::OffsetDateTime::now_utc()
            .format(&time::format_description::well_known::Rfc3339)
            .unwrap_or_default(),
        sync_last_attempt_at: None,
    }))
}

async fn work_order_sync_history(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<Vec<SyncDecision>>, (StatusCode, String)> {
    require_permission(&state, &headers, "work_orders:read").await?;
    let exists: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM work_orders WHERE id=?")
        .bind(id.to_string())
        .fetch_one(&state.db)
        .await
        .map_err(internal)?;
    if exists == 0 {
        return Err((StatusCode::NOT_FOUND, "Work order not found".into()));
    }
    let rows = sqlx::query_as::<_, (i64, String, String, String, String, String)>(
        "SELECT id, previous_operation_id, replacement_operation_id,
                actor_email, reason, decided_at
         FROM sync_decisions WHERE work_order_id=? ORDER BY id DESC",
    )
    .bind(id.to_string())
    .fetch_all(&state.db)
    .await
    .map_err(internal)?;
    Ok(Json(
        rows.into_iter()
            .map(
                |(
                    id,
                    previous_operation_id,
                    replacement_operation_id,
                    actor_email,
                    reason,
                    decided_at,
                )| SyncDecision {
                    id,
                    previous_operation_id,
                    replacement_operation_id,
                    actor_email,
                    reason,
                    decided_at,
                },
            )
            .collect(),
    ))
}

async fn sync_now(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<usize>, (StatusCode, String)> {
    require_permission(&state, &headers, "sync:run").await?;
    let count = sync_pending(&state)
        .await
        .map_err(|e| (StatusCode::BAD_GATEWAY, e))?;
    sqlx::query(
        "INSERT INTO app_meta (key, value)
         VALUES ('last_sync_at', strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
    )
    .execute(&state.db)
    .await
    .map_err(internal)?;
    Ok(Json(count))
}

async fn sync_loop(state: AppState) {
    let mut delay = Duration::from_secs(2);
    loop {
        match sync_pending(&state).await {
            Ok(_) => {
                delay = Duration::from_secs(2);
                let _ = sqlx::query(
                    "INSERT INTO app_meta (key, value)
                     VALUES ('last_sync_at', strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
                     ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                )
                .execute(&state.db)
                .await;
            }
            Err(error) => {
                tracing::warn!(%error, ?delay, "sync attempt failed");
                if error.starts_with("permanent:") {
                    tracing::error!(branch_id = %state.branch_id, %error, "sync disabled until agent credentials or branch registration are repaired");
                    return;
                }
                tokio::time::sleep(delay + Duration::from_millis(rand_jitter())).await;
                delay = (delay * 2).min(Duration::from_secs(60));
                continue;
            }
        }
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
}

fn rand_jitter() -> u64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .subsec_millis() as u64
        % 1000
}

async fn sync_pending(state: &AppState) -> Result<usize, String> {
    let bus = sync_bus::SyncBus::new(state.db.clone());
    let rows = bus
        .query(sync_bus::SyncQuery::PendingOperations { limit: 50 })
        .await?;
    let mut confirmed = 0;
    for row in rows {
        let operation_id = row.operation_id;
        let id = Uuid::parse_str(&operation_id).map_err(|e| e.to_string())?;
        let op = Operation {
            operation_id: id,
            branch_id: state.branch_id.clone(),
            sequence: row.sequence,
            operation_type: row.operation_type,
            payload: serde_json::from_str(&row.payload).map_err(|e| e.to_string())?,
        };
        bus.command(sync_bus::SyncCommand::MarkSent {
            operation_id: operation_id.clone(),
        })
        .await?;
        let response = state
            .client
            .post(format!("{}/api/v1/sync/operations", state.central_url))
            .header("x-fieldwork-agent-token", &state.central_agent_token)
            .json(&op)
            .send()
            .await
            .map_err(|error| error.to_string());
        let response = match response {
            Ok(response) => response,
            Err(error) => {
                record_sync_failure(state, &operation_id, &error, false).await?;
                return Err(error);
            }
        };
        if !response.status().is_success() {
            let status = response.status();
            let body = response.text().await.unwrap_or_default();
            let sequence_conflict =
                status == StatusCode::CONFLICT && body.contains("Sequence already used");
            let message = if body.is_empty() {
                format!("central returned {status}")
            } else {
                format!("central returned {status}: {body}")
            };
            record_sync_failure(
                state,
                &operation_id,
                &message,
                status.is_client_error()
                    && !sequence_conflict
                    && !matches!(
                        status,
                        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN | StatusCode::GONE
                    ),
            )
            .await?;
            if sequence_conflict {
                rebase_pending_sequences(state).await?;
                tracing::warn!(
                    branch_id = %state.branch_id,
                    operation_id = %operation_id,
                    "central sequence collision; pending operations were re-sequenced"
                );
                return Ok(confirmed);
            }
            if matches!(
                status,
                StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN | StatusCode::GONE
            ) {
                return Err(format!("permanent: {message}"));
            }
            return Err(message);
        }
        let receipt: Receipt = match response.json().await {
            Ok(receipt) => receipt,
            Err(error) => {
                let message = format!("invalid central receipt: {error}");
                record_sync_failure(state, &operation_id, &message, false).await?;
                return Err(message);
            }
        };
        if receipt.operation_id != id {
            let message = "central receipt id mismatch".to_owned();
            record_sync_failure(state, &operation_id, &message, false).await?;
            return Err(message);
        }
        let accepted = receipt.outcome == "accepted"
            || (receipt.outcome == "duplicate" && receipt.detail.starts_with("applied"));
        let rejected = receipt.outcome == "rejected"
            || (receipt.outcome == "duplicate" && receipt.detail != "applied");
        if accepted {
            bus.command(sync_bus::SyncCommand::ConfirmOperation {
                operation_id: operation_id.clone(),
            })
            .await?;
            confirmed += 1;
        } else if rejected {
            let reason = if receipt.detail.is_empty() {
                "The central service rejected this operation".to_owned()
            } else {
                receipt.detail
            };
            bus.command(sync_bus::SyncCommand::RecordFailure {
                operation_id,
                message: reason,
                rejected: true,
            })
            .await?;
        } else {
            let message = format!("unknown central receipt outcome: {}", receipt.outcome);
            record_sync_failure(state, &operation_id, &message, false).await?;
            return Err(message);
        }
    }
    Ok(confirmed)
}

async fn rebase_pending_sequences(state: &AppState) -> Result<(), String> {
    let response = state
        .client
        .get(format!("{}/api/v1/sync/sequence", state.central_url))
        .header("x-fieldwork-agent-token", &state.central_agent_token)
        .send()
        .await
        .map_err(|error| format!("could not read central sequence: {error}"))?;
    if !response.status().is_success() {
        return Err(format!(
            "central sequence lookup returned {}",
            response.status()
        ));
    }
    let sequence_response: serde_json::Value = response
        .json()
        .await
        .map_err(|error| format!("invalid central sequence response: {error}"))?;
    let central_next = sequence_response
        .get("next_sequence")
        .and_then(serde_json::Value::as_i64)
        .filter(|sequence| *sequence > 0)
        .ok_or_else(|| "central sequence response has no valid next_sequence".to_owned())?;

    sync_bus::SyncBus::new(state.db.clone())
        .command(sync_bus::SyncCommand::RebasePending {
            central_next_sequence: central_next,
        })
        .await
}

async fn record_sync_failure(
    state: &AppState,
    operation_id: &str,
    message: &str,
    rejected: bool,
) -> Result<(), String> {
    sync_bus::SyncBus::new(state.db.clone())
        .command(sync_bus::SyncCommand::RecordFailure {
            operation_id: operation_id.to_owned(),
            message: message.to_owned(),
            rejected,
        })
        .await
}

#[cfg(test)]
async fn insert_branch_notification(
    connection: &mut SqliteConnection,
    event_key: &str,
    event_type: &str,
    work_order_id: Option<&str>,
    detail: Option<&str>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT OR IGNORE INTO notifications (user_id, event_key, event_type, work_order_id, detail)
         SELECT id, ?, ?, ?, ? FROM users",
    )
    .bind(event_key)
    .bind(event_type)
    .bind(work_order_id)
    .bind(detail)
    .execute(connection)
    .await?;
    Ok(())
}

fn internal(error: sqlx::Error) -> (StatusCode, String) {
    tracing::error!(%error, "local database operation failed");
    (StatusCode::INTERNAL_SERVER_ERROR, "internal error".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sync_insight_anonymization_bands_counts_and_classifies_only_categories() {
        assert_eq!(CountBand::from_count(0), CountBand::None);
        assert_eq!(CountBand::from_count(4), CountBand::Few);
        assert_eq!(CountBand::from_count(5), CountBand::Several);
        assert_eq!(CountBand::from_count(20), CountBand::Many);
        assert_eq!(
            classify_sync_failure("sequence conflict for branch-1"),
            SyncFailureCategory::SequenceConflict
        );
        assert_eq!(
            classify_sync_failure("unauthorized credential for user@example.test"),
            SyncFailureCategory::Authorization
        );

        let safe_payload = serde_json::to_string(&SyncInsightInput {
            pending: CountBand::Few,
            sending: CountBand::None,
            confirmed: CountBand::Many,
            rejected: CountBand::Few,
            sequence_conflicts: CountBand::Few,
            authorization_errors: CountBand::None,
            unsupported_operations: CountBand::None,
            other_errors: CountBand::None,
        })
        .expect("serialize anonymized summary");
        assert!(!safe_payload.contains("user@example.test"));
        assert!(!safe_payload.contains("branch-1"));
        assert!(!safe_payload.contains("description"));
    }

    fn test_state(db: SqlitePool, branch_id: &str) -> AppState {
        AppState {
            db,
            branch_id: branch_id.into(),
            central_url: "http://127.0.0.1:1".into(),
            central_agent_token: "test-agent-token".into(),
            client: reqwest::Client::new(),
            offline_session_ttl_seconds: 28_800,
            secure_session_cookie: false,
        }
    }

    #[tokio::test]
    async fn login_creates_http_only_cookie_and_logout_revokes_it() {
        let directory = tempfile::tempdir().expect("temporary directory");
        let path = directory
            .path()
            .join("branch.db")
            .to_string_lossy()
            .to_string();
        let db = open_database(&path).await.expect("open database");
        seed_demo_user(&db, "operator@example.test", "correct-horse")
            .await
            .expect("seed test account");
        let mut state = test_state(db, "branch-1");
        state.offline_session_ttl_seconds = 900;
        state.secure_session_cookie = true;

        let (headers, Json(session)) = login(
            State(state.clone()),
            Json(LoginInput {
                login: "operator@example.test".into(),
                password: "correct-horse".into(),
            }),
        )
        .await
        .expect("successful login");
        assert_eq!(session.user.branch_id, "branch-1");
        assert!(headers[0].1.contains("HttpOnly"));
        assert!(headers[0].1.contains("Max-Age=900"));
        assert!(headers[0].1.contains("Secure"));
        let cookie = headers[0].1.split(';').next().expect("cookie pair");
        let mut request_headers = HeaderMap::new();
        request_headers.insert(
            axum::http::header::COOKIE,
            cookie.parse().expect("valid cookie"),
        );
        assert!(
            me(State(state.clone()), request_headers.clone())
                .await
                .is_ok()
        );
        let Json(profile) = update_avatar(
            State(state.clone()),
            request_headers.clone(),
            Json(SaveAvatar {
                avatar: Some("data:image/png;base64,aGVsbG8=".into()),
            }),
        )
        .await
        .expect("save avatar");
        assert_eq!(
            profile.user.avatar.as_deref(),
            Some("data:image/png;base64,aGVsbG8=")
        );
        let Json(preferences) = update_preferences(
            State(state.clone()),
            request_headers.clone(),
            Json(SavePreferences {
                theme: "dark".into(),
                font: "manrope".into(),
                density: "compact".into(),
                items: vec!["home".into(), "documents".into()],
            }),
        )
        .await
        .expect("save preferences");
        assert_eq!(preferences.user.preferences.theme, "dark");
        assert_eq!(preferences.user.preferences.density, "compact");
        assert_eq!(
            preferences.user.preferences.items,
            vec!["home".to_string(), "documents".to_string()]
        );

        let (status, _) = logout(State(state.clone()), request_headers.clone()).await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        assert_eq!(
            me(State(state), request_headers)
                .await
                .expect_err("revoked session")
                .0,
            StatusCode::UNAUTHORIZED
        );
    }

    #[tokio::test]
    async fn password_cache_refresh_revokes_existing_local_sessions() {
        let directory = tempfile::tempdir().expect("temporary directory");
        let path = directory
            .path()
            .join("branch.db")
            .to_string_lossy()
            .to_string();
        let db = open_database(&path).await.expect("open database");
        seed_demo_user(&db, "cache-user@example.test", "correct-horse")
            .await
            .expect("seed account");
        let user_id: i64 = sqlx::query_scalar("SELECT id FROM users WHERE email = ?")
            .bind("cache-user@example.test")
            .fetch_one(&db)
            .await
            .expect("read account");
        sqlx::query(
            "INSERT INTO sessions (token_hash, user_id, expires_at)
             VALUES ('session-one', ?, unixepoch() + 60)",
        )
        .bind(user_id)
        .execute(&db)
        .await
        .expect("insert session");

        revoke_sessions_if_password_changed(&db, user_id, "old-hash", "new-hash")
            .await
            .expect("revoke old session");
        let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM sessions WHERE user_id = ?")
            .bind(user_id)
            .fetch_one(&db)
            .await
            .expect("count sessions");
        assert_eq!(count, 0);

        sqlx::query(
            "INSERT INTO sessions (token_hash, user_id, expires_at)
             VALUES ('session-two', ?, unixepoch() + 60)",
        )
        .bind(user_id)
        .execute(&db)
        .await
        .expect("insert second session");
        revoke_sessions_if_password_changed(&db, user_id, "same-hash", "same-hash")
            .await
            .expect("keep session for unchanged password");
        let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM sessions WHERE user_id = ?")
            .bind(user_id)
            .fetch_one(&db)
            .await
            .expect("count retained session");
        assert_eq!(count, 1);
    }

    #[tokio::test]
    async fn branch_admin_can_manage_users_roles_and_permissions() {
        let directory = tempfile::tempdir().expect("temporary directory");
        let path = directory
            .path()
            .join("branch.db")
            .to_string_lossy()
            .to_string();
        let db = open_database(&path).await.expect("open database");
        seed_demo_user(&db, "admin@example.test", "correct-horse")
            .await
            .expect("seed admin");
        let state = test_state(db, "branch-1");
        let (cookie_headers, _) = login(
            State(state.clone()),
            Json(LoginInput {
                login: "admin@example.test".into(),
                password: "correct-horse".into(),
            }),
        )
        .await
        .expect("admin login");
        let mut headers = HeaderMap::new();
        headers.insert(
            axum::http::header::COOKIE,
            cookie_headers[0]
                .1
                .split(';')
                .next()
                .expect("cookie pair")
                .parse()
                .expect("valid cookie"),
        );

        let (_, Json(role)) = create_admin_role(
            State(state.clone()),
            headers.clone(),
            Json(SaveRole {
                name: "dispatcher".into(),
                permissions: vec!["work_orders:read".into()],
            }),
        )
        .await
        .expect("create role");
        assert_eq!(role.permissions, vec!["work_orders:read"]);

        let create_user_error = create_admin_user(
            State(state.clone()),
            headers.clone(),
            Json(CreateAdminUser {
                email: "dispatcher@example.test".into(),
                name: "Dispatcher".into(),
                password: "long-password-123".into(),
                roles: vec!["dispatcher".into()],
            }),
        )
        .await
        .expect_err("global identity creation requires central");
        assert_eq!(create_user_error.0, StatusCode::BAD_GATEWAY);

        let (_, Json(permission)) = create_admin_permission(
            State(state.clone()),
            headers.clone(),
            Json(SavePermission {
                name: "reports:read".into(),
                description: Some("Read reports".into()),
            }),
        )
        .await
        .expect("create permission");
        assert_eq!(permission.name, "reports:read");

        assert_eq!(
            delete_admin_role(State(state.clone()), headers.clone(), Path(role.id))
                .await
                .expect("delete created role"),
            StatusCode::NO_CONTENT
        );
        assert_eq!(
            delete_admin_permission(State(state), headers, Path(permission.id))
                .await
                .expect("delete created permission"),
            StatusCode::NO_CONTENT
        );
    }

    #[tokio::test]
    async fn non_admin_cannot_access_access_control_even_with_read_permission() {
        let directory = tempfile::tempdir().expect("temporary directory");
        let path = directory
            .path()
            .join("branch.db")
            .to_string_lossy()
            .to_string();
        let db = open_database(&path).await.expect("open database");
        let role_id: i64 =
            sqlx::query_scalar("SELECT id FROM roles WHERE name = 'branch_operator'")
                .fetch_one(&db)
                .await
                .expect("operator role");
        let permission_id: i64 =
            sqlx::query_scalar("SELECT id FROM permissions WHERE name = 'users:read'")
                .fetch_one(&db)
                .await
                .expect("users read permission");
        sqlx::query("INSERT INTO role_permissions(role_id, permission_id) VALUES (?, ?)")
            .bind(role_id)
            .bind(permission_id)
            .execute(&db)
            .await
            .expect("grant read permission");
        let headers = test_session_headers(&db, "branch-1").await;
        let state = test_state(db, "branch-1");
        let error = list_admin_users(State(state.clone()), headers.clone())
            .await
            .expect_err("branch operator must not access the admin API");
        assert_eq!(error.0, StatusCode::FORBIDDEN);
        let identity_error = proxy_global_identities(State(state), headers)
            .await
            .expect_err("branch operator must not administer global identities");
        assert_eq!(identity_error.0, StatusCode::FORBIDDEN);
    }

    #[tokio::test]
    async fn branch_session_cookie_cannot_authenticate_to_another_branch() {
        let directory = tempfile::tempdir().expect("temporary directory");
        let path = directory
            .path()
            .join("branch.db")
            .to_string_lossy()
            .to_string();
        let db = open_database(&path).await.expect("open database");
        let headers = test_session_headers(&db, "branch-1").await;
        let wrong_branch = test_state(db, "branch-2");

        let result = authenticated_user(&wrong_branch, &headers).await;
        assert_eq!(
            result.expect_err("branch-scoped cookie").0,
            StatusCode::UNAUTHORIZED
        );
    }

    #[tokio::test]
    async fn local_work_order_and_outbox_survive_agent_restart() {
        let directory = tempfile::tempdir().expect("temporary directory");
        let path = directory
            .path()
            .join("branch.db")
            .to_string_lossy()
            .to_string();
        let db = open_database(&path).await.expect("open database");
        let headers = test_session_headers(&db, "branch-test").await;
        let state = test_state(db.clone(), "branch-test");

        let (status, Json(created)) = create_work_order(
            State(state),
            headers,
            Json(CreateWorkOrder {
                description: "Offline repair".into(),
            }),
        )
        .await
        .expect("local creation");
        assert_eq!(status, StatusCode::CREATED);
        assert_eq!(created.sync_status, "pending");
        db.close().await;

        let restarted = open_database(&path).await.expect("reopen database");
        let pending: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM outbox WHERE status = 'pending'")
                .fetch_one(&restarted)
                .await
                .expect("count outbox");
        let stored: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM work_orders WHERE id = ?")
            .bind(created.id.to_string())
            .fetch_one(&restarted)
            .await
            .expect("find local work order");
        assert_eq!(pending, 1);
        assert_eq!(stored, 1);
    }

    #[tokio::test]
    async fn rejected_work_order_can_be_retried_and_lists_are_bounded() {
        let directory = tempfile::tempdir().expect("temporary directory");
        let path = directory
            .path()
            .join("branch.db")
            .to_string_lossy()
            .to_string();
        let db = open_database(&path).await.expect("open database");
        seed_demo_user(&db, "admin@example.test", "correct-horse")
            .await
            .expect("seed account");
        let state = test_state(db, "branch-1");
        let (cookie_headers, _) = login(
            State(state.clone()),
            Json(LoginInput {
                login: "admin@example.test".into(),
                password: "correct-horse".into(),
            }),
        )
        .await
        .expect("login");
        let cookie = cookie_headers[0].1.split(';').next().expect("cookie pair");
        let mut headers = HeaderMap::new();
        headers.insert(axum::http::header::COOKIE, cookie.parse().expect("cookie"));

        let (status, Json(order)) = create_work_order(
            State(state.clone()),
            headers.clone(),
            Json(CreateWorkOrder {
                description: "Repair pump".into(),
            }),
        )
        .await
        .expect("create order");
        assert_eq!(status, StatusCode::CREATED);
        sqlx::query("UPDATE work_orders SET sync_status = 'rejected', sync_error = 'unsupported' WHERE id = ?")
            .bind(order.id.to_string())
            .execute(&state.db)
            .await
            .expect("mark rejected");
        sqlx::query("UPDATE outbox SET status = 'rejected', last_error = 'unsupported'")
            .execute(&state.db)
            .await
            .expect("mark outbox rejected");

        let Json(retried) = retry_work_order(
            State(state.clone()),
            headers.clone(),
            Path(order.id),
            Json(RetryWorkOrderInput {
                reason: "Reviewed the rejection and corrected the upstream issue".into(),
            }),
        )
        .await
        .expect("retry rejected order");
        assert_eq!(retried.sync_status, "pending");
        assert_eq!(retried.sync_error, None);
        let statuses: Vec<String> =
            sqlx::query_scalar("SELECT status FROM outbox ORDER BY sequence")
                .fetch_all(&state.db)
                .await
                .expect("read outbox states");
        assert_eq!(statuses, vec!["superseded", "pending"]);
        let decisions = sqlx::query_as::<_, (String, String, String)>(
            "SELECT actor_email, reason, previous_operation_id FROM sync_decisions",
        )
        .fetch_all(&state.db)
        .await
        .expect("read resolution audit");
        assert_eq!(decisions.len(), 1);
        assert_eq!(decisions[0].0, "admin@example.test");
        assert_eq!(
            decisions[0].1,
            "Reviewed the rejection and corrected the upstream issue"
        );
        assert!(!decisions[0].2.is_empty());
        let Json(history) =
            work_order_sync_history(State(state.clone()), headers.clone(), Path(order.id))
                .await
                .expect("list resolution history");
        assert_eq!(history.len(), 1);
        assert_eq!(history[0].actor_email, "admin@example.test");
        assert_eq!(history[0].reason, decisions[0].1);

        let Json(page) = list_work_orders(
            State(state),
            headers,
            Query(WorkOrderPage {
                limit: Some(0),
                offset: Some(-1),
            }),
        )
        .await
        .expect("bounded page");
        assert_eq!(page.len(), 1);
        assert_eq!(page[0].sync_status, "pending");
    }

    #[tokio::test]
    async fn demo_notification_is_idempotent_and_can_be_read() {
        let directory = tempfile::tempdir().expect("temporary directory");
        let path = directory
            .path()
            .join("branch.db")
            .to_string_lossy()
            .to_string();
        let db = open_database(&path).await.expect("open database");
        seed_demo_user(&db, "admin@example.test", "correct-horse")
            .await
            .expect("seed account");
        seed_demo_notification(&db, "admin@example.test")
            .await
            .expect("seed demo notification");
        seed_demo_notification(&db, "admin@example.test")
            .await
            .expect("seed demo notification again");
        let state = test_state(db, "branch-1");
        let (cookie_headers, _) = login(
            State(state.clone()),
            Json(LoginInput {
                login: "admin@example.test".into(),
                password: "correct-horse".into(),
            }),
        )
        .await
        .expect("login");
        let cookie = cookie_headers[0].1.split(';').next().expect("cookie pair");
        let mut headers = HeaderMap::new();
        headers.insert(axum::http::header::COOKIE, cookie.parse().expect("cookie"));

        let Json(list) = list_notifications(
            State(state.clone()),
            headers.clone(),
            Query(NotificationPage { limit: None }),
        )
        .await
        .expect("list notification");
        assert_eq!(list.unread_count, 1);
        assert_eq!(list.items.len(), 1);
        assert_eq!(list.items[0].event_type, "demo.sample");

        assert_eq!(
            mark_notification_read(
                State(state.clone()),
                headers.clone(),
                Path(list.items[0].id),
            )
            .await
            .expect("mark notification read"),
            StatusCode::NO_CONTENT
        );
        let Json(list) = list_notifications(
            State(state),
            headers,
            Query(NotificationPage { limit: None }),
        )
        .await
        .expect("list read notification");
        assert_eq!(list.unread_count, 0);
        assert!(list.items[0].read_at.is_some());
    }

    #[tokio::test]
    async fn branch_notification_event_is_deduplicated_for_each_user() {
        let directory = tempfile::tempdir().expect("temporary directory");
        let path = directory
            .path()
            .join("branch.db")
            .to_string_lossy()
            .to_string();
        let db = open_database(&path).await.expect("open database");
        seed_demo_user(&db, "first@example.test", "correct-horse")
            .await
            .expect("seed first account");
        seed_demo_user(&db, "second@example.test", "correct-horse")
            .await
            .expect("seed second account");

        let mut tx = db.begin().await.expect("begin notification transaction");
        insert_branch_notification(
            &mut tx,
            "sync-rejected:operation-1",
            "work_order.sync_rejected",
            Some("work-order-1"),
            Some("sequence conflict"),
        )
        .await
        .expect("insert notification event");
        insert_branch_notification(
            &mut tx,
            "sync-rejected:operation-1",
            "work_order.sync_rejected",
            Some("work-order-1"),
            Some("sequence conflict"),
        )
        .await
        .expect("deduplicate notification event");
        tx.commit().await.expect("commit notifications");

        let count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM notifications WHERE event_key = 'sync-rejected:operation-1'",
        )
        .fetch_one(&db)
        .await
        .expect("count notifications");
        assert_eq!(count, 2);
    }

    #[tokio::test]
    async fn invalid_description_is_rejected_without_writing_outbox() {
        let directory = tempfile::tempdir().expect("temporary directory");
        let path = directory
            .path()
            .join("branch.db")
            .to_string_lossy()
            .to_string();
        let db = open_database(&path).await.expect("open database");
        let headers = test_session_headers(&db, "branch-test").await;
        let state = test_state(db.clone(), "branch-test");

        let error = create_work_order(
            State(state),
            headers,
            Json(CreateWorkOrder {
                description: " ".into(),
            }),
        )
        .await
        .expect_err("blank description rejected");
        assert_eq!(error.0, StatusCode::UNPROCESSABLE_ENTITY);
        let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM outbox")
            .fetch_one(&db)
            .await
            .expect("count outbox");
        assert_eq!(count, 0);
    }

    async fn test_session_headers(db: &SqlitePool, branch_id: &str) -> HeaderMap {
        sqlx::query("INSERT INTO users (email, name, password_hash) VALUES ('operator@example.test', 'Operator', 'not-used')")
            .execute(db)
            .await
            .expect("insert test user");
        let user_id: i64 =
            sqlx::query_scalar("SELECT id FROM users WHERE email = 'operator@example.test'")
                .fetch_one(db)
                .await
                .expect("read test user");
        let role_id: i64 =
            sqlx::query_scalar("SELECT id FROM roles WHERE name = 'branch_operator'")
                .fetch_one(db)
                .await
                .expect("read operator role");
        sqlx::query("INSERT INTO user_roles(user_id, role_id) VALUES (?, ?)")
            .bind(user_id)
            .bind(role_id)
            .execute(db)
            .await
            .expect("assign operator role");
        let token = "test-session-token";
        sqlx::query("INSERT INTO sessions (token_hash, user_id, expires_at) VALUES (?, ?, unixepoch() + 60)")
            .bind(token_digest(token))
            .bind(user_id)
            .execute(db)
            .await
            .expect("insert test session");
        let mut headers = HeaderMap::new();
        headers.insert(
            axum::http::header::COOKIE,
            format!("{}={token}", session_cookie_name(branch_id))
                .parse()
                .expect("valid cookie header"),
        );
        headers
    }
}
