ALTER TABLE saved_items
    ADD COLUMN description text NOT NULL DEFAULT '',
    ADD COLUMN author text NOT NULL DEFAULT '',
    ADD COLUMN tags text[] NOT NULL DEFAULT '{}',
    ADD COLUMN published_at timestamptz,
    ADD COLUMN updated_at timestamptz NOT NULL DEFAULT now();

-- Keep downloaded READMEs when moving source text into the bookmark.
UPDATE saved_items i SET content=o.content FROM save_origins o
WHERE (i.user_id,i.url)=(o.user_id,o.url) AND o.source='GitHub' AND i.content='' AND o.content<>'';
ALTER TABLE save_origins DROP COLUMN tags, DROP COLUMN collections, DROP COLUMN note, DROP COLUMN content;

-- Prefer the first spelling, including when two sources contribute the same tag.
CREATE FUNCTION bookmark_tags(labels text[]) RETURNS text[]
LANGUAGE sql IMMUTABLE STRICT PARALLEL SAFE AS $$
    SELECT ARRAY(
        SELECT label FROM (
            SELECT DISTINCT ON (lower(label)) label, pos
            FROM unnest(labels) WITH ORDINALITY AS t(label, pos)
            WHERE label <> '' ORDER BY lower(label), pos
        ) first_spelling ORDER BY pos
    )
$$;

CREATE FUNCTION update_bookmark_timestamp() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    NEW.updated_at = clock_timestamp();
    RETURN NEW;
END $$;
CREATE TRIGGER bookmark_changed BEFORE UPDATE ON saved_items
    FOR EACH ROW WHEN (OLD.* IS DISTINCT FROM NEW.*)
    EXECUTE FUNCTION update_bookmark_timestamp();

-- YouTube requires erasure on disconnect. Track only what it contributed
-- to the native fields, so a shared link can keep its own tags and metadata.
ALTER TABLE youtube_transcripts RENAME TO youtube_videos;
ALTER TABLE youtube_videos
    ADD COLUMN playlist_tags text[] NOT NULL DEFAULT '{}',
    ADD COLUMN owns_author boolean NOT NULL DEFAULT false,
    ADD COLUMN owns_description boolean NOT NULL DEFAULT false,
    ADD COLUMN owns_published_at boolean NOT NULL DEFAULT false;

DROP TRIGGER remove_unselected_transcripts ON youtube_connections;
DROP FUNCTION remove_unselected_transcripts();
DROP TRIGGER forget_youtube ON youtube_connections;

CREATE OR REPLACE FUNCTION forget_youtube() RETURNS trigger LANGUAGE plpgsql AS $$
DECLARE
    playlists jsonb;
BEGIN
    DELETE FROM save_origins WHERE user_id=OLD.user_id AND source='YouTube'
        AND (TG_OP='DELETE' OR refreshed_at <= OLD.verified_at);

    -- Only a completed scan can decide that a playlist was removed or renamed.
    playlists := CASE WHEN TG_OP='DELETE' THEN '{}'::jsonb ELSE NEW.choices::jsonb END;
    WITH current_videos AS (
        SELECT url, array_agg(lower(trim(playlists ->> split_part(external_id, ':', 1)))) AS labels
        FROM save_origins WHERE user_id=OLD.user_id AND source='YouTube' GROUP BY url
    ), changes AS (
        SELECT v.user_id, v.url, v.owns_author, v.owns_description, v.owns_published_at,
            c.url IS NULL AS gone,
            ARRAY(SELECT tag FROM unnest(v.playlist_tags) tag
                  WHERE (lower(tag) = ANY(c.labels)) IS NOT TRUE) AS removed
        FROM youtube_videos v LEFT JOIN current_videos c USING(url) WHERE v.user_id=OLD.user_id
    ), pruned AS (
        UPDATE youtube_videos v SET playlist_tags=ARRAY(
            SELECT tag FROM unnest(v.playlist_tags) tag WHERE tag <> ALL(d.removed))
        FROM changes d WHERE (v.user_id,v.url)=(d.user_id,d.url) AND NOT d.gone AND d.removed <> '{}'
    )
    UPDATE saved_items i SET
        tags=ARRAY(SELECT tag FROM unnest(i.tags) tag WHERE tag <> ALL(d.removed)),
        author=CASE WHEN d.gone AND d.owns_author THEN '' ELSE i.author END,
        description=CASE WHEN d.gone AND d.owns_description THEN '' ELSE i.description END,
        published_at=CASE WHEN d.gone AND d.owns_published_at THEN NULL ELSE i.published_at END
    FROM changes d WHERE (i.user_id,i.url)=(d.user_id,d.url) AND (d.gone OR d.removed <> '{}');

    DELETE FROM youtube_videos v WHERE v.user_id=OLD.user_id AND NOT EXISTS
        (SELECT FROM save_origins o WHERE (o.user_id,o.url)=(v.user_id,v.url) AND o.source='YouTube');
    DELETE FROM saved_items i WHERE user_id=OLD.user_id AND source='YouTube'
        AND context='' AND tags='{}' AND content=''
        AND NOT EXISTS (SELECT FROM save_origins o WHERE (o.user_id,o.url)=(i.user_id,i.url));
    UPDATE saved_items i SET source='Manual', title=url WHERE user_id=OLD.user_id AND source='YouTube'
        AND NOT EXISTS (SELECT FROM save_origins o WHERE (o.user_id,o.url)=(i.user_id,i.url) AND o.source='YouTube');
    IF TG_OP='DELETE' THEN RETURN OLD; END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER forget_youtube BEFORE DELETE OR UPDATE OF verified_at ON youtube_connections
    FOR EACH ROW EXECUTE FUNCTION forget_youtube();

-- Replay connected sources through the normal importer.
UPDATE source_syncs SET page_no=1, checkpoint=NULL, pending_head=NULL, lease=NULL, due_at=now();

CREATE FUNCTION capture_author(link text) RETURNS text
LANGUAGE sql IMMUTABLE STRICT PARALLEL SAFE AS $$
    SELECT CASE WHEN capture_source(link)='X' AND lower(split_part(link,'/',5))='status'
        THEN split_part(link,'/',4) ELSE '' END
$$;
