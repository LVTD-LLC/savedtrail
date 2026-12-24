-- Ranked keyword search: one weighted document per bookmark. Title first,
-- then the owner's tags and notes, then metadata, then the imported text.
-- Only immutable pieces are used (text arrays join without locale lookups),
-- so Postgres keeps the stored column current on every write.
CREATE FUNCTION bookmark_search_document(
    title text, url text, author text, description text, tags text[], context text, content text
) RETURNS tsvector LANGUAGE plpgsql IMMUTABLE PARALLEL SAFE AS $$
DECLARE
    short tsvector := setweight(to_tsvector('english'::regconfig, left(title, 2000)), 'A')
        || setweight(to_tsvector('english'::regconfig,
               left(concat_ws(' ', array_to_string(tags, ' '), context), 20000)), 'B')
        || setweight(to_tsvector('english'::regconfig,
               left(concat_ws(' ', author, description, regexp_replace(url, '[^[:alnum:]]+', ' ', 'g')), 20000)), 'C');
BEGIN
    -- Long pages are ranked on their first part and stay findable by exact
    -- words through the substring match.
    RETURN short || setweight(to_tsvector('english'::regconfig, left(content, 200000)), 'D');
EXCEPTION WHEN program_limit_exceeded THEN
    -- A tsvector holds at most 1 MB. Saving a bookmark must never fail because
    -- its text is unusually dense; rank such a page on everything but the text.
    RETURN short;
END $$;

ALTER TABLE saved_items ADD COLUMN search_document tsvector GENERATED ALWAYS AS (
    bookmark_search_document(title, url, author, description, tags, context, content)
) STORED;
CREATE INDEX saved_items_search_document ON saved_items USING gin (search_document);

-- Bookmarks whose passages must be embedded again, or removed from the vector
-- store. A row stays until a worker has processed the version it read, so a
-- change made while it was being embedded is never lost.
CREATE TABLE search_queue (
    bookmark_id uuid PRIMARY KEY,
    user_id uuid NOT NULL,
    version bigint NOT NULL DEFAULT 1,
    queued_at timestamptz NOT NULL DEFAULT now(),
    -- Not before this time: a lease while a worker holds the row, a backoff after a failure.
    due_at timestamptz NOT NULL DEFAULT now(),
    attempts integer NOT NULL DEFAULT 0
);
CREATE INDEX search_queue_due ON search_queue(due_at);

CREATE FUNCTION queue_bookmark_for_search() RETURNS trigger LANGUAGE plpgsql AS $$
DECLARE
    item saved_items;
BEGIN
    IF TG_OP = 'DELETE' THEN item := OLD; ELSE item := NEW; END IF;
    INSERT INTO search_queue(bookmark_id, user_id) VALUES (item.bookmark_id, item.user_id)
    ON CONFLICT (bookmark_id) DO UPDATE
        SET version = search_queue.version + 1, queued_at = now(), due_at = now(), attempts = 0;
    RETURN NULL;
END $$;

CREATE TRIGGER queue_new_bookmark AFTER INSERT ON saved_items
    FOR EACH ROW EXECUTE FUNCTION queue_bookmark_for_search();
CREATE TRIGGER queue_changed_bookmark AFTER UPDATE ON saved_items
    FOR EACH ROW WHEN (
        (OLD.title, OLD.url, OLD.author, OLD.description, OLD.tags, OLD.context, OLD.content)
        IS DISTINCT FROM (NEW.title, NEW.url, NEW.author, NEW.description, NEW.tags, NEW.context, NEW.content)
    ) EXECUTE FUNCTION queue_bookmark_for_search();
CREATE TRIGGER queue_removed_bookmark AFTER DELETE ON saved_items
    FOR EACH ROW EXECUTE FUNCTION queue_bookmark_for_search();

-- The text behind each stored vector. The vector store holds only ids, so a
-- matching passage is always read from here, scoped to its owner.
CREATE TABLE saved_passages (
    id uuid PRIMARY KEY,
    user_id uuid NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    bookmark_id uuid NOT NULL REFERENCES saved_items(bookmark_id) ON DELETE CASCADE,
    ordinal integer NOT NULL,
    body text NOT NULL,
    UNIQUE (bookmark_id, ordinal)
);
CREATE INDEX saved_passages_owner ON saved_passages(user_id);

-- Index what is already saved. Workers take the newest queue rows first,
-- so recent saves become searchable by meaning before old ones.
INSERT INTO search_queue(bookmark_id, user_id, queued_at)
SELECT bookmark_id, user_id, saved_at FROM saved_items;
