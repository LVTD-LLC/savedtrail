CREATE TABLE saved_items (
    user_id uuid NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    url text NOT NULL CHECK (octet_length(url) <= 1800),
    title text NOT NULL,
    source text NOT NULL,
    saved_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (user_id,url)
);
CREATE INDEX saved_items_recent ON saved_items(user_id,saved_at DESC);
