use crate::db::schema::{SettlementRow, TransactionRow};
use chrono::{Utc, NaiveDateTime};
use sqlx::PgPool;
use uuid::Uuid;
use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize)]
pub struct CreateSettlementRequest {
    pub settlement_id: String,
    pub gateway: String,
    pub amount: f64,
    pub currency: String,
    pub fee: f64,
    pub settlement_date: NaiveDateTime,
    pub transaction_refs: Vec<String>, // Gateway references of transactions in this settlement
}

#[derive(Debug, Serialize)]
pub struct SettlementSummary {
    pub settlement: SettlementRow,
    pub transactions: Vec<TransactionRow>,
    pub reconciliation_status: ReconciliationStatus,
}

#[derive(Debug, Serialize)]
pub struct ReconciliationStatus {
    pub is_reconciled: bool,
    pub expected_amount: f64,
    pub actual_amount: f64,
    pub variance: f64,
    pub transaction_count: i32,
    pub issues: Vec<String>,
}

pub async fn create_settlement(
    db: &PgPool,
    request: CreateSettlementRequest,
) -> Result<SettlementRow, String> {
    let net_amount = request.amount - request.fee;
    let settlement_id = Uuid::new_v4();
    
    let settlement = sqlx::query_as::<_, SettlementRow>(
        "INSERT INTO settlements (id, settlement_id, gateway, amount, currency, fee, net_amount, settlement_date, status, transaction_count, created_at, updated_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12) RETURNING *"
    )
    .bind(settlement_id)
    .bind(&request.settlement_id)
    .bind(&request.gateway)
    .bind(request.amount)
    .bind(&request.currency)
    .bind(request.fee)
    .bind(net_amount)
    .bind(request.settlement_date)
    .bind("pending")
    .bind(request.transaction_refs.len() as i32)
    .bind(Utc::now().naive_utc())
    .bind(Utc::now().naive_utc())
    .fetch_one(db)
    .await
    .map_err(|e| format!("Failed to create settlement: {}", e))?;

    // Link transactions to this settlement
    for gateway_ref in &request.transaction_refs {
        sqlx::query(
            "UPDATE transactions SET settlement_ref = $1 WHERE gateway_ref = $2"
        )
        .bind(&request.settlement_id)
        .bind(gateway_ref)
        .execute(db)
        .await
        .map_err(|e| format!("Failed to link transaction {}: {}", gateway_ref, e))?;
    }

    Ok(settlement)
}

pub async fn get_settlement_by_id(
    db: &PgPool,
    settlement_id: &str,
) -> Result<SettlementRow, String> {
    sqlx::query_as::<_, SettlementRow>(
        "SELECT * FROM settlements WHERE settlement_id = $1"
    )
    .bind(settlement_id)
    .fetch_one(db)
    .await
    .map_err(|e| format!("Settlement not found: {}", e))
}

pub async fn get_settlements(
    db: &PgPool,
    gateway: Option<&str>,
    status: Option<&str>,
    limit: Option<i64>,
    offset: Option<i64>,
) -> Result<Vec<SettlementRow>, String> {
    let limit = limit.unwrap_or(50);
    let offset = offset.unwrap_or(0);

    let query = match (gateway, status) {
        (Some(g), Some(s)) => {
            sqlx::query_as::<_, SettlementRow>(
                "SELECT * FROM settlements WHERE gateway = $1 AND status = $2 ORDER BY settlement_date DESC LIMIT $3 OFFSET $4"
            )
            .bind(g)
            .bind(s)
            .bind(limit)
            .bind(offset)
        },
        (Some(g), None) => {
            sqlx::query_as::<_, SettlementRow>(
                "SELECT * FROM settlements WHERE gateway = $1 ORDER BY settlement_date DESC LIMIT $2 OFFSET $3"
            )
            .bind(g)
            .bind(limit)
            .bind(offset)
        },
        (None, Some(s)) => {
            sqlx::query_as::<_, SettlementRow>(
                "SELECT * FROM settlements WHERE status = $1 ORDER BY settlement_date DESC LIMIT $2 OFFSET $3"
            )
            .bind(s)
            .bind(limit)
            .bind(offset)
        },
        (None, None) => {
            sqlx::query_as::<_, SettlementRow>(
                "SELECT * FROM settlements ORDER BY settlement_date DESC LIMIT $1 OFFSET $2"
            )
            .bind(limit)
            .bind(offset)
        }
    };

    query
        .fetch_all(db)
        .await
        .map_err(|e| format!("Failed to fetch settlements: {}", e))
}

pub async fn reconcile_settlement(
    db: &PgPool,
    settlement_id: &str,
) -> Result<SettlementSummary, String> {
    // Get settlement details
    let settlement = get_settlement_by_id(db, settlement_id).await?;
    
    // Get all transactions in this settlement
    let transactions = sqlx::query_as::<_, TransactionRow>(
        "SELECT * FROM transactions WHERE settlement_ref = $1"
    )
    .bind(settlement_id)
    .fetch_all(db)
    .await
    .map_err(|e| format!("Failed to fetch settlement transactions: {}", e))?;

    // Calculate expected amounts from transactions
    let expected_amount: f64 = transactions
        .iter()
        .filter(|t| t.status == "completed")
        .map(|t| t.amount)
        .sum();
    
    let variance = settlement.amount - expected_amount;
    let is_reconciled = variance.abs() < 0.01; // Allow for small rounding differences
    
    let mut issues = Vec::new();
    
    // Check for discrepancies
    if !is_reconciled {
        issues.push(format!("Amount variance: Expected {}, Got {}, Difference: {}", 
                          expected_amount, settlement.amount, variance));
    }
    
    if transactions.len() as i32 != settlement.transaction_count {
        issues.push(format!("Transaction count mismatch: Expected {}, Found {}", 
                          settlement.transaction_count, transactions.len()));
    }

    // Check for missing transactions
    let pending_transactions: Vec<_> = transactions
        .iter()
        .filter(|t| t.status == "pending")
        .collect();
    
    if !pending_transactions.is_empty() {
        issues.push(format!("{} pending transactions in settlement", pending_transactions.len()));
    }

    let reconciliation_status = ReconciliationStatus {
        is_reconciled,
        expected_amount,
        actual_amount: settlement.amount,
        variance,
        transaction_count: transactions.len() as i32,
        issues,
    };

    // Update settlement status based on reconciliation
    let new_status = if is_reconciled { "settled" } else { "disputed" };
    
    sqlx::query(
        "UPDATE settlements SET status = $1, updated_at = $2 WHERE settlement_id = $3"
    )
    .bind(new_status)
    .bind(Utc::now().naive_utc())
    .bind(settlement_id)
    .execute(db)
    .await
    .map_err(|e| format!("Failed to update settlement status: {}", e))?;

    Ok(SettlementSummary {
        settlement,
        transactions,
        reconciliation_status,
    })
}

pub async fn update_settlement_status(
    db: &PgPool,
    settlement_id: &str,
    status: &str,
) -> Result<(), String> {
    sqlx::query(
        "UPDATE settlements SET status = $1, updated_at = $2 WHERE settlement_id = $3"
    )
    .bind(status)
    .bind(Utc::now().naive_utc())
    .bind(settlement_id)
    .execute(db)
    .await
    .map_err(|e| format!("Failed to update settlement status: {}", e))?;
    
    Ok(())
}