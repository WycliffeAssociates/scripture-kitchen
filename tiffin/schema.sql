-- tiffin's library format. Tables are tiffin's to change; readers use the views.
-- Text is stored once, as USFM deflated per chapter in chunks; nothing stores
-- plain text. Views that call a tiffin_ function need tiffin loaded; see readme.

CREATE TABLE IF NOT EXISTS tiffin (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
) STRICT;

INSERT OR IGNORE INTO tiffin (key, value) VALUES ('schema', '3');

INSERT INTO tiffin (key, value) VALUES ('readme',
'A tiffin library (https://github.com/WycliffeAssociates/scripture-kitchen, tiffin/README.md).
To read the text of books, verses, notes or articles, use the tiffin CLI, not sqlite3:
  tiffin list <file>
  tiffin passage <file> <resource> "John 3:16" --text reader
  tiffin search <file> <words>
  tiffin sql <file> "SELECT * FROM tiffin_verses WHERE ..."
The text is stored deflated (zlib, per chapter), so the views named tiffin_ (tiffin_books,
tiffin_verses, tiffin_verse_words, tiffin_notes, tiffin_articles) call SQL functions only tiffin
registers (tiffin sql, or the Rust crate''s Library::open). In a bare sqlite3 they fail with
"no such function".
Every view named v1_ or v2_ is plain SQL and works in any sqlite3: what a resource holds,
places, headings, quotes, fields, article titles and refs, lexicon senses and glosses,
search hits with rank.')
ON CONFLICT (key) DO UPDATE SET value = excluded.value WHERE value <> excluded.value;

CREATE TABLE IF NOT EXISTS resources (
    id TEXT PRIMARY KEY,
    title TEXT,
    language TEXT,
    direction TEXT CHECK (direction IN ('ltr', 'rtl')),
    versification TEXT,
    copyright TEXT,
    sha256 TEXT NOT NULL,
    schema INTEGER NOT NULL,
    notes_sha256 TEXT
) STRICT;

-- The original file's bytes are its chunks: size is its length, offsets index it.
CREATE TABLE IF NOT EXISTS books (
    resource TEXT NOT NULL REFERENCES resources (id),
    book TEXT NOT NULL,
    path TEXT NOT NULL,
    size INTEGER NOT NULL,
    PRIMARY KEY (resource, book)
) STRICT;

-- Canon's file names and rank, shared by every resource.
CREATE TABLE IF NOT EXISTS book_names (
    book TEXT PRIMARY KEY,
    canonical_path TEXT NOT NULL,
    sort INTEGER NOT NULL
) STRICT;

CREATE VIEW IF NOT EXISTS v1_books AS
SELECT b.resource, b.book, b.path, coalesce(n.canonical_path, b.book || '.usfm') AS canonical_path,
       coalesce(n.sort, 999) AS sort
FROM books AS b LEFT JOIN book_names AS n ON n.book = b.book;

-- A book's bytes start..end, deflated. Chunk 0 is everything before the first \c,
-- then one per \c. part says whose book: a Bible's ('bible') or a notes book's ('notes').
CREATE TABLE IF NOT EXISTS chunks (
    resource TEXT NOT NULL,
    part TEXT NOT NULL CHECK (part IN ('bible', 'notes')),
    book TEXT NOT NULL,
    chunk INTEGER NOT NULL,
    start INTEGER NOT NULL,
    end INTEGER NOT NULL,
    data BLOB NOT NULL,
    PRIMARY KEY (resource, part, book, chunk)
) STRICT;

-- One row per place onion's Toc::places walks, offsets into the book.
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
    FOREIGN KEY (resource, book) REFERENCES books (resource, book)
) STRICT;

CREATE INDEX IF NOT EXISTS toc_place ON toc (resource, book, chapter, verse);

-- Contentless: tiffin indexes each verse's masked text at install; rowid is toc.id.
CREATE VIRTUAL TABLE IF NOT EXISTS verse_text USING fts5 (text, content = '', contentless_delete = 1);

-- Contentless, which verses only: each verse's Strong's keys (g2316, h7225) and a token per
-- lemma (tiffin_lemma_token). The words themselves are parsed from the verse's USFM.
CREATE VIRTUAL TABLE IF NOT EXISTS word_text USING fts5 (
    words, content = '', contentless_delete = 1, detail = none
);

CREATE TABLE IF NOT EXISTS files (
    resource TEXT NOT NULL REFERENCES resources (id),
    path TEXT NOT NULL,
    bytes BLOB NOT NULL,
    PRIMARY KEY (resource, path)
) STRICT;

CREATE TABLE IF NOT EXISTS notes (
    resource TEXT NOT NULL REFERENCES resources (id),
    book TEXT NOT NULL,
    sort INTEGER NOT NULL,
    size INTEGER NOT NULL,
    PRIMARY KEY (resource, book)
) STRICT;

CREATE UNIQUE INDEX IF NOT EXISTS notes_sort ON notes (resource, sort);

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
    FOREIGN KEY (resource, book) REFERENCES notes (resource, book)
) STRICT;

CREATE INDEX IF NOT EXISTS items_place ON items (resource, book, chapter, verse);

-- Counted at install, in reading order: place 0 is a book or chapter intro (chapter 0 or not),
-- 1 a chapter intro, 2 a title (verse 0) or a verse. Book and scope come from notes and place.
CREATE TABLE IF NOT EXISTS contents (
    resource TEXT NOT NULL,
    sort INTEGER NOT NULL,
    chapter INTEGER NOT NULL,
    place INTEGER NOT NULL,
    verse INTEGER NOT NULL,
    notes INTEGER NOT NULL,
    PRIMARY KEY (resource, sort, chapter, place, verse)
) WITHOUT ROWID, STRICT;

-- Contentless: each item's heading and masked body; rowid is items.item.
CREATE VIRTUAL TABLE IF NOT EXISTS note_text USING fts5 (heading, text, content = '', contentless_delete = 1);

-- body is the article's USFM, deflated.
CREATE TABLE IF NOT EXISTS articles (
    article INTEGER PRIMARY KEY,
    resource TEXT NOT NULL REFERENCES resources (id),
    key TEXT NOT NULL,
    title TEXT NOT NULL,
    size INTEGER NOT NULL,
    body BLOB NOT NULL,
    fields TEXT CHECK (json_valid(fields)),
    UNIQUE (resource, key)
) STRICT;

CREATE VIRTUAL TABLE IF NOT EXISTS article_text USING fts5 (title, text, content = '', contentless_delete = 1);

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

-- A word (quote, occurrence) or a verse sent to an article by key; seq keeps
-- the source's order. The key may name another resource's article.
CREATE TABLE IF NOT EXISTS word_links (
    resource TEXT NOT NULL REFERENCES resources (id),
    book TEXT NOT NULL,
    chapter INTEGER NOT NULL,
    verse INTEGER NOT NULL,
    seq INTEGER NOT NULL,
    id TEXT,
    tags TEXT,
    quote TEXT,
    occurrence INTEGER,
    article TEXT NOT NULL,
    PRIMARY KEY (resource, book, chapter, verse, seq)
) STRICT, WITHOUT ROWID;

CREATE INDEX IF NOT EXISTS word_links_article ON word_links (resource, article);

-- A lexicon: a Strong's number (G2316, no letter suffix) or a lemma (its
-- fold_lemma/1 key, as tiffin_lemma_key gives it) to the article that defines
-- it; the article's senses, in order; the verses that use each sense, by the
-- sense's key and the verse's place: the book's number in mise's canon order
-- (GEN 1, MAT 40, as UBS numbers them) × 1,000,000 + chapter × 1,000 + verse
-- (JHN 3:16 → 43003016).
CREATE TABLE IF NOT EXISTS lexemes (
    resource TEXT NOT NULL,
    strong TEXT,
    lemma TEXT NOT NULL,
    article TEXT NOT NULL,
    FOREIGN KEY (resource, article) REFERENCES articles (resource, key)
) STRICT;

CREATE INDEX IF NOT EXISTS lexemes_strong ON lexemes (resource, strong);
CREATE INDEX IF NOT EXISTS lexemes_lemma ON lexemes (resource, lemma);

CREATE TABLE IF NOT EXISTS senses (
    key INTEGER PRIMARY KEY,
    resource TEXT NOT NULL,
    sense INTEGER NOT NULL,
    article TEXT NOT NULL,
    seq INTEGER NOT NULL,
    code TEXT,
    part_of_speech TEXT,
    glosses TEXT NOT NULL CHECK (json_valid(glosses)),
    definition TEXT,
    domains TEXT NOT NULL CHECK (json_valid(domains)),
    UNIQUE (resource, sense),
    FOREIGN KEY (resource, article) REFERENCES articles (resource, key)
) STRICT;

CREATE INDEX IF NOT EXISTS senses_article ON senses (resource, article, seq);

CREATE TABLE IF NOT EXISTS sense_refs (
    key INTEGER NOT NULL,
    place INTEGER NOT NULL,
    PRIMARY KEY (key, place)
) STRICT, WITHOUT ROWID;

-- Plain views: any sqlite3 reads them.

CREATE VIEW IF NOT EXISTS readme AS
SELECT value AS readme FROM tiffin WHERE key = 'readme';

CREATE VIEW IF NOT EXISTS v1_resources AS
SELECT
    r.id,
    CASE
        WHEN EXISTS (SELECT 1 FROM books AS b WHERE b.resource = r.id) THEN 'bible'
        WHEN EXISTS (SELECT 1 FROM notes AS n WHERE n.resource = r.id) THEN 'notes'
        WHEN EXISTS (SELECT 1 FROM articles AS a WHERE a.resource = r.id) THEN 'articles'
        ELSE 'links'
    END AS kind,
    trim(
        iif(EXISTS (SELECT 1 FROM books AS b WHERE b.resource = r.id), 'bible ', '')
        || iif(EXISTS (SELECT 1 FROM notes AS n WHERE n.resource = r.id), 'notes ', '')
        || iif(EXISTS (SELECT 1 FROM articles AS a WHERE a.resource = r.id), 'articles ', '')
        || iif(EXISTS (SELECT 1 FROM word_links AS w WHERE w.resource = r.id), 'links ', '')
        || iif(EXISTS (SELECT 1 FROM senses AS s WHERE s.resource = r.id), 'lexicon', '')
    ) AS parts,
    r.title,
    r.language,
    r.direction,
    r.versification,
    r.copyright,
    r.sha256,
    r.notes_sha256
FROM resources AS r;

CREATE VIEW IF NOT EXISTS v1_files AS
SELECT resource, path, bytes
FROM files;

CREATE VIEW IF NOT EXISTS v1_contents AS
SELECT
    c.resource,
    n.book,
    c.sort,
    CASE c.place WHEN 0 THEN 'intro' WHEN 1 THEN 'chapter' ELSE CASE c.verse WHEN 0 THEN 'title' ELSE 'verse' END END AS scope,
    c.chapter,
    c.verse,
    c.notes
FROM contents AS c
JOIN notes AS n ON n.resource = c.resource AND n.sort = c.sort;

CREATE VIEW IF NOT EXISTS v1_word_links AS
SELECT resource, book, chapter, verse, id, tags, quote, occurrence, article
FROM word_links;

-- `WHERE strong = 'G2316'`, or `lemma = tiffin_lemma_key('θεός')` (the key is
-- decomposed: θεὸς and θεός meet): the entry; glosses and domains are JSON
-- arrays (json_each reads them). The primary key serves lookups by sense and place.
CREATE VIEW IF NOT EXISTS v1_lexemes AS
SELECT resource, strong, lemma, article
FROM lexemes;

CREATE VIEW IF NOT EXISTS v1_senses AS
SELECT resource, sense, article, seq, code, part_of_speech, glosses, definition, domains
FROM senses;

CREATE VIEW IF NOT EXISTS v1_sense_refs AS
SELECT
    s.resource,
    s.sense,
    substr('GENEXOLEVNUMDEUJOSJDGRUT1SA2SA1KI2KI1CH2CHEZRNEHESTJOBPSAPROECCSNGISAJERLAMEZKDANHOSJOLAMOOBAJONMICNAMHABZEPHAGZECMALMATMRKLUKJHNACTROM1CO2COGALEPHPHPCOL1TH2TH1TI2TITITPHMHEBJAS1PE2PE1JN2JN3JNJUDREVTOBJDTESGWISSIRBARLJES3YSUSBEL1MA2MA3MA4MA1ES2ESMANPS2ODAPSSEZA5EZ6EZDAGPS32BALBAJUBENO1MQ2MQ3MQREP4BALAOFRTBAKOTHINTCNCGLOTDXNDXXXAXXBXXCXXDXXEXXFXXG', (r.place / 1000000 - 1) * 3 + 1, 3) AS book,
    r.place / 1000 % 1000 AS chapter,
    r.place % 1000 AS verse,
    r.place
FROM sense_refs AS r
JOIN senses AS s ON s.key = r.key;

CREATE VIEW IF NOT EXISTS v1_article_refs AS
SELECT resource, article, kind, book, chapter, verse, to_chapter, to_verse
FROM article_refs;

-- Every verse's place and bytes.
CREATE VIEW IF NOT EXISTS v2_verses AS
SELECT resource, book, chapter, verse, verse_end, span_start, span_end
FROM toc
WHERE kind = 'verse';

-- Search: `WHERE search MATCH '…' ORDER BY rank`. search reads as NULL: it is only the index.
CREATE VIEW IF NOT EXISTS v2_verse_search AS
SELECT t.resource, t.book, t.chapter, t.verse, t.verse_end, f.text AS search, f.rank AS rank
FROM verse_text AS f
JOIN toc AS t ON t.id = f.rowid;

-- `WHERE search MATCH 'g2316'`: the verses that hold a Strong's number.
CREATE VIEW IF NOT EXISTS v2_word_search AS
SELECT t.resource, t.book, t.chapter, t.verse, t.verse_end, f.word_text AS search
FROM word_text AS f
JOIN toc AS t ON t.id = f.rowid;

CREATE VIEW IF NOT EXISTS v2_notes AS
SELECT
    resource, book, scope, chapter, verse, to_chapter, to_verse, id, quote, occurrence, support,
    heading, fields, body_start, body_end
FROM items;

-- search is heading and body; `heading MATCH` narrows to headings.
CREATE VIEW IF NOT EXISTS v2_note_search AS
SELECT
    i.resource, i.book, i.scope, i.chapter, i.verse, i.to_chapter, i.to_verse, i.id, i.heading,
    f.note_text AS search, f.heading AS heading_search, f.rank AS rank
FROM note_text AS f
JOIN items AS i ON i.item = f.rowid;

CREATE VIEW IF NOT EXISTS v2_articles AS
SELECT resource, key, title, fields, size
FROM articles;

CREATE VIEW IF NOT EXISTS v2_article_search AS
SELECT a.resource, a.key, a.title, f.article_text AS search, f.rank AS rank
FROM article_text AS f
JOIN articles AS a ON a.article = f.rowid;

-- Bodies: these call tiffin_ functions and need tiffin. tiffin_slice(data, start, from, to)
-- inflates one chunk and returns the part of [from, to) it holds; a body is its chunks' parts in order.

CREATE VIEW IF NOT EXISTS tiffin_books AS
SELECT b.resource, b.book, b.path, b.canonical_path, b.sort, (
    SELECT group_concat(tiffin_inflate(data), '')
    FROM (
        SELECT data FROM chunks
        WHERE resource = b.resource AND part = 'bible' AND book = b.book
        ORDER BY chunk
    )
) AS usfm
FROM v1_books AS b
WHERE EXISTS (SELECT 1 FROM chunks
              WHERE resource = b.resource AND part = 'bible' AND book = b.book);

CREATE VIEW IF NOT EXISTS tiffin_verses AS
SELECT resource, book, chapter, verse, verse_end, usfm, tiffin_text(usfm, 'reader') AS text
FROM (
    SELECT t.resource, t.book, t.chapter, t.verse, t.verse_end, (
        SELECT group_concat(tiffin_slice(c.data, c.start, t.span_start, t.span_end), '')
        FROM (
            SELECT data, start FROM chunks
            WHERE resource = t.resource AND part = 'bible' AND book = t.book
              AND start < t.span_end AND "end" > t.span_start
            ORDER BY chunk
        ) AS c
    ) AS usfm
    FROM toc AS t
    WHERE t.kind = 'verse'
    LIMIT -1
);

-- A row per verse and per psalm title (verse 0). words: a JSON array, one object per original word (strong, lemma, morph, content,
-- occurrence, occurrences, position, text, targets: the verse text's words under words/1, from 0).
CREATE VIEW IF NOT EXISTS tiffin_verse_words AS
SELECT resource, book, chapter, verse, verse_end, tiffin_words(usfm) AS words
FROM (
    SELECT t.resource, t.book, t.chapter, t.verse, t.verse_end, (
        SELECT group_concat(tiffin_slice(c.data, c.start, t.opening, t.span_end), '')
        FROM (
            SELECT data, start FROM chunks
            WHERE resource = t.resource AND part = 'bible' AND book = t.book
              AND start < t.span_end AND "end" > t.opening
            ORDER BY chunk
        ) AS c
    ) AS usfm
    FROM toc AS t
    WHERE t.kind IN ('title', 'verse')
    LIMIT -1
);

CREATE VIEW IF NOT EXISTS tiffin_notes AS
SELECT
    resource, book, scope, chapter, verse, to_chapter, to_verse, id, quote, occurrence, support,
    heading, fields, usfm, tiffin_markdown(usfm) AS markdown, tiffin_text(usfm) AS text
FROM (
    SELECT i.*, (
        SELECT group_concat(tiffin_slice(c.data, c.start, i.body_start, i.body_end), '')
        FROM (
            SELECT data, start FROM chunks
            WHERE resource = i.resource AND part = 'notes' AND book = i.book
              AND start < i.body_end AND "end" > i.body_start
            ORDER BY chunk
        ) AS c
    ) AS usfm
    FROM items AS i
    LIMIT -1
);

CREATE VIEW IF NOT EXISTS tiffin_articles AS
SELECT resource, key, title, fields, usfm, tiffin_markdown(usfm) AS markdown, tiffin_text(usfm) AS text
FROM (SELECT resource, key, title, fields, tiffin_inflate(body) AS usfm FROM articles LIMIT -1);
