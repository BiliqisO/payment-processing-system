use axum::{Router, routing::post};
use sqlx::PgPool;
use super::handlers::{initiate_payment, paystack_webhook};


pub fn create_router(db_pool: PgPool) -> Router {
    Router::new()
        .route("/pay", post(initiate_payment))
        .route("/webhook/paystack", post(paystack_webhook))
        .with_state(db_pool)
}