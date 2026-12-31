use ai::{AiError, AiGateway, SyncInsightInput};
use argon2::{Argon2, PasswordHash, PasswordHasher, PasswordVerifier, password_hash::SaltString};
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, State},
    http::{HeaderMap, StatusCode},
    routing::{get, post},
};
use rand_core::OsRng;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::{PgPool, postgres::PgPoolOptions};
use std::collections::HashMap;
use tower_http::trace::TraceLayer;
use uuid::Uuid;
mod ai;
mod inbox_bus;
use inbox_bus::{InboxBus, InboxCommand, InboxQuery, Operation, Receipt};

#[derive(Clone)]
struct AppState {
    db: PgPool,
    superadmin_token_hash: [u8; 32],
    agent_tokens: HashMap<String, Vec<u8>>,
    ai_gateway: AiGateway,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
struct Branch {
    id: String,
    name: String,
    city: String,
    code: String,
    enabled: bool,
    provisioned: bool,
    sort_order: i32,
}

#[derive(Debug, Deserialize)]
struct UpdateBranch {
    id: String,
    name: String,
    city: String,
    code: String,
    enabled: bool,
    sort_order: i32,
}

#[derive(Debug, Deserialize)]
struct RegisterBranch {
    id: String,
    name: String,
    city: String,
    code: String,
}

#[derive(Debug, Deserialize)]
struct IdentityLoginInput {
    email: String,
    password: String,
}

#[derive(Debug, Serialize)]
struct IdentityLoginResponse {
    email: String,
    name: String,
    branches: Vec<Branch>,
}

#[derive(Debug, Deserialize)]
struct IdentityUserInput {
    email: String,
    name: String,
    password: String,
    roles: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct IdentityBootstrapInput {
    email: String,
    name: String,
    password_hash: String,
    roles: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct IdentityUserUpdate {
    current_email: String,
    email: String,
    name: String,
    password: Option<String>,
    roles: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct IdentityUserDelete {
    email: String,
}

#[derive(Debug, Serialize)]
struct IdentityCacheUser {
    id: i64,
    email: String,
    name: String,
    password_hash: String,
    roles: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct AgentRuntimeStatusInput {
    pending_count: i64,
    rejected_count: i64,
    last_sync_at: Option<String>,
    identity_cache_synced_at: Option<String>,
    roles: Vec<String>,
}

#[derive(Debug, Serialize)]
struct BranchRuntimeStatus {
    id: String,
    name: String,
    city: String,
    code: String,
    enabled: bool,
    provisioned: bool,
    online: bool,
    last_seen_at: Option<String>,
    last_sync_at: Option<String>,
    identity_cache_synced_at: Option<String>,
    pending_count: i64,
    rejected_count: i64,
    roles: Vec<String>,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
struct IdentityMembershipInput {
    branch_id: String,
    roles: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct IdentityAdminCreate {
    email: String,
    name: String,
    password: String,
    memberships: Vec<IdentityMembershipInput>,
}

#[derive(Debug, Deserialize)]
struct IdentityAdminUpdate {
    id: i64,
    email: String,
    name: String,
    password: Option<String>,
    memberships: Vec<IdentityMembershipInput>,
}

#[derive(Debug, Deserialize)]
struct IdentityAdminDelete {
    id: i64,
}

#[derive(Debug, Serialize)]
struct IdentityAdminRecord {
    id: i64,
    email: String,
    name: String,
    memberships: Vec<IdentityMembershipInput>,
    created_at: String,
    has_other_memberships: bool,
}

#[derive(Debug, Serialize)]
struct IdentityAuditEvent {
    id: String,
    event_type: String,
    actor_email: Option<String>,
    actor_branch_id: Option<String>,
    target_email: Option<String>,
    detail: serde_json::Value,
    created_at: String,
}

#[derive(Debug, Deserialize)]
struct AgentSecurityEvent {
    event_id: String,
    event_type: String,
    actor_email: Option<String>,
    detail: serde_json::Value,
    occurred_at: String,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt()
        .with_env_filter(
            std::env::var("RUST_LOG").unwrap_or_else(|_| "central=info,tower_http=info".into()),
        )
        .init();
    let url = std::env::var("DATABASE_URL")?;
    let db = PgPoolOptions::new()
        .max_connections(10)
        .connect(&url)
        .await?;
    sqlx::migrate!("./migrations").run(&db).await?;
    let production =
        std::env::var("FIELDWORK_ENV").unwrap_or_else(|_| "production".into()) == "production";
    let superadmin_token = match std::env::var("CENTRAL_SUPERADMIN_TOKEN") {
        Ok(token) => token,
        Err(_) if !production => "fieldwork-local-central-superadmin".into(),
        Err(_) => return Err("CENTRAL_SUPERADMIN_TOKEN must be configured in production".into()),
    };
    if production && superadmin_token.len() < 32 {
        return Err("CENTRAL_SUPERADMIN_TOKEN must be at least 32 characters in production".into());
    }
    let state = AppState {
        db,
        superadmin_token_hash: Sha256::digest(superadmin_token.as_bytes()).into(),
        agent_tokens: parse_agent_tokens(
            &std::env::var("FIELDWORK_AGENT_TOKENS").unwrap_or_else(|_| {
                "branch-1=fieldwork-local-agent-1,branch-2=fieldwork-local-agent-2,branch-3=fieldwork-local-agent-3".into()
            }),
        )
        .map_err(std::io::Error::other)?,
        ai_gateway: AiGateway::from_env()?,
    };
    let app = Router::new()
        .route("/health", get(|| async { "ok" }))
        .route("/api/v1/branches", get(list_enabled_branches))
        .route("/api/v1/auth/login", post(identity_login))
        .route("/api/v1/branches/status", get(list_branch_runtime_status))
        .route("/api/v1/agent/status", post(update_agent_runtime_status))
        .route(
            "/api/v1/ai/sync-insight",
            post(generate_sync_insight).layer(DefaultBodyLimit::max(1024)),
        )
        .route(
            "/api/v1/agent/audit-events",
            post(receive_agent_security_events),
        )
        .route(
            "/api/v1/admin/identities",
            get(list_global_identities)
                .post(create_global_identity)
                .put(update_global_identity)
                .delete(delete_global_identity),
        )
        .route(
            "/api/v1/admin/audit-events",
            get(list_identity_audit_events),
        )
        .route(
            "/api/v1/agent/identity-users",
            get(list_identity_cache)
                .post(upsert_identity_user)
                .put(update_identity_user)
                .delete(delete_identity_user),
        )
        .route(
            "/api/v1/agent/identity-users/bootstrap",
            post(bootstrap_identity_user),
        )
        .route(
            "/api/v1/admin/branches",
            get(list_all_branches).put(update_branches),
        )
        .route(
            "/api/v1/admin/branches/:id",
            axum::routing::delete(delete_branch),
        )
        .route("/api/v1/branches/register", post(register_branch))
        .route("/api/v1/sync/operations", post(receive_operation))
        .route("/api/v1/sync/sequence", get(next_operation_sequence))
        .route("/api/v1/work-orders", get(list_work_orders))
        .route("/api/v1/inventory", get(list_branch_inventory))
        .route(
            "/api/v1/admin/inventory/items",
            get(list_inventory_items).post(create_inventory_item),
        )
        .route(
            "/api/v1/admin/inventory/items/:id",
            axum::routing::put(update_inventory_item).delete(delete_inventory_item),
        )
        .route(
            "/api/v1/admin/inventory/quotas",
            axum::routing::put(set_branch_inventory_quota),
        )
        .layer(TraceLayer::new_for_http())
        .with_state(state);
    let listener = tokio::net::TcpListener::bind("0.0.0.0:8000").await?;
    tracing::info!("central listening on 0.0.0.0:8000");
    axum::serve(listener, app).await?;
    Ok(())
}

async fn list_enabled_branches(
    State(state): State<AppState>,
) -> Result<Json<Vec<Branch>>, (StatusCode, String)> {
    let branches = sqlx::query_as::<_, Branch>(
        "SELECT id, name, city, code, enabled, provisioned, sort_order FROM branches WHERE enabled = TRUE AND provisioned = TRUE ORDER BY sort_order, id",
    )
    .fetch_all(&state.db)
    .await
    .map_err(internal)?;
    Ok(Json(branches))
}

async fn list_branch_runtime_status(
    State(state): State<AppState>,
) -> Result<Json<Vec<BranchRuntimeStatus>>, (StatusCode, String)> {
    let rows = sqlx::query_as::<_, (String, String, String, String, bool, bool, Option<String>, Option<String>, Option<String>, i64, i64, serde_json::Value, bool)>(
        "SELECT b.id, b.name, b.city, b.code, b.enabled, b.provisioned,
                to_char(s.last_seen_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"'),
                to_char(s.last_sync_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"'),
                to_char(s.identity_cache_synced_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"'),
                COALESCE(s.pending_count, 0), COALESCE(s.rejected_count, 0),
                COALESCE(s.roles, '[]'::jsonb),
                COALESCE(s.last_seen_at > now() - interval '60 seconds', FALSE)
         FROM branches b
         LEFT JOIN branch_runtime_status s ON s.branch_id = b.id
         ORDER BY b.sort_order, b.id",
    )
    .fetch_all(&state.db)
    .await
    .map_err(internal)?;
    Ok(Json(
        rows.into_iter()
            .map(
                |(
                    id,
                    name,
                    city,
                    code,
                    enabled,
                    provisioned,
                    last_seen_at,
                    last_sync_at,
                    identity_cache_synced_at,
                    pending_count,
                    rejected_count,
                    roles,
                    online,
                )| {
                    BranchRuntimeStatus {
                        id,
                        name,
                        city,
                        code,
                        enabled,
                        provisioned,
                        online,
                        last_seen_at,
                        last_sync_at,
                        identity_cache_synced_at,
                        pending_count,
                        rejected_count,
                        roles: serde_json::from_value(roles).unwrap_or_default(),
                    }
                },
            )
            .collect(),
    ))
}

async fn update_agent_runtime_status(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(input): Json<AgentRuntimeStatusInput>,
) -> Result<StatusCode, (StatusCode, String)> {
    let branch_id = require_agent_token(&state, &headers)?;
    if input.pending_count < 0 || input.rejected_count < 0 {
        return Err((
            StatusCode::UNPROCESSABLE_ENTITY,
            "Runtime counts must not be negative".into(),
        ));
    }
    sqlx::query(
        "INSERT INTO branch_runtime_status
            (branch_id, last_seen_at, last_sync_at, identity_cache_synced_at,
             pending_count, rejected_count, roles)
         VALUES ($1, now(), $2::timestamptz, $3::timestamptz, $4, $5, $6)
         ON CONFLICT (branch_id) DO UPDATE SET
            last_seen_at = now(), last_sync_at = EXCLUDED.last_sync_at,
            identity_cache_synced_at = EXCLUDED.identity_cache_synced_at,
            pending_count = EXCLUDED.pending_count, rejected_count = EXCLUDED.rejected_count,
            roles = EXCLUDED.roles",
    )
    .bind(&branch_id)
    .bind(input.last_sync_at)
    .bind(input.identity_cache_synced_at)
    .bind(input.pending_count)
    .bind(input.rejected_count)
    .bind(serde_json::json!(input.roles))
    .execute(&state.db)
    .await
    .map_err(internal)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn receive_agent_security_events(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(events): Json<Vec<AgentSecurityEvent>>,
) -> Result<StatusCode, (StatusCode, String)> {
    let branch_id = require_agent_token(&state, &headers)?;
    if events.len() > 100 {
        return Err((
            StatusCode::PAYLOAD_TOO_LARGE,
            "At most 100 audit events may be sent at once".into(),
        ));
    }
    for event in events {
        if event.event_id.is_empty() || event.event_type.len() > 100 {
            return Err((
                StatusCode::UNPROCESSABLE_ENTITY,
                "Invalid audit event".into(),
            ));
        }
        sqlx::query(
            "INSERT INTO branch_security_events
                (event_id, branch_id, event_type, actor_email, detail, occurred_at)
             VALUES ($1, $2, $3, $4, $5, $6::timestamptz)
             ON CONFLICT (branch_id, event_id) DO NOTHING",
        )
        .bind(event.event_id)
        .bind(&branch_id)
        .bind(event.event_type)
        .bind(event.actor_email)
        .bind(event.detail)
        .bind(event.occurred_at)
        .execute(&state.db)
        .await
        .map_err(internal)?;
    }
    Ok(StatusCode::NO_CONTENT)
}

async fn generate_sync_insight(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(input): Json<SyncInsightInput>,
) -> Result<Json<ai::SyncInsight>, (StatusCode, String)> {
    let branch_id = require_agent_token(&state, &headers)?;
    match state.ai_gateway.sync_insight(&branch_id, &input).await {
        Ok(insight) => Ok(Json(insight)),
        Err(AiError::RateLimited) => Err((
            StatusCode::TOO_MANY_REQUESTS,
            "AI assistance is rate-limited; try again shortly".into(),
        )),
        Err(AiError::Unavailable) => Err((
            StatusCode::SERVICE_UNAVAILABLE,
            "AI assistance is temporarily unavailable".into(),
        )),
    }
}

async fn list_global_identities(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Vec<IdentityAdminRecord>>, (StatusCode, String)> {
    let branch_scope = require_admin_scope(&state, &headers)?;
    let rows = sqlx::query_as::<
        _,
        (
            i64,
            String,
            String,
            String,
            Option<String>,
            Option<serde_json::Value>,
            bool,
        ),
    >(
        "SELECT u.id, u.email, u.name,
                to_char(u.created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"'),
                 m.branch_id, m.roles,
                 ($1::text IS NOT NULL AND EXISTS(
                    SELECT 1 FROM identity_memberships other
                    WHERE other.user_id=u.id AND other.branch_id<>$1))
         FROM identity_users u
         JOIN identity_memberships m ON m.user_id = u.id
              AND ($1::text IS NULL OR m.branch_id=$1)
         ORDER BY u.email, m.branch_id",
    )
    .bind(branch_scope)
    .fetch_all(&state.db)
    .await
    .map_err(internal)?;
    let mut identities: Vec<IdentityAdminRecord> = Vec::new();
    for (id, email, name, created_at, branch_id, roles, has_other_memberships) in rows {
        if identities.last().is_none_or(|record| record.id != id) {
            identities.push(IdentityAdminRecord {
                id,
                email,
                name,
                memberships: Vec::new(),
                created_at,
                has_other_memberships,
            });
        }
        if let (Some(branch_id), Some(roles)) = (branch_id, roles)
            && let Some(record) = identities.last_mut()
        {
            record.memberships.push(IdentityMembershipInput {
                branch_id,
                roles: serde_json::from_value(roles).unwrap_or_default(),
            });
        }
    }
    Ok(Json(identities))
}

async fn create_global_identity(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(input): Json<IdentityAdminCreate>,
) -> Result<(StatusCode, Json<IdentityAdminRecord>), (StatusCode, String)> {
    let branch_scope = require_admin_scope(&state, &headers)?;
    validate_global_identity(&input.email, &input.name, Some(&input.password))?;
    validate_scoped_memberships(&state, &input.memberships, branch_scope.as_deref()).await?;
    let email = input.email.trim().to_lowercase();
    let name = input.name.trim().to_owned();
    let salt = SaltString::generate(&mut OsRng);
    let password_hash = Argon2::default()
        .hash_password(input.password.as_bytes(), &salt)
        .map_err(|error| (StatusCode::INTERNAL_SERVER_ERROR, error.to_string()))?
        .to_string();
    let mut tx = state.db.begin().await.map_err(internal)?;
    if let Some(branch_id) = branch_scope.as_deref() {
        let existing: Option<(i64, String, i64)> = sqlx::query_as(
            "SELECT u.id, u.name,
                    (SELECT COUNT(*) FROM identity_memberships m WHERE m.user_id=u.id)
             FROM identity_users u WHERE u.email=$1",
        )
        .bind(&email)
        .fetch_optional(&mut *tx)
        .await
        .map_err(internal)?;
        if let Some((user_id, existing_name, membership_count)) = existing {
            if existing_name != name {
                return Err((
                    StatusCode::CONFLICT,
                    "The email already belongs to an identity with a different name".into(),
                ));
            }
            let already_member: bool = sqlx::query_scalar(
                "SELECT EXISTS(SELECT 1 FROM identity_memberships WHERE user_id=$1 AND branch_id=$2)",
            )
            .bind(user_id)
            .bind(branch_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(internal)?;
            if already_member {
                return Err((
                    StatusCode::CONFLICT,
                    "Identity already belongs to this branch".into(),
                ));
            }
            let membership = &input.memberships[0];
            sqlx::query(
                "INSERT INTO identity_memberships (user_id, branch_id, roles)
                 VALUES ($1, $2, $3)",
            )
            .bind(user_id)
            .bind(branch_id)
            .bind(serde_json::json!(membership.roles))
            .execute(&mut *tx)
            .await
            .map_err(internal)?;
            record_identity_audit_tx(
                &mut tx,
                "identity.membership.added",
                audit_actor_email(&headers),
                Some(branch_id),
                Some(&email),
                serde_json::json!({ "roles": membership.roles }),
            )
            .await?;
            tx.commit().await.map_err(internal)?;
            return Ok((
                StatusCode::CREATED,
                Json(IdentityAdminRecord {
                    id: user_id,
                    email,
                    name: existing_name,
                    memberships: input.memberships,
                    created_at: String::new(),
                    has_other_memberships: membership_count > 0,
                }),
            ));
        }
    }
    let user = sqlx::query_as::<_, (i64, String)>(
        "INSERT INTO identity_users (email, name, password_hash)
         VALUES ($1, $2, $3)
         RETURNING id, to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"')",
    )
    .bind(&email)
    .bind(&name)
    .bind(password_hash)
    .fetch_one(&mut *tx)
    .await
    .map_err(|error| {
        if is_unique_violation(&error) {
            (StatusCode::CONFLICT, "Email already exists".into())
        } else {
            internal(error)
        }
    })?;
    for membership in &input.memberships {
        sqlx::query(
            "INSERT INTO identity_memberships (user_id, branch_id, roles)
             VALUES ($1, $2, $3)",
        )
        .bind(user.0)
        .bind(&membership.branch_id)
        .bind(serde_json::json!(membership.roles))
        .execute(&mut *tx)
        .await
        .map_err(internal)?;
    }
    record_identity_audit_tx(
        &mut tx,
        "identity.created",
        audit_actor_email(&headers),
        branch_scope
            .as_deref()
            .or_else(|| audit_actor_branch(&headers)),
        Some(&email),
        serde_json::json!({ "memberships": input.memberships }),
    )
    .await?;
    tx.commit().await.map_err(internal)?;
    Ok((
        StatusCode::CREATED,
        Json(IdentityAdminRecord {
            id: user.0,
            email,
            name,
            memberships: input.memberships,
            created_at: user.1,
            has_other_memberships: false,
        }),
    ))
}

async fn update_global_identity(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(input): Json<IdentityAdminUpdate>,
) -> Result<Json<IdentityAdminRecord>, (StatusCode, String)> {
    let branch_scope = require_admin_scope(&state, &headers)?;
    validate_global_identity(&input.email, &input.name, input.password.as_deref())?;
    validate_scoped_memberships(&state, &input.memberships, branch_scope.as_deref()).await?;
    let id = input.id;
    let email = input.email.trim().to_lowercase();
    let name = input.name.trim().to_owned();
    if let Some(branch_id) = branch_scope.as_deref() {
        let existing_branch: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM identity_memberships WHERE user_id=$1 AND branch_id=$2)",
        )
        .bind(id)
        .bind(branch_id)
        .fetch_one(&state.db)
        .await
        .map_err(internal)?;
        if !existing_branch {
            return Err((
                StatusCode::NOT_FOUND,
                "Identity not found in this branch".into(),
            ));
        }
    }
    let current_profile: Option<(String, String)> =
        sqlx::query_as("SELECT email, name FROM identity_users WHERE id=$1")
            .bind(id)
            .fetch_optional(&state.db)
            .await
            .map_err(internal)?;
    let current_profile =
        current_profile.ok_or((StatusCode::NOT_FOUND, "Identity not found".into()))?;
    let other_memberships = if let Some(branch_id) = branch_scope.as_deref() {
        sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM identity_memberships WHERE user_id=$1 AND branch_id<>$2)",
        )
        .bind(id)
        .bind(branch_id)
        .fetch_one(&state.db)
        .await
        .map_err(internal)?
    } else {
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM identity_memberships WHERE user_id=$1)")
            .bind(id)
            .fetch_one(&state.db)
            .await
            .map_err(internal)?
    };
    if branch_scope.is_some()
        && other_memberships
        && (input.email.trim() != current_profile.0
            || input.name.trim() != current_profile.1
            || input.password.is_some())
    {
        return Err((
            StatusCode::FORBIDDEN,
            "Shared identity credentials must be changed by a central administrator".into(),
        ));
    }
    let new_hash = input
        .password
        .as_ref()
        .map(|password| {
            let salt = SaltString::generate(&mut OsRng);
            Argon2::default()
                .hash_password(password.as_bytes(), &salt)
                .map(|hash| hash.to_string())
                .map_err(|error| (StatusCode::INTERNAL_SERVER_ERROR, error.to_string()))
        })
        .transpose()?;
    let mut tx = state.db.begin().await.map_err(internal)?;
    let created_at = sqlx::query_scalar::<_, String>(
        "UPDATE identity_users
         SET email = $1, name = $2,
             password_hash = COALESCE($3, password_hash), updated_at = now()
         WHERE id = $4
         RETURNING to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"')",
    )
    .bind(&email)
    .bind(&name)
    .bind(new_hash)
    .bind(id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(|error| {
        if is_unique_violation(&error) {
            (StatusCode::CONFLICT, "Email already exists".into())
        } else {
            internal(error)
        }
    })?
    .ok_or((StatusCode::NOT_FOUND, "Identity not found".into()))?;
    if let Some(branch_id) = branch_scope.as_deref() {
        sqlx::query("DELETE FROM identity_memberships WHERE user_id = $1 AND branch_id = $2")
            .bind(id)
            .bind(branch_id)
            .execute(&mut *tx)
            .await
            .map_err(internal)?;
    } else {
        sqlx::query("DELETE FROM identity_memberships WHERE user_id = $1")
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(internal)?;
    }
    for membership in &input.memberships {
        sqlx::query(
            "INSERT INTO identity_memberships (user_id, branch_id, roles)
             VALUES ($1, $2, $3)",
        )
        .bind(id)
        .bind(&membership.branch_id)
        .bind(serde_json::json!(membership.roles))
        .execute(&mut *tx)
        .await
        .map_err(internal)?;
    }
    record_identity_audit_tx(
        &mut tx,
        "identity.updated",
        audit_actor_email(&headers),
        branch_scope
            .as_deref()
            .or_else(|| audit_actor_branch(&headers)),
        Some(&email),
        serde_json::json!({
            "memberships": input.memberships,
            "password_changed": input.password.is_some(),
        }),
    )
    .await?;
    tx.commit().await.map_err(internal)?;
    Ok(Json(IdentityAdminRecord {
        id,
        email,
        name,
        memberships: input.memberships,
        created_at,
        has_other_memberships: other_memberships,
    }))
}

async fn delete_global_identity(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(input): Json<IdentityAdminDelete>,
) -> Result<StatusCode, (StatusCode, String)> {
    let branch_scope = require_admin_scope(&state, &headers)?;
    let id = input.id;
    let mut tx = state.db.begin().await.map_err(internal)?;
    if let Some(branch_id) = branch_scope.as_deref() {
        let has_membership: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM identity_memberships WHERE user_id=$1 AND branch_id=$2)",
        )
        .bind(id)
        .bind(branch_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(internal)?;
        if !has_membership {
            return Err((
                StatusCode::NOT_FOUND,
                "Identity not found in this branch".into(),
            ));
        }
        let other_memberships: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM identity_memberships WHERE user_id=$1 AND branch_id<>$2)",
        )
        .bind(id)
        .bind(branch_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(internal)?;
        if other_memberships {
            sqlx::query("DELETE FROM identity_memberships WHERE user_id=$1 AND branch_id=$2")
                .bind(id)
                .bind(branch_id)
                .execute(&mut *tx)
                .await
                .map_err(internal)?;
            record_identity_audit_tx(
                &mut tx,
                "identity.membership.removed",
                audit_actor_email(&headers),
                Some(branch_id),
                None,
                serde_json::json!({ "user_id": id }),
            )
            .await?;
            tx.commit().await.map_err(internal)?;
            return Ok(StatusCode::NO_CONTENT);
        }
    }
    let email: String =
        sqlx::query_scalar("DELETE FROM identity_users WHERE id = $1 RETURNING email")
            .bind(id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(internal)?
            .ok_or((StatusCode::NOT_FOUND, "Identity not found".into()))?;
    record_identity_audit_tx(
        &mut tx,
        "identity.deleted",
        audit_actor_email(&headers),
        branch_scope
            .as_deref()
            .or_else(|| audit_actor_branch(&headers)),
        Some(&email),
        serde_json::json!({}),
    )
    .await?;
    tx.commit().await.map_err(internal)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn list_identity_audit_events(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Vec<IdentityAuditEvent>>, (StatusCode, String)> {
    let branch_scope = require_admin_scope(&state, &headers)?;
    let rows = sqlx::query_as::<
        _,
        (
            String,
            String,
            Option<String>,
            Option<String>,
            Option<String>,
            serde_json::Value,
            String,
        ),
    >(
        "SELECT id, event_type, actor_email, actor_branch_id, target_email, detail, created_at
         FROM (
             SELECT concat('central-', id::text) AS id, event_type, actor_email,
                    actor_branch_id, target_email, detail,
                    to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS created_at
             FROM identity_audit_events
             UNION ALL
             SELECT concat('branch-', id::text) AS id, event_type, actor_email,
                    branch_id AS actor_branch_id, actor_email AS target_email, detail,
                    to_char(occurred_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"') AS created_at
             FROM branch_security_events
         ) events
          WHERE ($1::text IS NULL OR actor_branch_id = $1)
          ORDER BY created_at DESC, id DESC LIMIT 100",
    )
    .bind(branch_scope)
    .fetch_all(&state.db)
    .await
    .map_err(internal)?;
    Ok(Json(
        rows.into_iter()
            .map(
                |(
                    id,
                    event_type,
                    actor_email,
                    actor_branch_id,
                    target_email,
                    detail,
                    created_at,
                )| {
                    IdentityAuditEvent {
                        id,
                        event_type,
                        actor_email,
                        actor_branch_id,
                        target_email,
                        detail,
                        created_at,
                    }
                },
            )
            .collect(),
    ))
}

fn validate_global_identity(
    email: &str,
    name: &str,
    password: Option<&str>,
) -> Result<(), (StatusCode, String)> {
    if !email.trim().contains('@')
        || email.len() > 254
        || name.trim().is_empty()
        || name.trim().len() > 120
    {
        return Err((
            StatusCode::UNPROCESSABLE_ENTITY,
            "Invalid name or email".into(),
        ));
    }
    if password.is_some_and(|value| value.len() < 10 || value.len() > 256) {
        return Err((
            StatusCode::UNPROCESSABLE_ENTITY,
            "Password must be 10-256 characters".into(),
        ));
    }
    Ok(())
}

async fn validate_memberships(
    state: &AppState,
    memberships: &[IdentityMembershipInput],
) -> Result<(), (StatusCode, String)> {
    if memberships.is_empty() {
        return Err((
            StatusCode::UNPROCESSABLE_ENTITY,
            "At least one branch membership is required".into(),
        ));
    }
    let mut branches = std::collections::HashSet::new();
    for membership in memberships {
        if !branches.insert(membership.branch_id.as_str()) {
            return Err((
                StatusCode::UNPROCESSABLE_ENTITY,
                "Duplicate branch membership".into(),
            ));
        }
        let roles: Option<serde_json::Value> = sqlx::query_scalar(
            "SELECT s.roles FROM branch_runtime_status s
             JOIN branches b ON b.id = s.branch_id
             WHERE s.branch_id = $1 AND b.enabled = TRUE AND b.provisioned = TRUE",
        )
        .bind(&membership.branch_id)
        .fetch_optional(&state.db)
        .await
        .map_err(internal)?;
        let roles = roles.ok_or((
            StatusCode::CONFLICT,
            format!(
                "Branch {} is not online or provisioned",
                membership.branch_id
            ),
        ))?;
        let known_roles: Vec<String> = serde_json::from_value(roles).unwrap_or_default();
        if membership
            .roles
            .iter()
            .any(|role| !known_roles.contains(role))
        {
            return Err((
                StatusCode::UNPROCESSABLE_ENTITY,
                format!("Unknown role for branch {}", membership.branch_id),
            ));
        }
    }
    Ok(())
}

async fn validate_scoped_memberships(
    state: &AppState,
    memberships: &[IdentityMembershipInput],
    branch_scope: Option<&str>,
) -> Result<(), (StatusCode, String)> {
    if branch_scope.is_some_and(|branch_id| {
        memberships
            .iter()
            .any(|membership| membership.branch_id != branch_id)
    }) {
        return Err((
            StatusCode::FORBIDDEN,
            "A branch credential may only manage memberships in its own branch".into(),
        ));
    }
    validate_memberships(state, memberships).await
}

async fn record_identity_audit(
    db: &PgPool,
    event_type: &str,
    actor_email: Option<&str>,
    actor_branch_id: Option<&str>,
    target_email: Option<&str>,
    detail: serde_json::Value,
) -> Result<(), (StatusCode, String)> {
    sqlx::query(
        "INSERT INTO identity_audit_events
            (event_type, actor_email, actor_branch_id, target_email, detail)
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(event_type)
    .bind(actor_email)
    .bind(actor_branch_id)
    .bind(target_email)
    .bind(detail)
    .execute(db)
    .await
    .map_err(internal)?;
    Ok(())
}

async fn record_identity_audit_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    event_type: &str,
    actor_email: Option<&str>,
    actor_branch_id: Option<&str>,
    target_email: Option<&str>,
    detail: serde_json::Value,
) -> Result<(), (StatusCode, String)> {
    sqlx::query(
        "INSERT INTO identity_audit_events
            (event_type, actor_email, actor_branch_id, target_email, detail)
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(event_type)
    .bind(actor_email)
    .bind(actor_branch_id)
    .bind(target_email)
    .bind(detail)
    .execute(&mut **tx)
    .await
    .map_err(internal)?;
    Ok(())
}

fn audit_actor_email(headers: &HeaderMap) -> Option<&str> {
    headers
        .get("x-fieldwork-actor-email")
        .and_then(|value| value.to_str().ok())
}

fn audit_actor_branch(headers: &HeaderMap) -> Option<&str> {
    headers
        .get("x-fieldwork-actor-branch")
        .and_then(|value| value.to_str().ok())
}

async fn identity_login(
    State(state): State<AppState>,
    Json(input): Json<IdentityLoginInput>,
) -> Result<Json<IdentityLoginResponse>, (StatusCode, String)> {
    let email = input.email.trim().to_lowercase();
    let user = sqlx::query_as::<_, (i64, String, String)>(
        "SELECT id, name, password_hash FROM identity_users WHERE email = $1",
    )
    .bind(&email)
    .fetch_optional(&state.db)
    .await
    .map_err(internal)?;
    let Some(user) = user else {
        record_identity_audit(
            &state.db,
            "identity.login.failed",
            Some(&email),
            None,
            Some(&email),
            serde_json::json!({}),
        )
        .await?;
        return Err((StatusCode::UNAUTHORIZED, "Invalid email or password".into()));
    };
    let password_hash = PasswordHash::new(&user.2).map_err(|_| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            "Invalid stored password hash".into(),
        )
    })?;
    if Argon2::default()
        .verify_password(input.password.as_bytes(), &password_hash)
        .is_err()
    {
        record_identity_audit(
            &state.db,
            "identity.login.failed",
            Some(&email),
            None,
            Some(&email),
            serde_json::json!({}),
        )
        .await?;
        return Err((StatusCode::UNAUTHORIZED, "Invalid email or password".into()));
    }

    let branches = sqlx::query_as::<_, Branch>(
        "SELECT branches.id, branches.name, branches.city, branches.code,
                branches.enabled, branches.provisioned, branches.sort_order
         FROM identity_memberships
         JOIN branches ON branches.id = identity_memberships.branch_id
         WHERE identity_memberships.user_id = $1
           AND branches.enabled = TRUE AND branches.provisioned = TRUE
         ORDER BY branches.sort_order, branches.id",
    )
    .bind(user.0)
    .fetch_all(&state.db)
    .await
    .map_err(internal)?;
    if branches.is_empty() {
        record_identity_audit(
            &state.db,
            "identity.login.denied",
            Some(&email),
            None,
            Some(&email),
            serde_json::json!({ "reason": "no_enabled_memberships" }),
        )
        .await?;
        return Err((
            StatusCode::FORBIDDEN,
            "This account has no enabled branch access".into(),
        ));
    }
    record_identity_audit(
        &state.db,
        "identity.login.succeeded",
        Some(&email),
        None,
        Some(&email),
        serde_json::json!({ "branch_count": branches.len() }),
    )
    .await?;
    Ok(Json(IdentityLoginResponse {
        email: input.email.trim().to_lowercase(),
        name: user.1,
        branches,
    }))
}

async fn list_identity_cache(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Vec<IdentityCacheUser>>, (StatusCode, String)> {
    let branch_id = require_agent_token(&state, &headers)?;
    let rows = sqlx::query_as::<_, (i64, String, String, String, serde_json::Value)>(
        "SELECT identity_users.id, identity_users.email, identity_users.name, identity_users.password_hash,
                identity_memberships.roles
         FROM identity_memberships
         JOIN identity_users ON identity_users.id = identity_memberships.user_id
         WHERE identity_memberships.branch_id = $1
         ORDER BY identity_users.email",
    )
    .bind(&branch_id)
    .fetch_all(&state.db)
    .await
    .map_err(internal)?;
    Ok(Json(
        rows.into_iter()
            .map(
                |(id, email, name, password_hash, roles)| IdentityCacheUser {
                    id,
                    email,
                    name,
                    password_hash,
                    roles: serde_json::from_value(roles).unwrap_or_default(),
                },
            )
            .collect(),
    ))
}

async fn upsert_identity_user(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(input): Json<IdentityUserInput>,
) -> Result<Json<IdentityCacheUser>, (StatusCode, String)> {
    let branch_id = require_agent_token(&state, &headers)?;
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
    let mut tx = state.db.begin().await.map_err(internal)?;
    sqlx::query("SELECT pg_advisory_xact_lock(hashtext($1))")
        .bind(&email)
        .execute(&mut *tx)
        .await
        .map_err(internal)?;
    let existing = sqlx::query_as::<_, (i64, String)>(
        "SELECT id, password_hash FROM identity_users WHERE email = $1 FOR UPDATE",
    )
    .bind(&email)
    .fetch_optional(&mut *tx)
    .await
    .map_err(internal)?;
    let (user_id, canonical_hash) = if let Some((user_id, canonical_hash)) = existing {
        let parsed = PasswordHash::new(&canonical_hash).map_err(|_| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                "Invalid stored password hash".into(),
            )
        })?;
        if Argon2::default()
            .verify_password(input.password.as_bytes(), &parsed)
            .is_err()
        {
            return Err((
                StatusCode::CONFLICT,
                "This global account already exists with a different password".into(),
            ));
        }
        sqlx::query("UPDATE identity_users SET name = $1, updated_at = now() WHERE id = $2")
            .bind(name)
            .bind(user_id)
            .execute(&mut *tx)
            .await
            .map_err(internal)?;
        (user_id, canonical_hash)
    } else {
        let salt = SaltString::generate(&mut OsRng);
        let password_hash = Argon2::default()
            .hash_password(input.password.as_bytes(), &salt)
            .map_err(|error| (StatusCode::INTERNAL_SERVER_ERROR, error.to_string()))?
            .to_string();
        sqlx::query_as::<_, (i64, String)>(
            "INSERT INTO identity_users (email, name, password_hash)
             VALUES ($1, $2, $3) RETURNING id, password_hash",
        )
        .bind(&email)
        .bind(name)
        .bind(password_hash)
        .fetch_one(&mut *tx)
        .await
        .map_err(internal)?
    };
    sqlx::query(
        "INSERT INTO identity_memberships (user_id, branch_id, roles)
         VALUES ($1, $2, $3)
         ON CONFLICT (user_id, branch_id)
         DO UPDATE SET roles = EXCLUDED.roles, updated_at = now()",
    )
    .bind(user_id)
    .bind(&branch_id)
    .bind(serde_json::json!(input.roles))
    .execute(&mut *tx)
    .await
    .map_err(internal)?;
    record_identity_audit_tx(
        &mut tx,
        "identity.membership.created_or_updated",
        None,
        Some(&branch_id),
        Some(&email),
        serde_json::json!({ "roles": input.roles }),
    )
    .await?;
    tx.commit().await.map_err(internal)?;
    Ok(Json(IdentityCacheUser {
        id: user_id,
        email,
        name: name.into(),
        password_hash: canonical_hash,
        roles: input.roles,
    }))
}

async fn bootstrap_identity_user(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(input): Json<IdentityBootstrapInput>,
) -> Result<Json<IdentityCacheUser>, (StatusCode, String)> {
    let branch_id = require_agent_token(&state, &headers)?;
    let email = input.email.trim().to_lowercase();
    let name = input.name.trim();
    if !email.contains('@') || email.len() > 254 || name.is_empty() || name.len() > 120 {
        return Err((
            StatusCode::UNPROCESSABLE_ENTITY,
            "Invalid name or email".into(),
        ));
    }
    PasswordHash::new(&input.password_hash).map_err(|_| {
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            "Invalid password hash".into(),
        )
    })?;
    let mut tx = state.db.begin().await.map_err(internal)?;
    sqlx::query("SELECT pg_advisory_xact_lock(hashtext($1))")
        .bind(&email)
        .execute(&mut *tx)
        .await
        .map_err(internal)?;
    let (id, password_hash) = sqlx::query_as::<_, (i64, String)>(
        "INSERT INTO identity_users (email, name, password_hash)
         VALUES ($1, $2, $3)
         ON CONFLICT (email) DO UPDATE SET name = EXCLUDED.name, updated_at = now()
         RETURNING id, password_hash",
    )
    .bind(&email)
    .bind(name)
    .bind(input.password_hash)
    .fetch_one(&mut *tx)
    .await
    .map_err(internal)?;
    sqlx::query(
        "INSERT INTO identity_memberships (user_id, branch_id, roles)
         VALUES ($1, $2, $3)
         ON CONFLICT (user_id, branch_id)
         DO UPDATE SET roles = EXCLUDED.roles, updated_at = now()",
    )
    .bind(id)
    .bind(&branch_id)
    .bind(serde_json::json!(input.roles))
    .execute(&mut *tx)
    .await
    .map_err(internal)?;
    record_identity_audit_tx(
        &mut tx,
        "identity.membership.bootstrapped",
        None,
        Some(&branch_id),
        Some(&email),
        serde_json::json!({ "roles": input.roles }),
    )
    .await?;
    tx.commit().await.map_err(internal)?;
    Ok(Json(IdentityCacheUser {
        id,
        email,
        name: name.into(),
        password_hash,
        roles: input.roles,
    }))
}

async fn update_identity_user(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(input): Json<IdentityUserUpdate>,
) -> Result<Json<IdentityCacheUser>, (StatusCode, String)> {
    let branch_id = require_agent_token(&state, &headers)?;
    let current_email = input.current_email.trim().to_lowercase();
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
    let password_hash = input
        .password
        .as_ref()
        .map(|password| {
            let salt = SaltString::generate(&mut OsRng);
            Argon2::default()
                .hash_password(password.as_bytes(), &salt)
                .map(|hash| hash.to_string())
                .map_err(|error| (StatusCode::INTERNAL_SERVER_ERROR, error.to_string()))
        })
        .transpose()?;
    let mut tx = state.db.begin().await.map_err(internal)?;
    let user_id: i64 = sqlx::query_scalar(
        "SELECT identity_users.id FROM identity_users
         JOIN identity_memberships ON identity_memberships.user_id = identity_users.id
         WHERE identity_users.email = $1 AND identity_memberships.branch_id = $2",
    )
    .bind(&current_email)
    .bind(&branch_id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(internal)?
    .ok_or((StatusCode::NOT_FOUND, "Branch user not found".into()))?;
    let updated = sqlx::query_as::<_, (String,)>(
        "UPDATE identity_users
         SET email = $1, name = $2,
             password_hash = COALESCE($3, password_hash), updated_at = now()
         WHERE id = $4
         RETURNING password_hash",
    )
    .bind(&email)
    .bind(name)
    .bind(&password_hash)
    .bind(user_id)
    .fetch_one(&mut *tx)
    .await;
    let (password_hash,) = match updated {
        Ok(updated) => updated,
        Err(error) if is_unique_violation(&error) => {
            return Err((StatusCode::CONFLICT, "Email already exists".into()));
        }
        Err(error) => return Err(internal(error)),
    };
    sqlx::query(
        "UPDATE identity_memberships SET roles = $1, updated_at = now()
         WHERE user_id = $2 AND branch_id = $3",
    )
    .bind(serde_json::json!(input.roles))
    .bind(user_id)
    .bind(&branch_id)
    .execute(&mut *tx)
    .await
    .map_err(internal)?;
    record_identity_audit_tx(
        &mut tx,
        "identity.membership.updated",
        None,
        Some(&branch_id),
        Some(&email),
        serde_json::json!({
            "roles": input.roles,
            "password_changed": input.password.is_some(),
        }),
    )
    .await?;
    tx.commit().await.map_err(internal)?;
    Ok(Json(IdentityCacheUser {
        id: user_id,
        email,
        name: name.into(),
        password_hash,
        roles: input.roles,
    }))
}

async fn delete_identity_user(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(input): Json<IdentityUserDelete>,
) -> Result<StatusCode, (StatusCode, String)> {
    let branch_id = require_agent_token(&state, &headers)?;
    let mut tx = state.db.begin().await.map_err(internal)?;
    let deleted = sqlx::query(
        "DELETE FROM identity_memberships
         WHERE user_id = (SELECT id FROM identity_users WHERE email = $1)
           AND branch_id = $2",
    )
    .bind(input.email.trim().to_lowercase())
    .bind(&branch_id)
    .execute(&mut *tx)
    .await
    .map_err(internal)?;
    if deleted.rows_affected() == 0 {
        return Err((StatusCode::NOT_FOUND, "Branch user not found".into()));
    }
    sqlx::query(
        "DELETE FROM identity_users
         WHERE email = $1
           AND NOT EXISTS (
               SELECT 1 FROM identity_memberships WHERE user_id = identity_users.id
           )",
    )
    .bind(input.email.trim().to_lowercase())
    .execute(&mut *tx)
    .await
    .map_err(internal)?;
    record_identity_audit_tx(
        &mut tx,
        "identity.membership.removed",
        None,
        Some(&branch_id),
        Some(&input.email.trim().to_lowercase()),
        serde_json::json!({}),
    )
    .await?;
    tx.commit().await.map_err(internal)?;
    Ok(StatusCode::NO_CONTENT)
}

fn is_unique_violation(error: &sqlx::Error) -> bool {
    error
        .as_database_error()
        .and_then(|database| database.code())
        .is_some_and(|code| code == "23505")
}

async fn list_all_branches(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Vec<Branch>>, (StatusCode, String)> {
    let branch_scope = require_admin_scope(&state, &headers)?;
    let branches = sqlx::query_as::<_, Branch>(
        "SELECT id, name, city, code, enabled, provisioned, sort_order
         FROM branches WHERE ($1::text IS NULL OR id=$1) ORDER BY sort_order, id",
    )
    .bind(branch_scope)
    .fetch_all(&state.db)
    .await
    .map_err(internal)?;
    Ok(Json(branches))
}

async fn update_branches(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(input): Json<Vec<UpdateBranch>>,
) -> Result<Json<Vec<Branch>>, (StatusCode, String)> {
    let branch_scope = require_admin_scope(&state, &headers)?;
    if branch_scope
        .as_deref()
        .is_some_and(|branch_id| input.len() != 1 || input[0].id != branch_id)
    {
        return Err((
            StatusCode::FORBIDDEN,
            "A branch credential may only update its own branch configuration".into(),
        ));
    }
    if input.is_empty()
        || input.iter().any(|branch| branch.name.trim().is_empty())
        || input.iter().any(|branch| {
            !branch.id.starts_with("branch-")
                || branch.city.trim().is_empty()
                || branch.code.trim().is_empty()
                || branch.sort_order < 0
        })
        || input
            .iter()
            .map(|branch| &branch.id)
            .collect::<std::collections::HashSet<_>>()
            .len()
            != input.len()
        || input
            .iter()
            .map(|branch| branch.code.trim().to_uppercase())
            .collect::<std::collections::HashSet<_>>()
            .len()
            != input.len()
        || input
            .iter()
            .map(|branch| branch.sort_order)
            .collect::<std::collections::HashSet<_>>()
            .len()
            != input.len()
    {
        return Err((
            StatusCode::UNPROCESSABLE_ENTITY,
            "Names and cities must be non-empty; IDs, codes, and order positions must be unique"
                .into(),
        ));
    }

    let mut tx = state.db.begin().await.map_err(internal)?;
    for branch in input {
        sqlx::query("DELETE FROM deleted_branches WHERE id = $1")
            .bind(&branch.id)
            .execute(&mut *tx)
            .await
            .map_err(internal)?;
        sqlx::query(
            "INSERT INTO branches (id, name, city, code, enabled, provisioned, sort_order) VALUES ($1, $2, $3, $4, $5, FALSE, $6)
             ON CONFLICT (id) DO UPDATE SET name = EXCLUDED.name, city = EXCLUDED.city, code = EXCLUDED.code, enabled = EXCLUDED.enabled, sort_order = EXCLUDED.sort_order",
        )
            .bind(&branch.id)
            .bind(branch.name.trim())
            .bind(branch.city.trim())
            .bind(branch.code.trim().to_uppercase())
            .bind(branch.enabled)
            .bind(branch.sort_order)
        .execute(&mut *tx)
        .await
        .map_err(internal)?;
    }
    let active_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM branches WHERE enabled = TRUE AND provisioned = TRUE",
    )
    .fetch_one(&mut *tx)
    .await
    .map_err(internal)?;
    if active_count == 0 {
        return Err((
            StatusCode::UNPROCESSABLE_ENTITY,
            "At least one provisioned branch must remain enabled".into(),
        ));
    }
    tx.commit().await.map_err(internal)?;
    list_all_branches(State(state), headers).await
}

async fn delete_branch(
    State(state): State<AppState>,
    headers: HeaderMap,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> Result<StatusCode, (StatusCode, String)> {
    require_superadmin_token(&state, &headers)?;
    let mut tx = state.db.begin().await.map_err(internal)?;
    let branch = sqlx::query_as::<_, (bool, bool)>(
        "SELECT enabled, provisioned FROM branches WHERE id = $1",
    )
    .bind(&id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(internal)?
    .ok_or((StatusCode::NOT_FOUND, "Branch not found".into()))?;

    if branch.0 && branch.1 {
        let remaining: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM branches
             WHERE id <> $1 AND enabled = TRUE AND provisioned = TRUE",
        )
        .bind(&id)
        .fetch_one(&mut *tx)
        .await
        .map_err(internal)?;
        if remaining == 0 {
            return Err((
                StatusCode::CONFLICT,
                "At least one enabled, deployed branch must remain".into(),
            ));
        }
    }

    sqlx::query("INSERT INTO deleted_branches (id) VALUES ($1) ON CONFLICT (id) DO NOTHING")
        .bind(&id)
        .execute(&mut *tx)
        .await
        .map_err(internal)?;
    sqlx::query("DELETE FROM branches WHERE id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(internal)?;
    tx.commit().await.map_err(internal)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn register_branch(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(input): Json<RegisterBranch>,
) -> Result<Json<Branch>, (StatusCode, String)> {
    require_agent_branch(&state, &headers, &input.id)?;
    let deleted: bool =
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM deleted_branches WHERE id = $1)")
            .bind(&input.id)
            .fetch_one(&state.db)
            .await
            .map_err(internal)?;
    if deleted {
        return Err((
            StatusCode::GONE,
            "This branch was deleted from application settings".into(),
        ));
    }
    if input.name.trim().is_empty()
        || input.city.trim().is_empty()
        || input.code.trim().is_empty()
        || !input.id.starts_with("branch-")
    {
        return Err((
            StatusCode::UNPROCESSABLE_ENTITY,
            "Invalid branch registration".into(),
        ));
    }
    let branch = sqlx::query_as::<_, Branch>(
        "INSERT INTO branches (id, name, city, code, enabled, provisioned, sort_order)
         VALUES ($1, $2, $3, $4, TRUE, TRUE, DEFAULT)
         ON CONFLICT (id) DO UPDATE SET provisioned = TRUE
         RETURNING id, name, city, code, enabled, provisioned, sort_order",
    )
    .bind(input.id)
    .bind(input.name.trim())
    .bind(input.city.trim())
    .bind(input.code.trim().to_uppercase())
    .fetch_one(&state.db)
    .await
    .map_err(internal)?;
    Ok(Json(branch))
}

fn parse_agent_tokens(raw: &str) -> Result<HashMap<String, Vec<u8>>, String> {
    let mut tokens = HashMap::new();
    for pair in raw.split(',').filter(|pair| !pair.trim().is_empty()) {
        let (branch_id, token) = pair
            .trim()
            .split_once('=')
            .ok_or_else(|| format!("Invalid agent token mapping: {pair}"))?;
        if !branch_id.starts_with("branch-") || token.trim().is_empty() {
            return Err(format!("Invalid agent token mapping: {pair}"));
        }
        let digest = Sha256::digest(token.trim().as_bytes()).to_vec();
        if tokens.insert(branch_id.trim().to_owned(), digest).is_some() {
            return Err(format!("Duplicate agent token mapping: {branch_id}"));
        }
    }
    if tokens.is_empty() {
        return Err("At least one agent credential must be configured".into());
    }
    Ok(tokens)
}

fn require_superadmin_token(
    state: &AppState,
    headers: &HeaderMap,
) -> Result<(), (StatusCode, String)> {
    let token = headers
        .get("x-fieldwork-superadmin-token")
        .and_then(|value| value.to_str().ok());
    let supplied_hash = Sha256::digest(token.unwrap_or_default().as_bytes());
    if token.is_some() && constant_time_equal(&supplied_hash, &state.superadmin_token_hash) {
        Ok(())
    } else {
        Err((
            StatusCode::UNAUTHORIZED,
            "Central superadmin credential required".into(),
        ))
    }
}

fn require_admin_scope(
    state: &AppState,
    headers: &HeaderMap,
) -> Result<Option<String>, (StatusCode, String)> {
    if headers.contains_key("x-fieldwork-superadmin-token") {
        require_superadmin_token(state, headers)?;
        Ok(None)
    } else {
        require_agent_token(state, headers).map(Some)
    }
}

fn require_agent_token(
    state: &AppState,
    headers: &HeaderMap,
) -> Result<String, (StatusCode, String)> {
    let provided = headers
        .get("x-fieldwork-agent-token")
        .and_then(|value| value.to_str().ok())
        .ok_or((StatusCode::UNAUTHORIZED, "Agent credential required".into()))?;
    let digest = Sha256::digest(provided.as_bytes());
    state
        .agent_tokens
        .iter()
        .find_map(|(branch_id, expected)| {
            constant_time_equal(expected, digest.as_slice()).then(|| branch_id.clone())
        })
        .ok_or((StatusCode::UNAUTHORIZED, "Invalid agent credential".into()))
}

fn require_agent_branch(
    state: &AppState,
    headers: &HeaderMap,
    requested_branch: &str,
) -> Result<String, (StatusCode, String)> {
    let authenticated_branch = require_agent_token(state, headers)?;
    if authenticated_branch != requested_branch {
        return Err((
            StatusCode::FORBIDDEN,
            "Agent credential does not match branch ID".into(),
        ));
    }
    Ok(authenticated_branch)
}

fn constant_time_equal(left: &[u8], right: &[u8]) -> bool {
    if left.len() != right.len() {
        return false;
    }
    left.iter()
        .zip(right)
        .fold(0_u8, |difference, (left, right)| {
            difference | (left ^ right)
        })
        == 0
}

async fn receive_operation(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(op): Json<Operation>,
) -> Result<Json<Receipt>, (StatusCode, String)> {
    let authenticated_branch = require_agent_branch(&state, &headers, &op.branch_id)?;
    let bus = InboxBus::new(state.db.clone());
    bus.command(InboxCommand::ReceiveOperation {
        authenticated_branch,
        operation: op,
    })
    .await
    .map(Json)
}

async fn next_operation_sequence(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let branch_id = require_agent_token(&state, &headers)?;
    let next_sequence = InboxBus::new(state.db.clone())
        .query(InboxQuery::NextSequence { branch_id })
        .await?;
    Ok(Json(serde_json::json!({ "next_sequence": next_sequence })))
}

#[derive(Debug, Serialize, sqlx::FromRow)]
struct InventoryItemRow {
    id: Uuid,
    name: String,
    unit: String,
    active: bool,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
struct BranchInventoryRow {
    id: Uuid,
    name: String,
    unit: String,
    quota: i64,
    consumed: i64,
}

#[derive(Debug, Deserialize)]
struct InventoryItemInput {
    name: String,
    unit: String,
    active: Option<bool>,
}

#[derive(Debug, Deserialize)]
struct InventoryQuotaInput {
    branch_id: String,
    item_id: Uuid,
    quota: i64,
}

async fn list_inventory_items(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Vec<InventoryItemRow>>, (StatusCode, String)> {
    require_superadmin_token(&state, &headers)?;
    let rows = sqlx::query_as::<_, InventoryItemRow>(
        "SELECT id, name, unit, active FROM inventory_items ORDER BY name",
    )
    .fetch_all(&state.db)
    .await
    .map_err(internal)?;
    Ok(Json(rows))
}

async fn create_inventory_item(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(input): Json<InventoryItemInput>,
) -> Result<(StatusCode, Json<InventoryItemRow>), (StatusCode, String)> {
    require_superadmin_token(&state, &headers)?;
    let name = input.name.trim();
    let unit = input.unit.trim();
    if name.is_empty() || name.len() > 120 || unit.is_empty() || unit.len() > 40 {
        return Err((
            StatusCode::UNPROCESSABLE_ENTITY,
            "name must be 1-120 characters and unit 1-40 characters".into(),
        ));
    }
    let item = sqlx::query_as::<_, InventoryItemRow>(
        "INSERT INTO inventory_items (id, name, unit, active) VALUES ($1,$2,$3,TRUE) RETURNING id, name, unit, active",
    ).bind(Uuid::new_v4()).bind(name).bind(unit).fetch_one(&state.db).await.map_err(internal)?;
    Ok((StatusCode::CREATED, Json(item)))
}

async fn update_inventory_item(
    State(state): State<AppState>,
    headers: HeaderMap,
    axum::extract::Path(id): axum::extract::Path<Uuid>,
    Json(input): Json<InventoryItemInput>,
) -> Result<Json<InventoryItemRow>, (StatusCode, String)> {
    require_superadmin_token(&state, &headers)?;
    let name = input.name.trim();
    let unit = input.unit.trim();
    if name.is_empty() || name.len() > 120 || unit.is_empty() || unit.len() > 40 {
        return Err((
            StatusCode::UNPROCESSABLE_ENTITY,
            "name must be 1-120 characters and unit 1-40 characters".into(),
        ));
    }
    let item = sqlx::query_as::<_, InventoryItemRow>(
        "UPDATE inventory_items SET name = $2, unit = $3, active = COALESCE($4, active) WHERE id = $1 RETURNING id, name, unit, active",
    ).bind(id).bind(name).bind(unit).bind(input.active).fetch_optional(&state.db).await.map_err(internal)?
        .ok_or((StatusCode::NOT_FOUND, "inventory item not found".into()))?;
    Ok(Json(item))
}

async fn delete_inventory_item(
    State(state): State<AppState>,
    headers: HeaderMap,
    axum::extract::Path(id): axum::extract::Path<Uuid>,
) -> Result<StatusCode, (StatusCode, String)> {
    require_superadmin_token(&state, &headers)?;
    let result = sqlx::query("UPDATE inventory_items SET active = FALSE WHERE id = $1")
        .bind(id)
        .execute(&state.db)
        .await
        .map_err(internal)?;
    if result.rows_affected() == 0 {
        return Err((StatusCode::NOT_FOUND, "inventory item not found".into()));
    }
    Ok(StatusCode::NO_CONTENT)
}

async fn set_branch_inventory_quota(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(input): Json<InventoryQuotaInput>,
) -> Result<StatusCode, (StatusCode, String)> {
    require_superadmin_token(&state, &headers)?;
    if input.quota < 0 {
        return Err((
            StatusCode::UNPROCESSABLE_ENTITY,
            "quota must be non-negative".into(),
        ));
    }
    let item_exists: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM inventory_items WHERE id = $1 AND active = TRUE)",
    )
    .bind(input.item_id)
    .fetch_one(&state.db)
    .await
    .map_err(internal)?;
    if !item_exists {
        return Err((
            StatusCode::NOT_FOUND,
            "active inventory item not found".into(),
        ));
    }
    sqlx::query(
        "INSERT INTO branch_inventory_quotas (branch_id, item_id, quota) VALUES ($1,$2,$3) ON CONFLICT (branch_id,item_id) DO UPDATE SET quota = EXCLUDED.quota",
    ).bind(input.branch_id).bind(input.item_id).bind(input.quota).execute(&state.db).await.map_err(internal)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn list_branch_inventory(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Vec<BranchInventoryRow>>, (StatusCode, String)> {
    let branch_id = require_agent_token(&state, &headers)?;
    let rows = sqlx::query_as::<_, BranchInventoryRow>(
        "SELECT i.id, i.name, i.unit, q.quota, COALESCE(SUM(c.quantity), 0)::BIGINT AS consumed
         FROM branch_inventory_quotas q
         JOIN inventory_items i ON i.id = q.item_id AND i.active = TRUE
         LEFT JOIN inventory_consumptions c ON c.item_id = i.id AND c.branch_id = q.branch_id
         WHERE q.branch_id = $1 GROUP BY i.id, i.name, i.unit, q.quota ORDER BY i.name",
    )
    .bind(branch_id)
    .fetch_all(&state.db)
    .await
    .map_err(internal)?;
    Ok(Json(rows))
}

#[derive(Serialize)]
struct WorkOrderRow {
    id: Uuid,
    branch_id: String,
    description: String,
    source_sequence: i64,
}

async fn list_work_orders(
    State(state): State<AppState>,
) -> Result<Json<Vec<WorkOrderRow>>, (StatusCode, String)> {
    let rows = sqlx::query_as::<_, (Uuid, String, String, i64)>(
        "SELECT id, branch_id, description, source_sequence FROM work_orders ORDER BY created_at DESC LIMIT 200",
    ).fetch_all(&state.db).await.map_err(internal)?;
    Ok(Json(
        rows.into_iter()
            .map(
                |(id, branch_id, description, source_sequence)| WorkOrderRow {
                    id,
                    branch_id,
                    description,
                    source_sequence,
                },
            )
            .collect(),
    ))
}

fn internal(error: sqlx::Error) -> (StatusCode, String) {
    tracing::error!(%error, "database operation failed");
    (StatusCode::INTERNAL_SERVER_ERROR, "internal error".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn global_identity_validation_enforces_account_basics() {
        assert!(
            validate_global_identity("person@example.test", "Person", Some("long-password-123"))
                .is_ok()
        );
        assert_eq!(
            validate_global_identity("invalid", "Person", Some("long-password-123"))
                .expect_err("invalid email")
                .0,
            StatusCode::UNPROCESSABLE_ENTITY
        );
        assert_eq!(
            validate_global_identity("person@example.test", "Person", Some("short"))
                .expect_err("short password")
                .0,
            StatusCode::UNPROCESSABLE_ENTITY
        );
        assert_eq!(
            validate_global_identity("person@example.test", " ", None)
                .expect_err("empty name")
                .0,
            StatusCode::UNPROCESSABLE_ENTITY
        );
    }

    #[tokio::test]
    async fn global_identity_requires_at_least_one_membership() {
        let state = AppState {
            db: PgPoolOptions::new()
                .connect_lazy("postgres://unused:unused@localhost/unused")
                .expect("lazy pool"),
            superadmin_token_hash: Sha256::digest(b"superadmin-secret").into(),
            agent_tokens: parse_agent_tokens("branch-1=secret-one").expect("valid credentials"),
            ai_gateway: AiGateway::disabled(),
        };
        assert_eq!(
            validate_memberships(&state, &[])
                .await
                .expect_err("membership required")
                .0,
            StatusCode::UNPROCESSABLE_ENTITY
        );
    }

    #[test]
    fn agent_tokens_are_branch_scoped_and_hashed() {
        let tokens = parse_agent_tokens("branch-1=secret-one,branch-2=secret-two")
            .expect("valid credentials");
        let first = Sha256::digest("secret-one").to_vec();
        let second = Sha256::digest("secret-two").to_vec();
        assert!(constant_time_equal(&tokens["branch-1"], &first));
        assert!(!constant_time_equal(&tokens["branch-2"], &first));
        assert!(constant_time_equal(&tokens["branch-2"], &second));
    }

    #[tokio::test]
    async fn superadmin_and_agent_credentials_have_distinct_scopes() {
        let state = AppState {
            db: PgPoolOptions::new()
                .connect_lazy("postgres://unused:unused@localhost/unused")
                .expect("lazy pool"),
            superadmin_token_hash: Sha256::digest(b"superadmin-secret").into(),
            agent_tokens: parse_agent_tokens("branch-1=secret-one").expect("valid credentials"),
            ai_gateway: AiGateway::disabled(),
        };
        let mut headers = HeaderMap::new();
        headers.insert("x-fieldwork-agent-token", "secret-one".parse().unwrap());
        assert_eq!(
            require_admin_scope(&state, &headers).expect("agent scope"),
            Some("branch-1".into())
        );
        headers.remove("x-fieldwork-agent-token");
        headers.insert(
            "x-fieldwork-superadmin-token",
            "superadmin-secret".parse().unwrap(),
        );
        assert_eq!(
            require_admin_scope(&state, &headers).expect("superadmin scope"),
            None
        );
        headers.insert(
            "x-fieldwork-superadmin-token",
            "invalid-secret".parse().unwrap(),
        );
        assert_eq!(
            require_admin_scope(&state, &headers)
                .expect_err("invalid superadmin credential")
                .0,
            StatusCode::UNAUTHORIZED
        );
    }

    #[test]
    fn agent_token_configuration_rejects_duplicates_and_empty_values() {
        assert!(parse_agent_tokens("branch-1=one,branch-1=two").is_err());
        assert!(parse_agent_tokens("branch-1=").is_err());
        assert!(parse_agent_tokens("").is_err());
    }

    #[tokio::test]
    async fn agent_authentication_returns_only_the_matching_branch() {
        let state = AppState {
            db: PgPoolOptions::new()
                .connect_lazy("postgres://unused:unused@localhost/unused")
                .expect("lazy pool"),
            superadmin_token_hash: Sha256::digest(b"superadmin-secret").into(),
            agent_tokens: parse_agent_tokens("branch-1=secret-one,branch-2=secret-two")
                .expect("valid credentials"),
            ai_gateway: AiGateway::disabled(),
        };
        let mut headers = HeaderMap::new();
        headers.insert("x-fieldwork-agent-token", "secret-two".parse().unwrap());
        assert_eq!(
            require_agent_token(&state, &headers).expect("authorized branch"),
            "branch-2"
        );
        headers.insert("x-fieldwork-agent-token", "invalid".parse().unwrap());
        assert_eq!(
            require_agent_token(&state, &headers)
                .expect_err("invalid agent credential")
                .0,
            StatusCode::UNAUTHORIZED
        );
        headers.insert("x-fieldwork-agent-token", "secret-one".parse().unwrap());
        assert_eq!(
            require_agent_branch(&state, &headers, "branch-2")
                .expect_err("cross-branch credential")
                .0,
            StatusCode::FORBIDDEN
        );
    }
}
