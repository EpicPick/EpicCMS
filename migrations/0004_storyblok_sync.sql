-- Only the importer can set this pointer. Ordinary edits leave it behind.
ALTER TABLE content_locales ADD COLUMN storyblok_revision_id uuid,
    ADD CONSTRAINT storyblok_revision_fk FOREIGN KEY (space_id, storyblok_revision_id)
        REFERENCES content_revisions(space_id, id);
