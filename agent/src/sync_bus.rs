use sqlx::SqlitePool;

#[derive(Debug, Clone)]
pub(crate) struct PendingOperation {
    pub operation_id: String,
    pub sequence: i64,
    pub operation_type: String,
    pub payload: String,
}

pub(crate) enum SyncQuery {
    PendingOperations { limit: i64 },
}

pub(crate) enum SyncCommand {
    MarkSent {
        operation_id: String,
    },
    ConfirmOperation {
        operation_id: String,
    },
    RecordFailure {
        operation_id: String,
        message: String,
        rejected: bool,
    },
    RebasePending {
        central_next_sequence: i64,
    },
}

pub(crate) struct SyncBus {
    db: SqlitePool,
}

impl SyncBus {
    pub fn new(db: SqlitePool) -> Self {
        Self { db }
    }

    pub async fn query(&self, query: SyncQuery) -> Result<Vec<PendingOperation>, String> {
        match query {
            SyncQuery::PendingOperations { limit } => {
                sqlx::query_as::<_, (String, i64, String, String)>(
                    "SELECT operation_id, sequence, operation_type, payload
                     FROM outbox WHERE status IN ('pending','sending') ORDER BY sequence LIMIT ?",
                )
                .bind(limit.clamp(1, 200))
                .fetch_all(&self.db)
                .await
                .map(|rows| {
                    rows.into_iter()
                        .map(
                            |(operation_id, sequence, operation_type, payload)| PendingOperation {
                                operation_id,
                                sequence,
                                operation_type,
                                payload,
                            },
                        )
                        .collect()
                })
                .map_err(|error| error.to_string())
            }
        }
    }

    pub async fn command(&self, command: SyncCommand) -> Result<(), String> {
        match command {
            SyncCommand::MarkSent { operation_id } => {
                let mut tx = self.db.begin().await.map_err(|error| error.to_string())?;
                sqlx::query(
                    "UPDATE outbox SET status='sending', attempts=attempts+1,
                     last_attempt_at=CURRENT_TIMESTAMP
                     WHERE operation_id=? AND status IN ('pending','sending')",
                )
                .bind(&operation_id)
                .execute(&mut *tx)
                .await
                .map_err(|error| error.to_string())?;
                sqlx::query(
                    "UPDATE work_orders SET sync_status='sending'
                     WHERE id=(SELECT json_extract(payload,'$.work_order_id')
                               FROM outbox WHERE operation_id=?) AND sync_status<>'rejected'",
                )
                .bind(&operation_id)
                .execute(&mut *tx)
                .await
                .map_err(|error| error.to_string())?;
                tx.commit().await.map_err(|error| error.to_string())
            }
            SyncCommand::ConfirmOperation { operation_id } => {
                let mut tx = self.db.begin().await.map_err(|error| error.to_string())?;
                let updated = sqlx::query(
                    "UPDATE outbox SET status='confirmed', last_error=NULL
                     WHERE operation_id=? AND status IN ('pending','sending')",
                )
                .bind(&operation_id)
                .execute(&mut *tx)
                .await
                .map_err(|error| error.to_string())?;
                if updated.rows_affected() == 0 {
                    tx.commit().await.map_err(|error| error.to_string())?;
                    return Ok(());
                }
                sqlx::query(
                    "UPDATE work_orders SET sync_status='confirmed', sync_error=NULL
                     WHERE id=(SELECT json_extract(payload,'$.work_order_id')
                               FROM outbox WHERE operation_id=?)",
                )
                .bind(&operation_id)
                .execute(&mut *tx)
                .await
                .map_err(|error| error.to_string())?;
                sqlx::query(
                    "UPDATE inventory_consumptions SET sync_status='confirmed'
                     WHERE id=(SELECT json_extract(payload,'$.consumption_id')
                               FROM outbox WHERE operation_id=?)",
                )
                .bind(&operation_id)
                .execute(&mut *tx)
                .await
                .map_err(|error| error.to_string())?;
                sqlx::query(
                    "UPDATE inventory_cache SET consumed=consumed + COALESCE((
                        SELECT json_extract(outbox.payload,'$.quantity') FROM outbox
                        WHERE outbox.operation_id=?
                     ),0)
                     WHERE item_id=(SELECT json_extract(outbox.payload,'$.item_id')
                                    FROM outbox WHERE outbox.operation_id=?)",
                )
                .bind(&operation_id)
                .bind(&operation_id)
                .execute(&mut *tx)
                .await
                .map_err(|error| error.to_string())?;
                tx.commit().await.map_err(|error| error.to_string())
            }
            SyncCommand::RecordFailure {
                operation_id,
                message,
                rejected,
            } => {
                let mut tx = self.db.begin().await.map_err(|error| error.to_string())?;
                sqlx::query(
                    "UPDATE outbox SET status=CASE WHEN ? THEN 'rejected' ELSE 'pending' END,
                     last_error=? WHERE operation_id=?",
                )
                .bind(rejected)
                .bind(&message)
                .bind(&operation_id)
                .execute(&mut *tx)
                .await
                .map_err(|error| error.to_string())?;
                sqlx::query(
                    "UPDATE work_orders
                      SET sync_status=CASE WHEN ? THEN 'rejected' ELSE 'pending' END,
                         sync_error=?
                     WHERE id=(SELECT json_extract(payload,'$.work_order_id')
                               FROM outbox WHERE operation_id=?)",
                )
                .bind(rejected)
                .bind(&message)
                .bind(&operation_id)
                .execute(&mut *tx)
                .await
                .map_err(|error| error.to_string())?;
                if rejected {
                    let work_order_id: Option<String> = sqlx::query_scalar(
                        "SELECT json_extract(payload,'$.work_order_id')
                         FROM outbox WHERE operation_id=?",
                    )
                    .bind(&operation_id)
                    .fetch_optional(&mut *tx)
                    .await
                    .map_err(|error| error.to_string())?;
                    sqlx::query(
                        "INSERT OR IGNORE INTO notifications
                           (user_id,event_key,event_type,work_order_id,detail)
                         SELECT id, ?, 'work_order.sync_rejected', ?, ? FROM users",
                    )
                    .bind(format!("sync-rejected:{operation_id}"))
                    .bind(work_order_id)
                    .bind(&message)
                    .execute(&mut *tx)
                    .await
                    .map_err(|error| error.to_string())?;
                }
                tx.commit().await.map_err(|error| error.to_string())
            }
            SyncCommand::RebasePending {
                central_next_sequence,
            } => {
                if central_next_sequence <= 0 {
                    return Err("central next sequence must be positive".into());
                }
                let mut tx = self.db.begin().await.map_err(|error| error.to_string())?;
                let pending: Vec<String> = sqlx::query_scalar(
                    "SELECT operation_id FROM outbox
                     WHERE status='pending' ORDER BY sequence, created_at, operation_id",
                )
                .fetch_all(&mut *tx)
                .await
                .map_err(|error| error.to_string())?;
                if pending.is_empty() {
                    tx.commit().await.map_err(|error| error.to_string())?;
                    return Ok(());
                }
                let local_next: i64 = sqlx::query_scalar(
                    "SELECT COALESCE(MAX(sequence),0)+1 FROM outbox WHERE status<>'pending'",
                )
                .fetch_one(&mut *tx)
                .await
                .map_err(|error| error.to_string())?;
                let start = central_next_sequence.max(local_next);
                for (index, operation_id) in pending.iter().enumerate() {
                    let temporary_sequence = i64::MIN + index as i64;
                    sqlx::query("UPDATE outbox SET sequence=? WHERE operation_id=?")
                        .bind(temporary_sequence)
                        .bind(operation_id)
                        .execute(&mut *tx)
                        .await
                        .map_err(|error| error.to_string())?;
                }
                for (index, operation_id) in pending.iter().enumerate() {
                    let sequence = start
                        .checked_add(index as i64)
                        .ok_or_else(|| "local outbox sequence exhausted".to_owned())?;
                    sqlx::query(
                        "UPDATE outbox SET sequence=?, last_error=NULL WHERE operation_id=?",
                    )
                    .bind(sequence)
                    .bind(operation_id)
                    .execute(&mut *tx)
                    .await
                    .map_err(|error| error.to_string())?;
                }
                tx.commit().await.map_err(|error| error.to_string())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqlx::sqlite::SqlitePoolOptions;

    async fn test_bus() -> SyncBus {
        let db = SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .expect("open in-memory SQLite");
        sqlx::query(
            "CREATE TABLE outbox (
                operation_id TEXT PRIMARY KEY,
                sequence INTEGER NOT NULL UNIQUE,
                operation_type TEXT NOT NULL,
                payload TEXT NOT NULL,
                status TEXT NOT NULL,
                 attempts INTEGER NOT NULL DEFAULT 0,
                 last_error TEXT,
                 last_attempt_at TEXT,
                created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
            )",
        )
        .execute(&db)
        .await
        .expect("create outbox");
        sqlx::query(
            "CREATE TABLE work_orders (id TEXT PRIMARY KEY, sync_status TEXT, sync_error TEXT)",
        )
        .execute(&db)
        .await
        .expect("create work orders");
        sqlx::query(
            "CREATE TABLE inventory_consumptions (
                id TEXT PRIMARY KEY, item_id TEXT, quantity INTEGER, sync_status TEXT
            )",
        )
        .execute(&db)
        .await
        .expect("create local inventory consumptions");
        sqlx::query(
            "CREATE TABLE inventory_cache (
                item_id TEXT PRIMARY KEY, consumed INTEGER NOT NULL
            )",
        )
        .execute(&db)
        .await
        .expect("create inventory cache");
        for (operation_id, sequence, status) in [
            ("confirmed", 1, "confirmed"),
            ("pending-a", 2, "pending"),
            ("pending-b", 3, "pending"),
        ] {
            sqlx::query(
                "INSERT INTO outbox (operation_id,sequence,operation_type,payload,status)
                 VALUES (?,?,'work_order.created','{}',?)",
            )
            .bind(operation_id)
            .bind(sequence)
            .bind(status)
            .execute(&db)
            .await
            .expect("insert outbox row");
        }
        SyncBus::new(db)
    }

    #[tokio::test]
    async fn duplicate_receipt_confirmation_updates_local_projection_once() {
        let bus = test_bus().await;
        sqlx::query(
            "UPDATE outbox SET payload=? WHERE operation_id='pending-a'",
        )
        .bind(r#"{"work_order_id":"order-a","consumption_id":"consumption-a","item_id":"item-a","quantity":4}"#)
        .execute(&bus.db)
        .await
        .expect("attach operation projection IDs");
        sqlx::query("INSERT INTO work_orders (id,sync_status) VALUES ('order-a','pending')")
            .execute(&bus.db)
            .await
            .expect("seed work order");
        sqlx::query(
            "INSERT INTO inventory_consumptions (id,item_id,quantity,sync_status)
             VALUES ('consumption-a','item-a',4,'pending')",
        )
        .execute(&bus.db)
        .await
        .expect("seed local consumption");
        sqlx::query("INSERT INTO inventory_cache (item_id,consumed) VALUES ('item-a',0)")
            .execute(&bus.db)
            .await
            .expect("seed inventory cache");

        bus.command(SyncCommand::MarkSent {
            operation_id: "pending-a".into(),
        })
        .await
        .expect("record send attempt");
        for _ in 0..2 {
            bus.command(SyncCommand::ConfirmOperation {
                operation_id: "pending-a".into(),
            })
            .await
            .expect("confirm operation");
        }

        let (status, attempts): (String, i64) =
            sqlx::query_as("SELECT status,attempts FROM outbox WHERE operation_id='pending-a'")
                .fetch_one(&bus.db)
                .await
                .expect("read outbox confirmation");
        let (order_status, consumed, consumption_status): (String, i64, String) = sqlx::query_as(
            "SELECT w.sync_status,i.consumed,c.sync_status
                 FROM work_orders w, inventory_cache i, inventory_consumptions c
                 WHERE w.id='order-a' AND i.item_id='item-a' AND c.id='consumption-a'",
        )
        .fetch_one(&bus.db)
        .await
        .expect("read local projections");
        assert_eq!((status.as_str(), attempts), ("confirmed", 1));
        assert_eq!(order_status, "confirmed");
        assert_eq!(consumed, 4);
        assert_eq!(consumption_status, "confirmed");
    }

    #[tokio::test]
    async fn rebase_query_and_command_keep_pending_order_and_confirmed_rows() {
        let bus = test_bus().await;
        bus.command(SyncCommand::RebasePending {
            central_next_sequence: 8,
        })
        .await
        .expect("re-sequence pending operations");

        let pending = bus
            .query(SyncQuery::PendingOperations { limit: 50 })
            .await
            .expect("read pending operations");
        assert_eq!(
            pending
                .iter()
                .map(|operation| (operation.operation_id.as_str(), operation.sequence))
                .collect::<Vec<_>>(),
            vec![("pending-a", 8), ("pending-b", 9)]
        );
        let confirmed_sequence: i64 =
            sqlx::query_scalar("SELECT sequence FROM outbox WHERE operation_id='confirmed'")
                .fetch_one(&bus.db)
                .await
                .expect("read confirmed sequence");
        assert_eq!(confirmed_sequence, 1);
    }

    #[tokio::test]
    async fn rebase_uses_sequences_after_local_terminal_rows() {
        let bus = test_bus().await;
        bus.command(SyncCommand::RebasePending {
            central_next_sequence: 2,
        })
        .await
        .expect("re-sequence pending operations");
        let pending = bus
            .query(SyncQuery::PendingOperations { limit: 50 })
            .await
            .expect("read pending operations");
        assert_eq!(
            pending
                .iter()
                .map(|operation| operation.sequence)
                .collect::<Vec<_>>(),
            vec![2, 3]
        );
    }
}
