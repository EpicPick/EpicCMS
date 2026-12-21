-- A campaign publishes exact revisions of several contents together, then puts back
-- what was online before.
CREATE TABLE campaigns (
    id          uuid PRIMARY KEY,
    space_id    uuid NOT NULL REFERENCES spaces(id) ON DELETE CASCADE,
    name        text NOT NULL CHECK (char_length(name) BETWEEN 1 AND 120),
    starts_at   timestamptz NOT NULL,
    ends_at     timestamptz,
    status      text NOT NULL DEFAULT 'draft' CHECK (status IN ('draft', 'scheduled', 'live', 'ended', 'failed')),
    failure     text,
    -- publisher whose rights are checked again when the campaign starts
    user_id     uuid REFERENCES users(id),
    created_at  timestamptz NOT NULL DEFAULT now(),
    UNIQUE (space_id, id),
    CHECK (ends_at IS NULL OR ends_at > starts_at)
);
CREATE INDEX campaigns_start ON campaigns (starts_at) WHERE status = 'scheduled';
CREATE INDEX campaigns_end ON campaigns (ends_at) WHERE status = 'live';

CREATE TABLE campaign_items (
    campaign_id        uuid NOT NULL,
    space_id           uuid NOT NULL,
    item_id            uuid NOT NULL,
    locale             text NOT NULL,
    revision           integer NOT NULL,
    -- online before the start; NULL: the content was not published
    previous_revision  integer,
    PRIMARY KEY (campaign_id, item_id, locale),
    FOREIGN KEY (space_id, campaign_id) REFERENCES campaigns(space_id, id) ON DELETE CASCADE,
    FOREIGN KEY (space_id, item_id) REFERENCES content_items(space_id, id) ON DELETE CASCADE,
    FOREIGN KEY (item_id, locale, revision) REFERENCES content_revisions(item_id, locale, revision_number)
);
CREATE INDEX campaign_items_content ON campaign_items (space_id, item_id, locale);

-- A preview session can show a page as it will be during a campaign.
ALTER TABLE preview_sessions ADD COLUMN campaign_id uuid REFERENCES campaigns(id) ON DELETE CASCADE;

DO $$
DECLARE t text;
BEGIN
    FOREACH t IN ARRAY ARRAY['campaigns', 'campaign_items'] LOOP
        EXECUTE format('ALTER TABLE %I ENABLE ROW LEVEL SECURITY', t);
        EXECUTE format($policy$
          CREATE POLICY epiccms_space ON %I
          USING (space_id = nullif(current_setting('epiccms.space_id', true),'')::uuid)
          WITH CHECK (space_id = nullif(current_setting('epiccms.space_id', true),'')::uuid)
        $policy$, t);
    END LOOP;
END $$;
