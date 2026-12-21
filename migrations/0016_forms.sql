-- Answers sent by visitors to the forms of published pages. The questions are copied with
-- the answers: a later change of the form never changes what was received.
CREATE TABLE form_submissions (
    id          uuid PRIMARY KEY,
    space_id    uuid NOT NULL REFERENCES spaces(id) ON DELETE CASCADE,
    item_id     uuid NOT NULL,
    block_id    uuid NOT NULL,
    form        text NOT NULL,
    path        text NOT NULL,
    locale      text NOT NULL,
    answers     jsonb NOT NULL,
    read_at     timestamptz,
    created_at  timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX form_submissions_list ON form_submissions (space_id, block_id, created_at DESC, id DESC);
CREATE INDEX form_submissions_age ON form_submissions (created_at);

ALTER TABLE form_submissions ENABLE ROW LEVEL SECURITY;
CREATE POLICY epiccms_space ON form_submissions
    USING (space_id = nullif(current_setting('epiccms.space_id', true),'')::uuid)
    WITH CHECK (space_id = nullif(current_setting('epiccms.space_id', true),'')::uuid);
