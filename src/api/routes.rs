use axum::{Router, routing::{post, get}};
use sqlx::PgPool;
use super::handlers::{initiate_payment, paystack_webhook, get_transaction, get_user_transactions, get_transactions, create_settlement_handler, get_settlement_handler, get_settlements_handler, reconcile_settlement_handler};


pub fn create_router(db_pool: PgPool) -> Router {
    Router::new()
        .route("/pay", post(initiate_payment))
        .route("/webhook/paystack", post(paystack_webhook))
        .route("/transactions", get(get_transactions))
        .route("/transactions/{id}", get(get_transaction))
        .route("/transactions/user/{user_id}", get(get_user_transactions))
        .route("/settlements", post(create_settlement_handler))
        .route("/settlements", get(get_settlements_handler))
        .route("/settlements/{settlement_id}", get(get_settlement_handler))
        .route("/settlements/{settlement_id}/reconcile", post(reconcile_settlement_handler))
        .with_state(db_pool)
}