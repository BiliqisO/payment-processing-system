// payment-backend/src/services/payment.rs
use crate::db::schema::TransactionRow;
use crate::services::gateways::paystack;
use chrono::Utc;
use sqlx::PgPool;
use uuid::Uuid;

pub async fn process_payment(
    db: &PgPool,
    user_id: Uuid,
    amount: f64,
    email: String,  
) -> Result<TransactionRow, String> {
   

    let response = paystack::initiate_paystack_payment(&email, amount)
        .await
        .map_err(|e| e.to_string())?;

    if let Some(data) = response.data {
        let tx = sqlx::query_as::<_, TransactionRow>(
            "INSERT INTO transactions (id, user_id, amount, status, gateway_ref, created_at) \
            VALUES ($1, $2, $3, $4, $5, $6) RETURNING *"
        )
        .bind(Uuid::new_v4())
        .bind(user_id)
        .bind(amount)
        .bind("pending")
        .bind(Some(data.reference))
        .bind(Utc::now().naive_utc())
        .fetch_one(db)
        .await
        .map_err(|e| e.to_string())?;

        Ok(tx)
    } else {
        Err("Paystack initialization failed".into())
    }
}

pub async fn get_transaction_by_id(
    db: &PgPool,
    transaction_id: Uuid,
) -> Result<TransactionRow, String> {
    sqlx::query_as::<_, TransactionRow>(
        "SELECT * FROM transactions WHERE id = $1"
    )
    .bind(transaction_id)
    .fetch_one(db)
    .await
    .map_err(|e| format!("Transaction not found: {}", e))
}

pub async fn get_transactions_by_user(
    db: &PgPool,
    user_id: Uuid,
    limit: Option<i64>,
    offset: Option<i64>,
) -> Result<Vec<TransactionRow>, String> {
    let limit = limit.unwrap_or(50);
    let offset = offset.unwrap_or(0);
    
    sqlx::query_as::<_, TransactionRow>(
        "SELECT * FROM transactions WHERE user_id = $1 ORDER BY created_at DESC LIMIT $2 OFFSET $3"
    )
    .bind(user_id)
    .bind(limit)
    .bind(offset)
    .fetch_all(db)
    .await
    .map_err(|e| format!("Failed to fetch transactions: {}", e))
}

pub async fn get_transactions_by_status(
    db: &PgPool,
    status: &str,
    limit: Option<i64>,
    offset: Option<i64>,
) -> Result<Vec<TransactionRow>, String> {
    let limit = limit.unwrap_or(50);
    let offset = offset.unwrap_or(0);
    
    sqlx::query_as::<_, TransactionRow>(
        "SELECT * FROM transactions WHERE status = $1 ORDER BY created_at DESC LIMIT $2 OFFSET $3"
    )
    .bind(status)
    .bind(limit)
    .bind(offset)
    .fetch_all(db)
    .await
    .map_err(|e| format!("Failed to fetch transactions: {}", e))
}

pub async fn get_all_transactions(
    db: &PgPool,
    limit: Option<i64>,
    offset: Option<i64>,
) -> Result<Vec<TransactionRow>, String> {
    let limit = limit.unwrap_or(50);
    let offset = offset.unwrap_or(0);
    
    sqlx::query_as::<_, TransactionRow>(
        "SELECT * FROM transactions ORDER BY created_at DESC LIMIT $1 OFFSET $2"
    )
    .bind(limit)
    .bind(offset)
    .fetch_all(db)
    .await
    .map_err(|e| format!("Failed to fetch transactions: {}", e))
}