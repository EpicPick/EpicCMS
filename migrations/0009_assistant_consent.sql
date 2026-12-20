-- Explicit agreement, per space, to send editorial content to the configured model
-- (Epic, rewrite, SEO and translation suggestions). NULL: nothing is sent.
ALTER TABLE spaces
    ADD COLUMN assistant_consent_at timestamptz,
    ADD COLUMN assistant_consent_by uuid;

-- Daily assistant quota: counts recent assistant requests per person.
CREATE INDEX audit_events_assistant_actor_idx ON audit_events (actor_id, created_at)
    WHERE action IN ('assistant.chat', 'assistant.proposed');
