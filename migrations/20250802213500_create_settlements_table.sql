-- Add settlement tracking table
CREATE TABLE IF NOT EXISTS settlements (
    id UUID PRIMARY KEY,
    settlement_id VARCHAR NOT NULL UNIQUE, -- Gateway settlement ID
    gateway VARCHAR NOT NULL, -- paystack, flutterwave, etc
    amount DOUBLE PRECISION NOT NULL,
    currency VARCHAR NOT NULL DEFAULT 'NGN',
    fee DOUBLE PRECISION NOT NULL DEFAULT 0.0,
    net_amount DOUBLE PRECISION NOT NULL,
    settlement_date TIMESTAMP NOT NULL,
    status VARCHAR NOT NULL, -- pending, settled, failed
    transaction_count INTEGER NOT NULL DEFAULT 0,
    created_at TIMESTAMP NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMP NOT NULL DEFAULT NOW()
);

-- Add settlement_ref to transactions table for linking (only if it doesn't exist)
DO $$ 
BEGIN 
    IF NOT EXISTS (SELECT 1 FROM information_schema.columns WHERE table_name='transactions' AND column_name='settlement_ref') THEN
        ALTER TABLE transactions ADD COLUMN settlement_ref VARCHAR;
    END IF;
END $$;

-- Create indexes for faster lookups (only if they don't exist)
CREATE INDEX IF NOT EXISTS idx_settlements_gateway ON settlements(gateway);
CREATE INDEX IF NOT EXISTS idx_settlements_status ON settlements(status);
CREATE INDEX IF NOT EXISTS idx_settlements_date ON settlements(settlement_date);
CREATE INDEX IF NOT EXISTS idx_transactions_settlement_ref ON transactions(settlement_ref);