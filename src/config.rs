// payment-backend/src/config.rs
use std::env;

pub struct AppConfig {
    pub paystack_secret_key: String,
    pub database_url: String,
}

impl AppConfig {
    pub fn from_env() -> Self {
        Self {
            paystack_secret_key: env::var("PAYSTACK_SECRET_KEY").expect("PAYSTACK_SECRET_KEY not set"),
            database_url: env::var("DATABASE_URL").expect("DATABASE_URL not set"),
        }
    }
}