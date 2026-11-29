CREATE TABLE spec_nodes (
    id TEXT NOT NULL PRIMARY KEY,
    handle TEXT NOT NULL UNIQUE,
    kind TEXT NOT NULL CHECK (kind IN ('epic', 'tech', 'task', 'criterion')),
    status TEXT NOT NULL,
    title TEXT NOT NULL,
    body TEXT NOT NULL,
    path TEXT NOT NULL,
    parent_id TEXT REFERENCES spec_nodes(id) DEFERRABLE INITIALLY DEFERRED,
    CHECK ((kind = 'epic') = (parent_id IS NULL))
) STRICT;

CREATE INDEX spec_nodes_parent ON spec_nodes(parent_id);

CREATE VIRTUAL TABLE spec_fts USING fts5(
    handle,
    title,
    body,
    content='spec_nodes',
    content_rowid='rowid',
    tokenize='unicode61'
);

CREATE TRIGGER spec_nodes_insert_fts AFTER INSERT ON spec_nodes BEGIN
    INSERT INTO spec_fts(rowid, handle, title, body)
    VALUES (new.rowid, new.handle, new.title, new.body);
END;

CREATE TRIGGER spec_nodes_delete_fts AFTER DELETE ON spec_nodes BEGIN
    INSERT INTO spec_fts(spec_fts, rowid, handle, title, body)
    VALUES ('delete', old.rowid, old.handle, old.title, old.body);
END;

CREATE TRIGGER spec_nodes_update_fts AFTER UPDATE ON spec_nodes
WHEN old.handle != new.handle OR old.title != new.title OR old.body != new.body
BEGIN
    INSERT INTO spec_fts(spec_fts, rowid, handle, title, body)
    VALUES ('delete', old.rowid, old.handle, old.title, old.body);
    INSERT INTO spec_fts(rowid, handle, title, body)
    VALUES (new.rowid, new.handle, new.title, new.body);
END;
