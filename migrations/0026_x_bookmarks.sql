-- Classify links at write time. Keep profile pages, History, lookalike
-- hosts and unrelated URLs with an X link in their query under Manual.
CREATE FUNCTION capture_source(link text) RETURNS text
LANGUAGE sql IMMUTABLE STRICT PARALLEL SAFE AS $$
    SELECT CASE WHEN link ~* '^https?://((www|mobile)\.)?(x|twitter)\.com/([a-z0-9_]{1,15}|i/web)/status/[0-9]{1,20}(/(photo|video)/[0-9]+)?/?([?#].*)?$'
        THEN 'X' ELSE 'Manual' END
$$;

UPDATE saved_items SET source='X'
WHERE source='Manual' AND capture_source(url)='X';
