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