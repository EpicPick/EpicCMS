-- Authentication and membership lookup precede tenant selection. The worker
-- uses the owner connection; HTTP uses a separate, non-owner role.
DO $$
DECLARE t text;
BEGIN
    FOREACH t IN ARRAY ARRAY[
        'folders','component_definitions','component_versions','content_items',
        'content_revisions','content_locales','publication_events','relations',
        'asset_folders','assets','webhooks','webhook_deliveries','outbox',
        'audit_events','idempotency_keys','publication_requests','redirects',
        'component_migrations','publication_schedules','content_templates',
        'editorial_events','editorial_receipts'
    ] LOOP
        EXECUTE format('ALTER TABLE %I ENABLE ROW LEVEL SECURITY', t);
        EXECUTE format($policy$
          CREATE POLICY epiccms_space ON %I
          USING (space_id = nullif(current_setting('epiccms.space_id', true),'')::uuid)
          WITH CHECK (space_id = nullif(current_setting('epiccms.space_id', true),'')::uuid)
        $policy$, t);
    END LOOP;
END $$;
CREATE POLICY global_audit_insert ON audit_events FOR INSERT WITH CHECK (space_id IS NULL);
