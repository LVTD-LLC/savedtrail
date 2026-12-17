ALTER TABLE saved_items ADD COLUMN bookmark_id uuid NOT NULL DEFAULT gen_random_uuid() UNIQUE;
-- Keep provider text independent of Chrome captures and removable transcripts.
ALTER TABLE save_origins ADD COLUMN content text NOT NULL DEFAULT '',
    ADD COLUMN readme_due timestamptz NOT NULL DEFAULT now();
CREATE INDEX github_readme_due ON save_origins(readme_due) WHERE source='GitHub';
