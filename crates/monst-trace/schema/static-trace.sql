CREATE TABLE IF NOT EXISTS trace_symbols (
    path TEXT NOT NULL,
    payload TEXT NOT NULL,
    PRIMARY KEY (path, payload)
) STRICT, WITHOUT ROWID;

CREATE TABLE IF NOT EXISTS trace_links (
    spec_id TEXT NOT NULL,
    payload TEXT NOT NULL,
    PRIMARY KEY (spec_id, payload)
) STRICT, WITHOUT ROWID;

CREATE TABLE IF NOT EXISTS trace_diagnostics (
    payload TEXT PRIMARY KEY
) STRICT, WITHOUT ROWID;
