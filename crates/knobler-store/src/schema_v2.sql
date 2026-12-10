-- Format 2 marker. The journal, attachments and search index stay as in format 1.
-- This table is created only by a committed migration; a failed migration
-- never publishes it onto the live database.
CREATE TABLE IF NOT EXISTS store_format (
    singleton INTEGER PRIMARY KEY CHECK (singleton = 1),
    version INTEGER NOT NULL CHECK (version = 2)
) STRICT;
