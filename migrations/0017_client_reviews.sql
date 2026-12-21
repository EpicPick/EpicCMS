-- Links letting a client read one draft, comment on it and give an answer, without account.
-- Looked up by token before a tenant is selected, like preview_sessions: no RLS here.
CREATE TABLE review_links (
    id                uuid PRIMARY KEY,
    space_id          uuid NOT NULL REFERENCES spaces(id) ON DELETE CASCADE,
    item_id           uuid NOT NULL,
    locale            text NOT NULL,
    label             text NOT NULL CHECK (char_length(label) BETWEEN 1 AND 120),
    token_hash        bytea NOT NULL UNIQUE,
    created_by        uuid REFERENCES users(id),
    created_at        timestamptz NOT NULL DEFAULT now(),
    expires_at        timestamptz NOT NULL,
    decision          text CHECK (decision IN ('approved', 'changes')),
    decided_by        text,
    decided_revision  integer,
    decided_at        timestamptz,
    UNIQUE (space_id, id),
    FOREIGN KEY (space_id, item_id) REFERENCES content_items(space_id, id) ON DELETE CASCADE
);
CREATE INDEX review_links_content ON review_links (space_id, item_id, locale);

CREATE TABLE review_comments (
    id           uuid PRIMARY KEY,
    space_id     uuid NOT NULL,
    link_id      uuid NOT NULL,
    block_id     uuid,
    author       text NOT NULL CHECK (char_length(author) BETWEEN 1 AND 80),
    message      text NOT NULL CHECK (char_length(message) BETWEEN 1 AND 2000),
    revision     integer NOT NULL,
    created_at   timestamptz NOT NULL DEFAULT now(),
    resolved_at  timestamptz,
    FOREIGN KEY (space_id, link_id) REFERENCES review_links(space_id, id) ON DELETE CASCADE
);
CREATE INDEX review_comments_link ON review_comments (link_id, created_at);

ALTER TABLE review_comments ENABLE ROW LEVEL SECURITY;
CREATE POLICY epiccms_space ON review_comments
    USING (space_id = nullif(current_setting('epiccms.space_id', true),'')::uuid)
    WITH CHECK (space_id = nullif(current_setting('epiccms.space_id', true),'')::uuid);
