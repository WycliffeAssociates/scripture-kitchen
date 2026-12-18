-- tiffin's library format. Tables are tiffin's to change; readers use the v1_ views.

CREATE TABLE IF NOT EXISTS tiffin (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
) STRICT;

INSERT OR IGNORE INTO tiffin (key, value) VALUES ('schema', '2');

-- What a resource holds is the parts it has rows in: v1_resources.parts.
CREATE TABLE IF NOT EXISTS resources (
    id TEXT PRIMARY KEY,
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

-- A notes book as tiffin's check passed it: items' offsets are its offsets.
CREATE TABLE IF NOT EXISTS notes (
    resource TEXT NOT NULL REFERENCES resources (id),
    book TEXT NOT NULL,
    sort INTEGER NOT NULL,
    usfm BLOB NOT NULL,
    PRIMARY KEY (resource, book)
) STRICT;

-- One row per notes::items(): an intro, a title (verse 0) or a note at a verse.
-- to_chapter, to_verse is where its range ends; the start when it has none.
CREATE TABLE IF NOT EXISTS items (
    item INTEGER PRIMARY KEY,
    resource TEXT NOT NULL,
    book TEXT NOT NULL,
    scope TEXT NOT NULL CHECK (scope IN ('intro', 'chapter', 'title', 'verse')),
    chapter INTEGER NOT NULL,
    verse INTEGER NOT NULL,
    to_chapter INTEGER NOT NULL,
    to_verse INTEGER NOT NULL,
    id TEXT,
    quote TEXT,
    occurrence TEXT,
    support TEXT,
    heading TEXT,
    body_start INTEGER NOT NULL,
    body_end INTEGER NOT NULL,
    fields TEXT CHECK (json_valid(fields)),
    text TEXT NOT NULL,
    FOREIGN KEY (resource, book) REFERENCES notes (resource, book)
) STRICT;

CREATE INDEX IF NOT EXISTS items_place ON items (resource, book, chapter, verse);

CREATE VIRTUAL TABLE IF NOT EXISTS note_text USING fts5 (heading, text, content = 'items', content_rowid = 'item');

CREATE TRIGGER IF NOT EXISTS items_text_insert AFTER INSERT ON items BEGIN
    INSERT INTO note_text (rowid, heading, text) VALUES (new.item, new.heading, new.text);
END;

CREATE TRIGGER IF NOT EXISTS items_text_delete AFTER DELETE ON items BEGIN
    INSERT INTO note_text (note_text, rowid, heading, text) VALUES ('delete', old.item, old.heading, old.text);
END;

-- An article: a body in the notes vocabulary, keyed by the name its source gives it.
CREATE TABLE IF NOT EXISTS articles (
    article INTEGER PRIMARY KEY,
    resource TEXT NOT NULL REFERENCES resources (id),
    key TEXT NOT NULL,
    title TEXT NOT NULL,
    usfm BLOB NOT NULL,
    fields TEXT CHECK (json_valid(fields)),
    text TEXT NOT NULL,
    UNIQUE (resource, key)
) STRICT;

CREATE VIRTUAL TABLE IF NOT EXISTS article_text USING fts5 (title, text, content = 'articles', content_rowid = 'article');

CREATE TRIGGER IF NOT EXISTS articles_text_insert AFTER INSERT ON articles BEGIN
    INSERT INTO article_text (rowid, title, text) VALUES (new.article, new.title, new.text);
END;

CREATE TRIGGER IF NOT EXISTS articles_text_delete AFTER DELETE ON articles BEGIN
    INSERT INTO article_text (article_text, rowid, title, text) VALUES ('delete', old.article, old.title, old.text);
END;

-- The passages an article is about ('refs') or sends a reader to ('further').
CREATE TABLE IF NOT EXISTS article_refs (
    resource TEXT NOT NULL,
    article TEXT NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('refs', 'further')),
    book TEXT NOT NULL,
    chapter INTEGER NOT NULL,
    verse INTEGER NOT NULL,
    to_chapter INTEGER NOT NULL,
    to_verse INTEGER NOT NULL,
    FOREIGN KEY (resource, article) REFERENCES articles (resource, key)
) STRICT;

CREATE INDEX IF NOT EXISTS article_refs_place ON article_refs (resource, book, chapter);

CREATE VIEW IF NOT EXISTS v1_resources AS
SELECT
    r.id,
    trim(
        iif(EXISTS (SELECT 1 FROM books AS b WHERE b.resource = r.id), 'bible ', '')
        || iif(EXISTS (SELECT 1 FROM notes AS n WHERE n.resource = r.id), 'notes ', '')
        || iif(EXISTS (SELECT 1 FROM articles AS a WHERE a.resource = r.id), 'articles', '')
    ) AS parts,
    r.title,
    r.language,
    r.direction,
    r.versification,
    r.copyright,
    r.sha256
FROM resources AS r;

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

CREATE VIEW IF NOT EXISTS v1_notes AS
SELECT
    i.resource,
    i.book,
    i.scope,
    i.chapter,
    i.verse,
    i.to_chapter,
    i.to_verse,
    i.id,
    i.quote,
    i.occurrence,
    i.support,
    f.heading AS heading,
    i.fields,
    CAST(substr(n.usfm, i.body_start + 1, i.body_end - i.body_start) AS TEXT) AS usfm,
    f.text AS text
FROM note_text AS f
JOIN items AS i ON i.item = f.rowid
JOIN notes AS n ON n.resource = i.resource AND n.book = i.book;

CREATE VIEW IF NOT EXISTS v1_contents AS
SELECT
    i.resource,
    i.book,
    n.sort,
    i.scope,
    i.chapter,
    i.verse,
    count(*) AS notes
FROM items AS i
JOIN notes AS n ON n.resource = i.resource AND n.book = i.book
GROUP BY i.resource, i.book, i.scope, i.chapter, i.verse;

CREATE VIEW IF NOT EXISTS v1_articles AS
SELECT
    a.resource,
    a.key,
    f.title AS title,
    a.fields,
    CAST(a.usfm AS TEXT) AS usfm,
    f.text AS text
FROM article_text AS f
JOIN articles AS a ON a.article = f.rowid;

CREATE VIEW IF NOT EXISTS v1_article_refs AS
SELECT resource, article, kind, book, chapter, verse, to_chapter, to_verse
FROM article_refs;
