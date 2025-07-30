use axum::{Json, http::StatusCode, extract::State,};
use sqlx::PgPool;
use serde::{Deserialize, Serialize};
use crate::services::gateways::paystack::initiate_paystack_payment;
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
