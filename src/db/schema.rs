// payment-backend/src/db/schema.rs
use sqlx::FromRow;
use uuid::Uuid;
use chrono::{NaiveDateTime};
use serde::Serialize;

#[derive(Debug, FromRow, Serialize)]
pub struct UserRow {
    pub id: Uuid,
    pub email: String,
    pub created_at: NaiveDateTime,
}

#[derive(Debug, FromRow, Serialize)]
pub struct WalletRow {
    pub id: Uuid,
    pub user_id: Uuid,
    pub balance: f64,
    pub currency: String,
    pub updated_at: NaiveDateTime,
}

#[derive(Debug, FromRow, Serialize)]
pub struct TransactionRow {
    pub id: Uuid,
    pub user_id: Uuid,
    pub amount: f64,
    pub status: String,
    pub gateway_ref: Option<String>,
    pub created_at: NaiveDateTime,
}
