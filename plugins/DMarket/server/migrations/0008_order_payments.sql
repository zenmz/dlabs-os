-- One order may be paid in several transfers; the seller approves once the signed offer's amount is covered.
CREATE TABLE IF NOT EXISTS dmarket_order_payments (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    order_id TEXT NOT NULL,
    amount_minor INTEGER NOT NULL,
    transfer_reference TEXT,
    payment_channel TEXT,
    proof_blob_id TEXT,
    reported_at INTEGER NOT NULL,
    created_at TEXT
);
CREATE INDEX IF NOT EXISTS idx_dmarket_order_payments ON dmarket_order_payments (order_id);
