-- Only explicit extension captures request a public lookup. The same ID
-- may arrive under a renamed handle or /i/web, even in concurrent imports.
CREATE TABLE x_posts (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id uuid NOT NULL,
    post_id text NOT NULL CHECK (post_id ~ '^[1-9][0-9]{0,19}$'),
    url text NOT NULL,
    status text NOT NULL DEFAULT 'pending'
        CHECK (status IN ('pending', 'ready', 'unavailable', 'failed')),
    media text[] NOT NULL DEFAULT '{}',
    UNIQUE (user_id, post_id),
    UNIQUE (user_id, url),
    -- Reserve the canonical URL before upserting its bookmark in the same transaction.
    FOREIGN KEY (user_id, url) REFERENCES saved_items(user_id, url)
        ON DELETE CASCADE DEFERRABLE INITIALLY DEFERRED
);
