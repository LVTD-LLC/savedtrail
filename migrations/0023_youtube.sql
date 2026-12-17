CREATE TABLE youtube_flows (
    session_hash bytea PRIMARY KEY REFERENCES sessions(token_hash) ON DELETE CASCADE,
    state_hash bytea NOT NULL,
    expires_at timestamptz NOT NULL DEFAULT now() + interval '10 minutes'
);
CREATE TABLE youtube_connections (
    user_id uuid PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
    sealed bytea NOT NULL,
    expires_at timestamptz NOT NULL,
    choices text NOT NULL,
    selected text[] NOT NULL DEFAULT '{}',
    verified_at timestamptz NOT NULL DEFAULT now(),
    generation uuid NOT NULL
);
ALTER TABLE source_syncs
    ADD COLUMN youtube_owner uuid REFERENCES youtube_connections(user_id) ON DELETE CASCADE,
    DROP CONSTRAINT source_syncs_check,
    ADD CONSTRAINT source_syncs_check CHECK (
        (source='GitHub' AND github_login IS NOT NULL AND raindrop_owner IS NULL AND youtube_owner IS NULL)
        OR (source='Raindrop' AND github_login IS NULL AND raindrop_owner IS NOT NULL AND raindrop_owner=user_id AND youtube_owner IS NULL)
        OR (source='YouTube' AND github_login IS NULL AND raindrop_owner IS NULL AND youtube_owner IS NOT NULL AND youtube_owner=user_id)
    );

ALTER TABLE save_origins ADD COLUMN refreshed_at timestamptz NOT NULL DEFAULT now();

-- Remove only provider-owned data. Preserve annotations and links with another origin.
CREATE FUNCTION forget_youtube() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    DELETE FROM save_origins WHERE user_id=OLD.user_id AND source='YouTube'
        AND (TG_OP='DELETE' OR refreshed_at <= OLD.verified_at);
    DELETE FROM saved_items i WHERE user_id=OLD.user_id AND source='YouTube' AND context=''
        AND NOT EXISTS (SELECT FROM save_origins o WHERE (o.user_id,o.url)=(i.user_id,i.url));
    UPDATE saved_items SET source='Manual', title=url WHERE user_id=OLD.user_id AND source='YouTube'
        AND NOT EXISTS (SELECT FROM save_origins o WHERE (o.user_id,o.url)=(saved_items.user_id,saved_items.url) AND o.source='YouTube');
    RETURN OLD;
END $$;
CREATE TRIGGER forget_youtube AFTER DELETE OR UPDATE OF verified_at ON youtube_connections
    FOR EACH ROW EXECUTE FUNCTION forget_youtube();
