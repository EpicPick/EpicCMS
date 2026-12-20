-- Append-only editorial timeline. Assignments survive a new revision, decisions name it.
CREATE TABLE editorial_events (
    id uuid PRIMARY KEY,
    space_id uuid NOT NULL,
    item_id uuid NOT NULL,
    locale text NOT NULL,
    revision integer NOT NULL,
    author_id uuid NOT NULL REFERENCES users(id),
    kind text NOT NULL CHECK (kind IN ('comment','assign','correction','resolved','transition')),
    message text NOT NULL CHECK (length(message) <= 2000),
    recipient_id uuid REFERENCES users(id),
    created_at timestamptz NOT NULL DEFAULT now(),
    FOREIGN KEY (space_id,item_id) REFERENCES content_items(space_id,id),
    FOREIGN KEY (item_id,locale,revision) REFERENCES content_revisions(item_id,locale,revision_number)
);
CREATE INDEX editorial_thread ON editorial_events(space_id,item_id,locale,created_at DESC,id DESC);
CREATE INDEX editorial_inbox ON editorial_events(space_id,recipient_id,created_at DESC) WHERE recipient_id IS NOT NULL;
CREATE TABLE editorial_receipts (
    space_id uuid NOT NULL REFERENCES spaces(id),
    user_id uuid NOT NULL REFERENCES users(id),
    event_id uuid NOT NULL REFERENCES editorial_events(id),
    PRIMARY KEY(space_id,user_id,event_id)
);
