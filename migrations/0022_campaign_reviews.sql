ALTER TABLE review_links ADD COLUMN campaign_id uuid,
    ADD COLUMN group_id uuid,
    ADD FOREIGN KEY (space_id,campaign_id) REFERENCES campaigns(space_id,id) ON DELETE CASCADE,
    ADD FOREIGN KEY (space_id,group_id) REFERENCES review_links(space_id,id) ON DELETE CASCADE,
    ADD CHECK ((campaign_id IS NULL) = (group_id IS NULL));
CREATE INDEX review_groups ON review_links(space_id,campaign_id,group_id);
ALTER TABLE preview_sessions ADD COLUMN review_link_id uuid,
    ADD FOREIGN KEY (space_id,review_link_id) REFERENCES review_links(space_id,id) ON DELETE CASCADE;
