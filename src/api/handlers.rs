use axum::{Json, http::StatusCode, extract::{State, Path, Query}, http::HeaderMap, body::Bytes, response::IntoResponse};
use sqlx::PgPool;
use serde::{Deserialize, Serialize};
use serde_json;
use crate::services::gateways::paystack::initiate_paystack_payment;
use crate::services::payment::{get_transaction_by_id, get_transactions_by_user, get_transactions_by_status, get_all_transactions};
use crate::services::settlement::{create_settlement, get_settlement_by_id, get_settlements, reconcile_settlement, CreateSettlementRequest};
use uuid::Uuid;
use hmac::{Hmac, Mac};
use sha2::Sha512;
use std::env;
#[derive(Deserialize)]
pub struct PaymentRequest {
    pub user_id: String,
    pub email: String,
    pub amount: f64,
}

#[derive(Serialize)]
pub struct PaymentResponse {
    pub message: String,
    pub status: String,
    pub authorization_url: Option<String>,
    pub reference: Option<String>,
}


pub async fn initiate_payment(
    State(db_pool): State<PgPool>,
    Json(payload): Json<PaymentRequest>,
) -> Result<Json<PaymentResponse>, StatusCode> {
    println!("Initiating payment for user {} of amount {}", payload.user_id, payload.amount);
    let result = initiate_paystack_payment(&payload.email, payload.amount).await;
    println!("Payment initiation result: {:?}", result);
    match result {
        Ok(resp) if resp.status => {
            let (auth_url, reference) = if let Some(data) = &resp.data {
                // Save transaction to database
                let user_id = Uuid::parse_str(&payload.user_id)
                    .map_err(|_| StatusCode::BAD_REQUEST)?;
                
                let _transaction = sqlx::query(
                    "INSERT INTO transactions (id, user_id, amount, status, gateway_ref, created_at) 
                     VALUES ($1, $2, $3, $4, $5, $6)"
                )
                .bind(Uuid::new_v4())
                .bind(user_id)
                .bind(payload.amount)
                .bind("pending")
                .bind(&data.reference)
                .bind(chrono::Utc::now().naive_utc())
                .execute(&db_pool)
                .await
                .map_err(|e| {
                    println!("Failed to save transaction: {}", e);
                    StatusCode::INTERNAL_SERVER_ERROR
                })?;
                
                (Some(data.authorization_url.clone()), Some(data.reference.clone()))
            } else {
                (None, None)
            };
            
            Ok(Json(PaymentResponse {
                message: resp.message,
                status: "pending".to_string(),
                authorization_url: auth_url,
                reference,
            }))
        },
        Ok(resp) => {
            println!("Paystack failed: {}", resp.message);
            Err(StatusCode::BAD_REQUEST)
        },
        Err(e) => {
            println!("Request error: {:?}", e);
            Err(StatusCode::INTERNAL_SERVER_ERROR)
        },
    }
}

#[derive(Deserialize, Debug)]
pub struct PaystackWebhook {
    pub event: String,
    pub data: PaystackWebhookData,
}

#[derive(Deserialize, Debug)]
pub struct PaystackWebhookData {
    pub id: u64,
    pub domain: String,
    pub status: String,
    pub reference: String,
    pub amount: u64,
    pub message: Option<String>,
    pub gateway_response: String,
    pub paid_at: Option<String>,
    pub created_at: String,
    pub channel: String,
    pub currency: String,
    pub customer: PaystackCustomer,
}

#[derive(Deserialize, Debug)]
pub struct PaystackCustomer {
    pub id: u64,
    pub first_name: Option<String>,
    pub last_name: Option<String>,
    pub email: String,
    pub customer_code: String,
    pub phone: Option<String>,
}

pub async fn paystack_webhook(
    State(db_pool): State<PgPool>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<StatusCode, StatusCode> {
    // Verify webhook signature first
    if !verify_paystack_signature(&headers, &body) {
        println!("Invalid webhook signature");
        return Err(StatusCode::UNAUTHORIZED);
    }
    
    // Parse the JSON payload
    let payload: PaystackWebhook = serde_json::from_slice(&body)
        .map_err(|e| {
            println!("Failed to parse webhook payload: {}", e);
            StatusCode::BAD_REQUEST
        })?;
    
    println!("Verified webhook: {:?}", payload);
    
    // Handle different webhook events
    match payload.event.as_str() {
        "charge.success" => {
            println!("Payment successful for reference: {}", payload.data.reference);
            update_transaction_status(&db_pool, &payload.data.reference, "completed").await
                .map_err(|e| {
                    println!("Failed to update transaction: {}", e);
                    StatusCode::INTERNAL_SERVER_ERROR
                })?;
        },
        "charge.failed" => {
            println!("Payment failed for reference: {}", payload.data.reference);
            update_transaction_status(&db_pool, &payload.data.reference, "failed").await
                .map_err(|e| {
                    println!("Failed to update transaction: {}", e);
                    StatusCode::INTERNAL_SERVER_ERROR
                })?;
        },
        _ => {
            println!("Unhandled webhook event: {}", payload.event);
        }
    }
    
    Ok(StatusCode::OK)
}

async fn update_transaction_status(
    db: &PgPool,
    reference: &str,
    status: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE transactions SET status = $1 WHERE gateway_ref = $2"
    )
    .bind(status)
    .bind(reference)
    .execute(db)
    .await?;
    
    Ok(())
}

fn verify_paystack_signature(headers: &HeaderMap, body: &[u8]) -> bool {
    let signature = match headers.get("x-paystack-signature") {
        Some(sig) => match sig.to_str() {
            Ok(s) => s,
            Err(_) => return false,
        },_
        None => return false,
    };
    
    let secret = match env::var("PAYSTACK_SECRET_KEY") {
        Ok(s) => s,
        Err(_) => return false,
    };
    
    type HmacSha512 = Hmac<Sha512>;
    let mut mac = match HmacSha512::new_from_slice(secret.as_bytes()) {
        Ok(m) => m,
        Err(_) => return false,
    };
    
    mac.update(body);
    let expected = hex::encode(mac.finalize().into_bytes());
    
    signature == expected
}

#[derive(Deserialize)]
pub struct TransactionQueryParams {
    pub limit: Option<i64>,
    pub offset: Option<i64>,
    pub status: Option<String>,
}

pub async fn get_transaction(
    State(db_pool): State<PgPool>,
    Path(transaction_id): Path<String>,
) -> impl IntoResponse {
    let id = match Uuid::parse_str(&transaction_id) {
        Ok(id) => id,
        Err(_) => return StatusCode::BAD_REQUEST.into_response(),
    };
    
    match get_transaction_by_id(&db_pool, id).await {
        Ok(transaction) => Json(transaction).into_response(),
        Err(_) => StatusCode::NOT_FOUND.into_response(),
    }
}

pub async fn get_user_transactions(
    State(db_pool): State<PgPool>,
    Path(user_id): Path<String>,
    Query(params): Query<TransactionQueryParams>,
) -> impl IntoResponse {
    let id = match Uuid::parse_str(&user_id) {
        Ok(id) => id,
        Err(_) => return StatusCode::BAD_REQUEST.into_response(),
    };
    
    match get_transactions_by_user(&db_pool, id, params.limit, params.offset).await {
        Ok(transactions) => Json(transactions).into_response(),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

pub async fn get_transactions(
    State(db_pool): State<PgPool>,
    Query(params): Query<TransactionQueryParams>,
) -> impl IntoResponse {
    let result = if let Some(status) = params.status {
        get_transactions_by_status(&db_pool, &status, params.limit, params.offset).await
    } else {
        get_all_transactions(&db_pool, params.limit, params.offset).await
    };
    
    match result {
        Ok(transactions) => Json(transactions).into_response(),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

#[derive(Deserialize)]
pub struct SettlementQueryParams {
    pub gateway: Option<String>,
    pub status: Option<String>,
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

pub async fn create_settlement_handler(
    State(db_pool): State<PgPool>,
    Json(payload): Json<CreateSettlementRequest>,
) -> impl IntoResponse {
    match create_settlement(&db_pool, payload).await {
        Ok(settlement) => Json(settlement).into_response(),
        Err(e) => {
            println!("Failed to create settlement: {}", e);
            StatusCode::BAD_REQUEST.into_response()
        }
    }
}

pub async fn get_settlement_handler(
    State(db_pool): State<PgPool>,
    Path(settlement_id): Path<String>,
) -> impl IntoResponse {
    match get_settlement_by_id(&db_pool, &settlement_id).await {
        Ok(settlement) => Json(settlement).into_response(),
        Err(_) => StatusCode::NOT_FOUND.into_response(),
    }
}

pub async fn get_settlements_handler(
    State(db_pool): State<PgPool>,
    Query(params): Query<SettlementQueryParams>,
) -> impl IntoResponse {
    let gateway = params.gateway.as_deref();
    let status = params.status.as_deref();
    
    match get_settlements(&db_pool, gateway, status, params.limit, params.offset).await {
        Ok(settlements) => Json(settlements).into_response(),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

pub async fn reconcile_settlement_handler(
    State(db_pool): State<PgPool>,
    Path(settlement_id): Path<String>,
) -> impl IntoResponse {
    match reconcile_settlement(&db_pool, &settlement_id).await {
        Ok(summary) => Json(summary).into_response(),
        Err(e) => {
            println!("Failed to reconcile settlement: {}", e);
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}
