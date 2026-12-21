-- Existing pins passed the editorial gate when added.
ALTER TABLE campaign_items ADD COLUMN workflow_state text NOT NULL DEFAULT 'ready';
