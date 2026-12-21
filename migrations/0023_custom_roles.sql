CREATE TABLE custom_roles (
    space_id uuid NOT NULL REFERENCES spaces(id) ON DELETE CASCADE,
    id uuid NOT NULL,
    name text NOT NULL CHECK (char_length(name) BETWEEN 1 AND 60),
    scopes text[] NOT NULL,
    version integer NOT NULL DEFAULT 1,
    PRIMARY KEY(space_id,id),
    UNIQUE(space_id,name)
);
ALTER TABLE custom_roles ENABLE ROW LEVEL SECURITY;
CREATE POLICY epiccms_space ON custom_roles
    USING (space_id = nullif(current_setting('epiccms.space_id', true),'')::uuid)
    WITH CHECK (space_id = nullif(current_setting('epiccms.space_id', true),'')::uuid);
ALTER TABLE memberships ADD COLUMN custom_role_id uuid,
    ADD FOREIGN KEY (space_id,custom_role_id) REFERENCES custom_roles(space_id,id),
    ADD CHECK (custom_role_id IS NULL OR role='viewer');
