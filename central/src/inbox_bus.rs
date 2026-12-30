use axum::http::StatusCode;
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use uuid::Uuid;

#[derive(Debug, Deserialize)]
pub(crate) struct Operation {
    pub operation_id: Uuid,
    pub branch_id: String,
    pub sequence: i64,
    pub operation_type: String,
    pub payload: serde_json::Value,
}

#[derive(Debug, Serialize)]
pub(crate) struct Receipt {
    pub operation_id: Uuid,
    pub outcome: &'static str,
    pub detail: String,
}

pub(crate) enum InboxCommand {
    ReceiveOperation {
        authenticated_branch: String,
        operation: Operation,
    },
}

pub(crate) enum InboxQuery {
    NextSequence { branch_id: String },
}

pub(crate) struct InboxBus {
    db: PgPool,
}

impl InboxBus {
    pub fn new(db: PgPool) -> Self {
        Self { db }
    }

    pub async fn query(&self, query: InboxQuery) -> Result<i64, (StatusCode, String)> {
        match query {
            InboxQuery::NextSequence { branch_id } => sqlx::query_scalar(
                "SELECT COALESCE(MAX(sequence), 0) + 1
                     FROM received_operations WHERE branch_id = $1",
            )
            .bind(branch_id)
            .fetch_one(&self.db)
            .await
            .map_err(internal),
        }
    }

    pub async fn command(&self, command: InboxCommand) -> Result<Receipt, (StatusCode, String)> {
        match command {
            InboxCommand::ReceiveOperation {
                authenticated_branch,
                operation,
            } => {
                self.receive_operation(authenticated_branch, operation)
                    .await
            }
        }
    }

    async fn receive_operation(
        &self,
        authenticated_branch: String,
        operation: Operation,
    ) -> Result<Receipt, (StatusCode, String)> {
        let provisioned: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM branches WHERE id = $1 AND provisioned = TRUE)",
        )
        .bind(&authenticated_branch)
        .fetch_one(&self.db)
        .await
        .map_err(internal)?;
        if !provisioned {
            return Err((StatusCode::GONE, "Branch is no longer registered".into()));
        }

        let mut tx = self.db.begin().await.map_err(internal)?;
        sqlx::query("SELECT pg_advisory_xact_lock(hashtext($1))")
            .bind(&authenticated_branch)
            .execute(&mut *tx)
            .await
            .map_err(internal)?;
        let previous = sqlx::query_as::<_, (String, String)>(
            "SELECT outcome, detail FROM received_operations WHERE operation_id = $1",
        )
        .bind(operation.operation_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(internal)?;
        if let Some((outcome, detail)) = previous {
            tx.commit().await.map_err(internal)?;
            return Ok(Receipt {
                operation_id: operation.operation_id,
                outcome: "duplicate",
                detail: if detail.is_empty() && outcome == "accepted" {
                    "applied".into()
                } else if detail.is_empty() {
                    outcome
                } else {
                    detail
                },
            });
        }

        let sequence_exists: bool = sqlx::query_scalar(
            "SELECT EXISTS(
                SELECT 1 FROM received_operations
                WHERE branch_id = $1 AND sequence = $2
            )",
        )
        .bind(&authenticated_branch)
        .bind(operation.sequence)
        .fetch_one(&mut *tx)
        .await
        .map_err(internal)?;
        if sequence_exists {
            return Err((
                StatusCode::CONFLICT,
                "Sequence already used by another operation".into(),
            ));
        }

        let detail = match operation.operation_type.as_str() {
            "work_order.created" => {
                let id = payload_uuid(&operation.payload, "work_order_id")?;
                let description = operation
                    .payload
                    .get("description")
                    .and_then(serde_json::Value::as_str)
                    .ok_or((
                        StatusCode::UNPROCESSABLE_ENTITY,
                        "missing description".into(),
                    ))?;
                sqlx::query(
                    "INSERT INTO work_orders (id, branch_id, description, source_sequence)
                     VALUES ($1, $2, $3, $4) ON CONFLICT (id) DO NOTHING",
                )
                .bind(id)
                .bind(&operation.branch_id)
                .bind(description)
                .bind(operation.sequence)
                .execute(&mut *tx)
                .await
                .map_err(internal)?;
                "applied"
            }
            "inventory.consumed" => {
                let consumption_id = payload_uuid(&operation.payload, "consumption_id")?;
                let item_id = payload_uuid(&operation.payload, "item_id")?;
                let quantity = operation
                    .payload
                    .get("quantity")
                    .and_then(serde_json::Value::as_i64)
                    .filter(|quantity| *quantity > 0)
                    .ok_or((
                        StatusCode::UNPROCESSABLE_ENTITY,
                        "quantity must be a positive integer".into(),
                    ))?;
                let item_exists: bool = sqlx::query_scalar(
                    "SELECT EXISTS(SELECT 1 FROM inventory_items WHERE id = $1)",
                )
                .bind(item_id)
                .fetch_one(&mut *tx)
                .await
                .map_err(internal)?;
                if !item_exists {
                    insert_rejected(&mut tx, &operation, "inventory item is unavailable").await?;
                    tx.commit().await.map_err(internal)?;
                    return Ok(Receipt {
                        operation_id: operation.operation_id,
                        outcome: "rejected",
                        detail: "inventory item is unavailable".into(),
                    });
                }
                let quota: i64 = sqlx::query_scalar(
                    "SELECT quota FROM branch_inventory_quotas
                     WHERE branch_id = $1 AND item_id = $2",
                )
                .bind(&authenticated_branch)
                .bind(item_id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(internal)?
                .unwrap_or(0);
                let consumed: i64 = sqlx::query_scalar(
                    "SELECT COALESCE(SUM(quantity), 0)::BIGINT
                     FROM inventory_consumptions WHERE branch_id = $1 AND item_id = $2",
                )
                .bind(&authenticated_branch)
                .bind(item_id)
                .fetch_one(&mut *tx)
                .await
                .map_err(internal)?;
                sqlx::query(
                    "INSERT INTO inventory_consumptions
                     (id, branch_id, item_id, quantity, source_sequence)
                     VALUES ($1,$2,$3,$4,$5)",
                )
                .bind(consumption_id)
                .bind(&authenticated_branch)
                .bind(item_id)
                .bind(quantity)
                .bind(operation.sequence)
                .execute(&mut *tx)
                .await
                .map_err(internal)?;
                if consumed.saturating_add(quantity) > quota {
                    "applied_over_quota"
                } else {
                    "applied"
                }
            }
            _ => {
                insert_rejected(&mut tx, &operation, "unsupported operation type").await?;
                tx.commit().await.map_err(internal)?;
                return Ok(Receipt {
                    operation_id: operation.operation_id,
                    outcome: "rejected",
                    detail: "unsupported operation type".into(),
                });
            }
        };

        sqlx::query(
            "INSERT INTO received_operations
             (operation_id, branch_id, sequence, operation_type, payload, outcome, detail)
             VALUES ($1,$2,$3,$4,$5,'accepted',$6)",
        )
        .bind(operation.operation_id)
        .bind(&operation.branch_id)
        .bind(operation.sequence)
        .bind(&operation.operation_type)
        .bind(&operation.payload)
        .bind(detail)
        .execute(&mut *tx)
        .await
        .map_err(internal)?;
        tx.commit().await.map_err(internal)?;
        Ok(Receipt {
            operation_id: operation.operation_id,
            outcome: "accepted",
            detail: detail.into(),
        })
    }
}

async fn insert_rejected(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    operation: &Operation,
    detail: &str,
) -> Result<(), (StatusCode, String)> {
    sqlx::query(
        "INSERT INTO received_operations
         (operation_id, branch_id, sequence, operation_type, payload, outcome, detail)
         VALUES ($1,$2,$3,$4,$5,'rejected',$6)",
    )
    .bind(operation.operation_id)
    .bind(&operation.branch_id)
    .bind(operation.sequence)
    .bind(&operation.operation_type)
    .bind(&operation.payload)
    .bind(detail)
    .execute(&mut **tx)
    .await
    .map_err(internal)?;
    Ok(())
}

fn payload_uuid(payload: &serde_json::Value, field: &str) -> Result<Uuid, (StatusCode, String)> {
    payload
        .get(field)
        .and_then(serde_json::Value::as_str)
        .and_then(|value| Uuid::parse_str(value).ok())
        .ok_or((
            StatusCode::UNPROCESSABLE_ENTITY,
            format!("missing or invalid {field}"),
        ))
}

fn internal(error: sqlx::Error) -> (StatusCode, String) {
    tracing::error!(%error, "inbox command failed");
    (StatusCode::INTERNAL_SERVER_ERROR, "internal error".into())
}
