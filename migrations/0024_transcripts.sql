ALTER TABLE youtube_connections ADD COLUMN transcribe boolean NOT NULL DEFAULT false;
CREATE TABLE youtube_transcripts (
    user_id uuid NOT NULL REFERENCES youtube_connections(user_id) ON DELETE CASCADE,
    url text NOT NULL,
    public_video boolean NOT NULL DEFAULT false,
    body text CHECK (octet_length(body)<=500000),
    manual boolean NOT NULL DEFAULT false,
    attempts int NOT NULL DEFAULT 0,
    available_at timestamptz NOT NULL DEFAULT now(),
    lease uuid,
    PRIMARY KEY (user_id,url),
    FOREIGN KEY (user_id,url) REFERENCES saved_items(user_id,url) ON DELETE CASCADE
);
CREATE INDEX transcript_pending ON youtube_transcripts(available_at)
    WHERE public_video AND body IS NULL AND attempts<3;
CREATE TABLE transcription_budget (
    day date PRIMARY KEY,
    requests int NOT NULL
);
CREATE FUNCTION remove_unselected_transcripts() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    DELETE FROM youtube_transcripts t WHERE t.user_id=NEW.user_id AND NOT EXISTS
      (SELECT FROM save_origins o WHERE (o.user_id,o.url)=(t.user_id,t.url) AND o.source='YouTube');
    RETURN NEW;
END $$;
CREATE TRIGGER remove_unselected_transcripts AFTER UPDATE OF verified_at ON youtube_connections
    FOR EACH ROW EXECUTE FUNCTION remove_unselected_transcripts();
