ALTER TABLE spaces
    ADD COLUMN editorial_steps jsonb NOT NULL DEFAULT '[]'::jsonb,
    ADD COLUMN editorial_version integer NOT NULL DEFAULT 0;

ALTER TABLE content_locales
    DROP CONSTRAINT content_locales_workflow_state_check,
    ADD CONSTRAINT workflow_state_key CHECK (workflow_state ~ '^[a-z][a-z0-9_]{0,63}$');
