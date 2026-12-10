-- Canonical memory versions. Rows are never deleted; content columns never change.
CREATE TABLE IF NOT EXISTS memory (
    seq INTEGER PRIMARY KEY CHECK (seq > 0),
    id TEXT NOT NULL UNIQUE,
    lineage TEXT NOT NULL,
    project_id TEXT CHECK (project_id IS NULL OR length(project_id) > 0),
    kind TEXT NOT NULL CHECK (kind IN ('decision', 'fact', 'preference', 'note')),
    text TEXT NOT NULL,
    text_sha256 TEXT NOT NULL,
    source_kind TEXT NOT NULL CHECK (source_kind IN ('owner', 'agent', 'tool', 'web', 'file', 'import')),
    source_ref TEXT NOT NULL,
    author TEXT NOT NULL,
    trust TEXT NOT NULL CHECK (trust IN ('trusted', 'untrusted')),
    tainted_inputs TEXT NOT NULL,
    visibility TEXT NOT NULL CHECK (visibility IN ('agents', 'owner_only')),
    status TEXT NOT NULL CHECK (status IN ('active', 'quarantined', 'rejected', 'superseded')),
    created_at TEXT NOT NULL CHECK (length(created_at) > 0),
    supersedes TEXT REFERENCES memory(id),
    reason TEXT,
    reviewed_by TEXT,
    reviewed_at TEXT,
    review_note TEXT
) STRICT;

CREATE INDEX IF NOT EXISTS memory_scope ON memory(project_id, status, kind, seq DESC);
CREATE INDEX IF NOT EXISTS memory_lineage ON memory(lineage, seq);
CREATE UNIQUE INDEX IF NOT EXISTS memory_one_active
    ON memory(lineage) WHERE status = 'active';

CREATE TRIGGER IF NOT EXISTS memory_no_delete BEFORE DELETE ON memory
BEGIN SELECT RAISE(ABORT, 'memory history is append-only'); END;
CREATE TRIGGER IF NOT EXISTS memory_content_immutable
BEFORE UPDATE OF seq, id, lineage, project_id, kind, text, text_sha256, source_kind,
    source_ref, author, trust, tainted_inputs, visibility, created_at, supersedes, reason
ON memory
BEGIN SELECT RAISE(ABORT, 'memory content is immutable'); END;

-- Derived and rebuildable: holds active memories only.
CREATE VIRTUAL TABLE IF NOT EXISTS memory_fts USING fts5(raw, norm, variants);
