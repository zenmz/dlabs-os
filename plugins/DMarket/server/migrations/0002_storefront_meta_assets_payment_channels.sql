-- Storefront metadata is optional and hashed only when present, so these columns stay NULL for v1 rows.
ALTER TABLE dmarket_catalog_products ADD COLUMN category TEXT;
ALTER TABLE dmarket_catalog_products ADD COLUMN tagline TEXT;
ALTER TABLE dmarket_catalog_products ADD COLUMN icon TEXT;
ALTER TABLE dmarket_catalog_products ADD COLUMN bundle_items TEXT;
ALTER TABLE dmarket_catalog_products ADD COLUMN screenshots TEXT;
ALTER TABLE dmarket_catalog_products ADD COLUMN assets TEXT;

ALTER TABLE dmarket_catalog_offers ADD COLUMN original_amount_minor INTEGER;
ALTER TABLE dmarket_catalog_offers ADD COLUMN payment_channels TEXT;
