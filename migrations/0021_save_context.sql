-- A library URL belongs to one user. Multiple providers (or multiple
-- bookmarks within one provider) can describe the same URL independently.
ALTER TABLE saved_items ADD COLUMN context text NOT NULL DEFAULT '';

CREATE TABLE save_origins (
    user_id uuid NOT NULL,
    url text NOT NULL,
    source text NOT NULL,
    external_id text NOT NULL,
    saved_at timestamptz NOT NULL,
    tags text[] NOT NULL,
    collections text[] NOT NULL,
    note text NOT NULL,
    PRIMARY KEY (user_id,url,source,external_id),
    FOREIGN KEY (user_id,url) REFERENCES saved_items(user_id,url) ON DELETE CASCADE
);

-- Replay connected sources through the existing leased, paginated worker.
UPDATE source_syncs SET page_no=1, checkpoint=NULL, pending_head=NULL,
    lease=NULL, due_at=now();
