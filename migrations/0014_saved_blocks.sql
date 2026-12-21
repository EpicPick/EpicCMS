-- Blocks saved for reuse: full copies, or layouts (structure without the content).
-- Synchronised blocks are ordinary contents of type `shared_block`, not rows here.
CREATE TABLE saved_blocks (
    id          uuid PRIMARY KEY,
    space_id    uuid NOT NULL REFERENCES spaces(id) ON DELETE CASCADE,
    name        text NOT NULL CHECK (char_length(name) BETWEEN 1 AND 120),
    mode        text NOT NULL CHECK (mode IN ('copy', 'layout')),
    blocks      jsonb NOT NULL CHECK (jsonb_typeof(blocks) = 'array'),
    created_by  uuid,
    created_at  timestamptz NOT NULL DEFAULT now(),
    UNIQUE (space_id, id)
);
CREATE INDEX saved_blocks_space ON saved_blocks (space_id, name);

ALTER TABLE saved_blocks ENABLE ROW LEVEL SECURITY;
CREATE POLICY epiccms_space ON saved_blocks
    USING (space_id = nullif(current_setting('epiccms.space_id', true),'')::uuid)
    WITH CHECK (space_id = nullif(current_setting('epiccms.space_id', true),'')::uuid);
