-- A/B tests: settings and anonymous totals. The variants themselves are in the content.
CREATE TABLE experiments (
    space_id    uuid NOT NULL REFERENCES spaces(id) ON DELETE CASCADE,
    -- id of the `experiment` block
    id          uuid NOT NULL,
    item_id     uuid NOT NULL,
    name        text NOT NULL CHECK (char_length(name) BETWEEN 1 AND 120),
    goal        text NOT NULL CHECK (goal IN ('click', 'form', 'cart', 'order')),
    -- percentage of visitors who see B
    share       integer NOT NULL DEFAULT 50 CHECK (share BETWEEN 1 AND 99),
    status      text NOT NULL DEFAULT 'draft' CHECK (status IN ('draft', 'running', 'paused', 'ended')),
    winner      text CHECK (winner IN ('a', 'b')),
    note        text NOT NULL DEFAULT '' CHECK (char_length(note) <= 1000),
    -- grows each time the split or the goal changes: periods are compared separately
    phase       integer NOT NULL DEFAULT 1,
    started_at  timestamptz,
    ended_at    timestamptz,
    created_at  timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (space_id, id),
    FOREIGN KEY (space_id, item_id) REFERENCES content_items(space_id, id) ON DELETE CASCADE,
    CHECK ((status = 'ended') = (winner IS NOT NULL))
);

-- Totals only: no visitor identifier, no address.
CREATE TABLE experiment_counts (
    space_id       uuid NOT NULL,
    experiment_id  uuid NOT NULL,
    phase          integer NOT NULL,
    day            date NOT NULL DEFAULT current_date,
    variant        text NOT NULL CHECK (variant IN ('a', 'b')),
    views          bigint NOT NULL DEFAULT 0,
    goals          bigint NOT NULL DEFAULT 0,
    value          double precision NOT NULL DEFAULT 0,
    value_sq       double precision NOT NULL DEFAULT 0,
    PRIMARY KEY (space_id, experiment_id, phase, day, variant),
    FOREIGN KEY (space_id, experiment_id) REFERENCES experiments(space_id, id) ON DELETE CASCADE
);

DO $$
DECLARE t text;
BEGIN
    FOREACH t IN ARRAY ARRAY['experiments', 'experiment_counts'] LOOP
        EXECUTE format('ALTER TABLE %I ENABLE ROW LEVEL SECURITY', t);
        EXECUTE format($policy$
          CREATE POLICY epiccms_space ON %I
          USING (space_id = nullif(current_setting('epiccms.space_id', true),'')::uuid)
          WITH CHECK (space_id = nullif(current_setting('epiccms.space_id', true),'')::uuid)
        $policy$, t);
    END LOOP;
END $$;
