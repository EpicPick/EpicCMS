-- Page templates (pre-filled documents to start a content from) and space templates.
-- Templates are working data, not history: they can be edited and deleted.
CREATE TABLE content_templates (
    id            uuid PRIMARY KEY,
    space_id      uuid NOT NULL REFERENCES spaces(id) ON DELETE CASCADE,
    key           text NOT NULL CHECK (key ~ '^[a-z][a-z0-9_-]{0,63}$'),
    name          text NOT NULL CHECK (char_length(name) BETWEEN 1 AND 120),
    description   text CHECK (description IS NULL OR char_length(description) <= 500),
    category      text CHECK (category IS NULL OR char_length(category) BETWEEN 1 AND 60),
    content_type  text NOT NULL,
    document      jsonb NOT NULL,
    created_by    uuid,
    created_at    timestamptz NOT NULL DEFAULT now(),
    updated_at    timestamptz NOT NULL DEFAULT now(),
    UNIQUE (space_id, id),
    UNIQUE (space_id, key)
);

-- A space marked as template can be duplicated to start a new client project.
ALTER TABLE spaces ADD COLUMN is_template boolean NOT NULL DEFAULT false;
