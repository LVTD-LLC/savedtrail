-- A stars grant never becomes a login credential.
ALTER TABLE social_login_flows DROP CONSTRAINT social_login_flows_purpose_check,
    ADD CONSTRAINT social_login_flows_purpose_check CHECK (
        purpose IN ('login', 'link', 'confirm') OR (purpose = 'stars' AND provider = 'github')
    );

-- Legacy username-only schedules keep working until disconnected.
ALTER TABLE source_syncs ADD COLUMN github_id text
    CHECK (github_id IS NULL OR (source = 'GitHub' AND github_id ~ '^[0-9]+$'));
