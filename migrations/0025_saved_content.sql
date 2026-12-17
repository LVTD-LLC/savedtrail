-- Source text belongs to the saved URL. Personal notes stay in context,
-- including any older captures that the owner may have edited.
ALTER TABLE saved_items ADD COLUMN content text NOT NULL DEFAULT '';
