ALTER TABLE save_origins
    ADD COLUMN homepage text,
    ADD COLUMN language text,
    ADD COLUMN license text;

-- Replay only active GitHub feeds. Invalidate outstanding leases so an
-- older page cannot advance the new checkpoint. Preserve links and context.
UPDATE source_syncs SET page_no=1, checkpoint=NULL, pending_head=NULL,
    lease=NULL, due_at=now() WHERE source='GitHub';
