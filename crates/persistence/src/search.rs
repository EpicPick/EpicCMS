use sqlx::{FromRow, PgPool};
use uuid::Uuid;

#[derive(FromRow)]
pub struct Hit {
    pub kind: String,
    pub id: Uuid,
    pub title: String,
    pub detail: String,
    pub locale: Option<String>,
    pub block_id: Option<String>,
    pub campaign_id: Option<Uuid>,
}

/// Search only current heads. Literal substring matching keeps punctuation in paths and filenames.
pub async fn find(
    db: &PgPool,
    space: Uuid,
    q: &str,
    content: bool,
    assets: bool,
    schemas: bool,
) -> Result<Vec<Hit>, sqlx::Error> {
    sqlx::query_as(r#"
    WITH heads AS (
        SELECT l.item_id,l.locale,l.path,l.draft_revision_id AS revision_id,NULL::uuid AS campaign_id,'' AS suffix
        FROM content_locales l WHERE $3 AND l.space_id=$1 AND NOT l.archived
        UNION ALL
        SELECT l.item_id,l.locale,l.path,r.id,c.id,' · '||c.name
        FROM campaign_items ci
        JOIN campaigns c ON c.space_id=ci.space_id AND c.id=ci.campaign_id
        JOIN content_locales l ON l.space_id=ci.space_id AND l.item_id=ci.item_id AND l.locale=ci.locale
        JOIN content_revisions r ON r.space_id=ci.space_id AND r.item_id=ci.item_id AND r.locale=ci.locale AND r.revision_number=ci.revision
        WHERE $3 AND ci.space_id=$1 AND NOT l.archived AND c.status='draft'
    ), hits AS (
        (SELECT 'content' AS kind,i.id,i.name AS title,h.path||h.suffix AS detail,h.locale,
            b.value->>'id' AS block_id,h.campaign_id
         FROM heads h JOIN content_items i ON i.id=h.item_id AND i.space_id=$1
         JOIN content_revisions r ON r.id=h.revision_id AND r.space_id=$1
         LEFT JOIN LATERAL (
            SELECT value FROM jsonb_path_query(r.content,'strict $.** ? (exists(@.component) && exists(@.id))','{}',true) AS blocks(value)
            WHERE strpos(lower(value->>'component'),lower($2))>0 OR EXISTS (
              SELECT 1 FROM jsonb_path_query(value->'fields','strict $.** ? (@.type() == "string")') t
              WHERE strpos(lower(t #>> '{}'),lower($2))>0)
            ORDER BY length(value::text) LIMIT 1
         ) b ON true
         WHERE strpos(lower(i.name),lower($2))>0 OR strpos(lower(h.path),lower($2))>0 OR b.value IS NOT NULL
            OR EXISTS (SELECT 1 FROM jsonb_path_query(r.content,'strict $.** ? (@.type() == "string")') t WHERE strpos(lower(t #>> '{}'),lower($2))>0)
         ORDER BY (lower(i.name)=lower($2)) DESC,i.name,i.id,h.locale,h.campaign_id NULLS FIRST LIMIT 25)
        UNION ALL
        (SELECT 'asset',id,filename,coalesce(mime,''),NULL,NULL,NULL FROM assets
         WHERE $4 AND space_id=$1 AND status='ready' AND (strpos(lower(filename),lower($2))>0 OR
            EXISTS(SELECT 1 FROM jsonb_each_text(alt) WHERE strpos(lower(value),lower($2))>0))
         ORDER BY filename,id LIMIT 10)
        UNION ALL
        (SELECT 'component',id,name,key,NULL,NULL,NULL FROM component_definitions
         WHERE $5 AND space_id=$1 AND archived_at IS NULL AND (strpos(lower(name),lower($2))>0 OR strpos(lower(key),lower($2))>0)
         ORDER BY name,id LIMIT 10)
        UNION ALL
        (SELECT 'saved',id,name,mode,NULL,NULL,NULL FROM saved_blocks
         WHERE $3 AND space_id=$1 AND (strpos(lower(name),lower($2))>0 OR
            EXISTS(SELECT 1 FROM jsonb_path_query(blocks,'strict $.** ? (@.type() == "string")') t WHERE strpos(lower(t #>> '{}'),lower($2))>0))
         ORDER BY name,id LIMIT 10)
    ) SELECT * FROM hits ORDER BY (lower(title)=lower($2)) DESC,kind,title,id,locale,campaign_id NULLS FIRST
    "#).bind(space).bind(q).bind(content).bind(assets).bind(schemas).fetch_all(db).await
}
