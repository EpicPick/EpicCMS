-- Component library organisation: folder (category), icon and search tags.
-- Metadata of a definition, not of a schema version. Non-destructive.
ALTER TABLE component_definitions
    ADD COLUMN category text CHECK (category IS NULL OR char_length(category) BETWEEN 1 AND 60),
    ADD COLUMN icon text CHECK (icon IS NULL OR icon ~ '^[a-z][a-z0-9_-]{0,31}$'),
    ADD COLUMN tags text[] NOT NULL DEFAULT '{}';

CREATE INDEX component_definitions_category ON component_definitions (space_id, category);
