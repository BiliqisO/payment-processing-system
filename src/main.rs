// payment-backend/src/main.rs
use std::net::SocketAddr;
use dotenvy::dotenv;
use std::env;
use sqlx::postgres::PgPoolOptions;
use sqlx::PgPool;
use tokio::net::TcpListener;
use axum::serve;

mod api;
mod services;
mod db;
mod config;
mod errors;
mod utils;

#[tokio::main]
async fn main() {
    dotenv().ok();
    let database_url = env::var("DATABASE_URL").expect("DATABASE_URL must be set");

    let db_pool: PgPool = PgPoolOptions::new()
        .max_connections(5)
        .connect(&database_url)
        .await
        .expect("Failed to create DB pool");

    sqlx::migrate!().run(&db_pool).await.expect("DB migration failed");

    let app = api::routes::create_router(db_pool.clone());

    let addr = SocketAddr::from(([127, 0, 0, 1], 8080));
    println!("🚀 Server running at http://{}", addr);

    let listener = TcpListener::bind(addr).await.unwrap();
    serve(listener, app).await.unwrap();
}
