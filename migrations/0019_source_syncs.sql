-- Each connection is also a durable, recurring job. A lease is for one
-- page only; the page checkpoint and its bookmarks commit together.
CREATE TABLE source_syncs (
    user_id uuid NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    source text NOT NULL,
    github_login text,
    raindrop_owner uuid REFERENCES raindrop_connections(user_id) ON DELETE CASCADE,
    PRIMARY KEY (user_id, source),
    CHECK (
        (source='GitHub' AND github_login IS NOT NULL AND raindrop_owner IS NULL)
        OR (source='Raindrop' AND github_login IS NULL AND raindrop_owner IS NOT NULL AND raindrop_owner=user_id)
    ),
    due_at timestamptz NOT NULL DEFAULT now(),
    lease uuid,
    page_no int NOT NULL DEFAULT 1 CHECK (page_no > 0),
    checkpoint text,
    pending_head text,
    last_success timestamptz,
    failure text,
    added bigint NOT NULL DEFAULT 0
);
CREATE INDEX source_syncs_due ON source_syncs(due_at);

-- Capture connections established during rolling deployment, too.
CREATE FUNCTION schedule_raindrop_backfill() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    INSERT INTO source_syncs(user_id,source,raindrop_owner)
    VALUES (NEW.user_id,'Raindrop',NEW.user_id);
    RETURN NEW;
END $$;
CREATE TRIGGER raindrop_backfill AFTER INSERT ON raindrop_connections
    FOR EACH ROW EXECUTE FUNCTION schedule_raindrop_backfill();

INSERT INTO source_syncs(user_id,source,raindrop_owner)
SELECT user_id,'Raindrop',user_id FROM raindrop_connections;
