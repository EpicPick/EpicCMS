-- NULL means pending for eligible images. Existing uploads are picked up too.
ALTER TABLE assets
    ADD COLUMN variants jsonb,
    ADD COLUMN variant_lease uuid,
    ADD COLUMN variant_retry_at timestamptz;

CREATE INDEX assets_variants_pending ON assets (variant_retry_at NULLS FIRST, created_at)
    WHERE status='ready' AND mime IN ('image/jpeg','image/png') AND variants IS NULL;
