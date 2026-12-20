-- Shop connected to a space (ADR-010): provider, store URL and Store API access key of
-- the sales channel. NULL: no shop. Only product references are stored in content.
ALTER TABLE spaces ADD COLUMN commerce jsonb;
