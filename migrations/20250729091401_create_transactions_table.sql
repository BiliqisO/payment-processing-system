-- Add migration script here
CREATE TABLE IF NOT EXISTS transactions (
    id UUID PRIMARY KEY,
    user_id UUID NOT NULL,
    amount DOUBLE PRECISION NOT NULL,
    status VARCHAR NOT NULL,
    gateway_ref TEXT,
    created_at TIMESTAMP NOT NULL
);
