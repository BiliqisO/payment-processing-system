use axum::{Router, routing::{post, get}};
use sqlx::PgPool;
use super::handlers::{initiate_payment, paystack_webhook, get_transaction, get_user_transactions, get_transactions};


pub fn create_router(db_pool: PgPool) -> Router {
    Router::new()
        .route("/pay", post(initiate_payment))
        .route("/webhook/paystack", post(paystack_webhook))
        .route("/transactions", get(get_transactions))
        .route("/transactions/{id}", get(get_transaction))
        .route("/transactions/user/{user_id}", get(get_user_transactions))
        .with_state(db_pool)
}