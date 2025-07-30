use axum::{Router, routing::post};
use sqlx::PgPool;
use super::handlers::{initiate_payment};


pub fn create_router(db_pool: PgPool) -> Router {
    Router::new()
        .route("/pay", post(initiate_payment))
        .with_state(db_pool)
}