-- Give connected stars missing a root README.md the new fallback on the
-- next worker pass, without waiting for the monthly refresh or redoing successes.
UPDATE save_origins o SET readme_due = now()
FROM saved_items i JOIN source_syncs s ON s.user_id = i.user_id AND s.source = 'GitHub'
WHERE (o.user_id, o.url) = (i.user_id, i.url)
    AND o.source = 'GitHub' AND i.content = '' AND o.readme_due > now();
