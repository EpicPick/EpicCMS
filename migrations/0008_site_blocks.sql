-- NULL means unknown; an empty object declares no block renderers.
ALTER TABLE spaces ADD COLUMN site_blocks jsonb
    CHECK (site_blocks IS NULL OR jsonb_typeof(site_blocks) = 'object');
