-- Older instances still read these tables while the new binary starts.
-- Keep them empty and reject new grants, including callbacks already in flight.
ALTER TABLE youtube_flows ADD CONSTRAINT youtube_flows_retired CHECK (false) NOT VALID;
ALTER TABLE youtube_connections ADD CONSTRAINT youtube_connections_retired CHECK (false) NOT VALID;
DELETE FROM youtube_flows;
DELETE FROM source_syncs WHERE source = 'YouTube';

-- Keep text the owner pasted, even when it is the only annotation on a link.
-- The old importer always used a canonical YouTube URL, private to the website.
UPDATE saved_items i
SET content = concat_ws(E'\n\n', NULLIF(i.content, ''), v.body)
FROM youtube_videos v
WHERE (i.user_id, i.url) = (v.user_id, v.url) AND v.manual AND v.body IS NOT NULL;

-- The disconnect trigger from 0028 removes imported fields, playlist tags,
-- origins, generated transcripts and unannotated, import-only bookmarks.
DELETE FROM youtube_connections;
DELETE FROM transcription_budget;
ALTER TABLE youtube_flows VALIDATE CONSTRAINT youtube_flows_retired;
ALTER TABLE youtube_connections VALIDATE CONSTRAINT youtube_connections_retired;
