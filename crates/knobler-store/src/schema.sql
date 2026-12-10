CREATE TABLE IF NOT EXISTS journal (
    seq INTEGER PRIMARY KEY CHECK (seq > 0),
    project_id TEXT NOT NULL,
    entity_type TEXT NOT NULL,
    entity_id TEXT NOT NULL,
    rev INTEGER NOT NULL CHECK (rev > 0),
    kind TEXT NOT NULL,
    at TEXT NOT NULL,
    causation_op_id TEXT NOT NULL UNIQUE,
    completed INTEGER NOT NULL CHECK (completed IN (0, 1)),
    search_text TEXT,
    inline_payload BLOB CHECK (length(inline_payload) <= 65536),
    attachment BLOB CHECK (length(attachment) = 32),
    prev_hash BLOB NOT NULL CHECK (length(prev_hash) = 32),
    hash BLOB NOT NULL CHECK (length(hash) = 32),
    CHECK ((inline_payload IS NULL) <> (attachment IS NULL))
) STRICT;

CREATE TABLE IF NOT EXISTS journal_head (
    singleton INTEGER PRIMARY KEY CHECK (singleton = 1),
    seq INTEGER NOT NULL,
    hash BLOB NOT NULL CHECK (length(hash) = 32)
) STRICT;

CREATE TRIGGER IF NOT EXISTS journal_no_update BEFORE UPDATE ON journal
BEGIN SELECT RAISE(ABORT, 'append-only journal'); END;
CREATE TRIGGER IF NOT EXISTS journal_no_delete BEFORE DELETE ON journal
BEGIN SELECT RAISE(ABORT, 'append-only journal'); END;

CREATE TABLE IF NOT EXISTS entity_state (
    project_id TEXT NOT NULL,
    entity_type TEXT NOT NULL,
    entity_id TEXT NOT NULL,
    rev INTEGER NOT NULL,
    completed INTEGER NOT NULL,
    seq INTEGER NOT NULL REFERENCES journal(seq),
    PRIMARY KEY (project_id, entity_type, entity_id)
) STRICT;

CREATE VIRTUAL TABLE IF NOT EXISTS journal_search USING fts5(normalized);

CREATE INDEX IF NOT EXISTS journal_entity ON journal(project_id, entity_type, entity_id, seq DESC);
