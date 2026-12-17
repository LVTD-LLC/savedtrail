-- One pending authorization per session; sign-out invalidates it.
CREATE TABLE raindrop_flows (
    session_hash bytea PRIMARY KEY REFERENCES sessions(token_hash) ON DELETE CASCADE,
    state_hash bytea NOT NULL,
    expires_at timestamptz NOT NULL DEFAULT now() + interval '10 minutes'
);
CREATE TABLE raindrop_connections (
    user_id uuid PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
    sealed bytea NOT NULL,
    expires_at timestamptz NOT NULL
);
