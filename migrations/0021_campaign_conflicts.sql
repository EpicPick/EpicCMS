ALTER TABLE campaign_items ADD COLUMN base_revision integer,
    ADD COLUMN confirmed_head integer, ADD COLUMN confirmed_online integer;
UPDATE campaign_items ci SET base_revision=cl.published_version
FROM content_locales cl WHERE ci.space_id=cl.space_id AND ci.item_id=cl.item_id AND ci.locale=cl.locale;
