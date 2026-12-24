-- Demonstration only: shows the PGSandbox report on a pull request. Not for merging.
ALTER TABLE users ADD COLUMN reading_goal_minutes integer NOT NULL DEFAULT 20;
CREATE TABLE reading_sessions (
    id uuid PRIMARY KEY,
    user_id uuid NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    started_at timestamptz NOT NULL DEFAULT now(),
    minutes integer NOT NULL CHECK (minutes > 0)
);
CREATE INDEX reading_sessions_user_started ON reading_sessions (user_id, started_at DESC);
