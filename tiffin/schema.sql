-- tiffin's library format. Tables are tiffin's to change; readers use the v1_ views.

CREATE TABLE IF NOT EXISTS tiffin (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
) STRICT;

INSERT OR IGNORE INTO tiffin (key, value) VALUES ('schema', '1');

CREATE TABLE IF NOT EXISTS resources (
    id TEXT PRIMARY KEY,
    kind TEXT NOT NULL CHECK (kind = 'bible'),
    title TEXT,
    language TEXT,
    direction TEXT CHECK (direction IN ('ltr', 'rtl')),
    versification TEXT,
    copyright TEXT,
    sha256 TEXT NOT NULL,
    schema INTEGER NOT NULL
) STRICT;

-- usfm is the original file, byte for byte: toc offsets are its offsets.
CREATE TABLE IF NOT EXISTS books (
    resource TEXT NOT NULL REFERENCES resources (id),
    book TEXT NOT NULL,
    path TEXT NOT NULL,
    usfm BLOB NOT NULL,
    PRIMARY KEY (resource, book)
) STRICT;

-- One row per place onion's Toc::places walks, offsets into books.usfm.
-- opening..span_end is the tile; span_start is the place's own \c, \d or \v.
CREATE TABLE IF NOT EXISTS toc (
    id INTEGER PRIMARY KEY,
    resource TEXT NOT NULL,
    book TEXT NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('intro', 'chapter', 'title', 'verse')),
    chapter INTEGER NOT NULL,
    verse INTEGER,
    verse_end INTEGER,
    opening INTEGER NOT NULL,
    span_start INTEGER NOT NULL,
    span_end INTEGER NOT NULL,
    para_start INTEGER,
    para_end INTEGER,
    text TEXT,
    FOREIGN KEY (resource, book) REFERENCES books (resource, book)
) STRICT;

CREATE INDEX IF NOT EXISTS toc_place ON toc (resource, book, chapter, verse);

CREATE VIRTUAL TABLE IF NOT EXISTS verse_text USING fts5 (text, content = 'toc', content_rowid = 'id');

CREATE TRIGGER IF NOT EXISTS toc_text_insert AFTER INSERT ON toc WHEN new.kind = 'verse' BEGIN
    INSERT INTO verse_text (rowid, text) VALUES (new.id, new.text);
END;

CREATE TRIGGER IF NOT EXISTS toc_text_delete AFTER DELETE ON toc WHEN old.kind = 'verse' BEGIN
    INSERT INTO verse_text (verse_text, rowid, text) VALUES ('delete', old.id, old.text);
END;

CREATE TABLE IF NOT EXISTS files (
    resource TEXT NOT NULL REFERENCES resources (id),
    path TEXT NOT NULL,
    bytes BLOB NOT NULL,
    PRIMARY KEY (resource, path)
) STRICT;

CREATE VIEW IF NOT EXISTS v1_resources AS
SELECT id, kind, title, language, direction, versification, copyright, sha256
FROM resources;

CREATE VIEW IF NOT EXISTS v1_verses AS
SELECT
    t.resource,
    t.book,
    t.chapter,
    t.verse,
    t.verse_end,
    CAST(substr(b.usfm, t.span_start + 1, t.span_end - t.span_start) AS TEXT) AS usfm,
    f.text AS text
FROM verse_text AS f
JOIN toc AS t ON t.id = f.rowid
JOIN books AS b ON b.resource = t.resource AND b.book = t.book
WHERE t.kind = 'verse';

CREATE VIEW IF NOT EXISTS v1_files AS
SELECT resource, path, bytes
FROM files;
