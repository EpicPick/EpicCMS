ALTER TABLE campaigns ALTER COLUMN starts_at DROP NOT NULL,
    ADD CHECK (starts_at IS NOT NULL OR status IN ('draft','failed'));
ALTER TABLE campaign_items ADD COLUMN preserved boolean NOT NULL DEFAULT false;
