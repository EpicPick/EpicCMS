CREATE TABLE publication_schedules (
    id uuid PRIMARY KEY,
    space_id uuid NOT NULL,
    item_id uuid NOT NULL,
    locale text NOT NULL,
    revision integer NOT NULL,
    publish_at timestamptz NOT NULL,
    user_id uuid NOT NULL REFERENCES users(id),
    failure text,
    UNIQUE (space_id, item_id, locale),
    FOREIGN KEY (space_id, item_id) REFERENCES content_items(space_id, id) ON DELETE CASCADE,
    FOREIGN KEY (item_id, locale, revision) REFERENCES content_revisions(item_id, locale, revision_number)
);
CREATE INDEX publication_due ON publication_schedules(publish_at) WHERE failure IS NULL;
