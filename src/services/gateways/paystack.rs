use serde::{Deserialize, Serialize};
use reqwest::Client;
use std::env;

#[derive(Serialize)]
struct PaystackInitRequest {
    email: String,
    amount: u32, // in kobo
}

#[derive(Deserialize, Debug)]
pub struct PaystackInitResponse {
    pub status: bool,
    pub message: String,
    pub data: Option<PaystackData>,
}

#[derive(Deserialize, Debug)]
pub struct PaystackData {
    pub authorization_url: String,
    pub access_code: String,
    pub reference: String,
}

pub async fn initiate_paystack_payment(
    email: &str,
    amount: f64,
) -> Result<PaystackInitResponse, reqwest::Error> {
    let token = env::var("PAYSTACK_SECRET_KEY").expect("PAYSTACK_SECRET_KEY not set");
    let client = Client::new();

    let payload = PaystackInitRequest {
        email: email.to_string(),
        amount: (amount * 100.0) as u32, // convert naira to kobo
    };

    let res = client
        .post("https://api.paystack.co/transaction/initialize")
        .bearer_auth(token)
        .json(&payload)
        .send()
        .await?
        .json::<PaystackInitResponse>()
        .await?;

    Ok(res)
}
