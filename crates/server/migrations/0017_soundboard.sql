-- Soundboard (#10). A starter sound has a `starter` key (clip bundled in the server, see sounds.rs) and no upload;
-- its NULL name means "show the starter's name in the reader's language".
CREATE TABLE sounds (
    id          INTEGER PRIMARY KEY,
    space_id    INTEGER NOT NULL REFERENCES spaces(id) ON DELETE CASCADE,
    name        TEXT,
    starter     TEXT,
    upload_id   INTEGER REFERENCES uploads(id) ON DELETE SET NULL,
    duration_ms INTEGER NOT NULL DEFAULT 0,
    volume      INTEGER NOT NULL DEFAULT 100,
    added_by    INTEGER,
    created_at  INTEGER NOT NULL
);
CREATE INDEX sounds_space ON sounds(space_id);
-- Use soundboard (1 << 19) is on for @everyone, in existing Spaces too.
UPDATE spaces SET everyone_permissions = everyone_permissions | 524288;
INSERT INTO sounds (space_id, starter, created_at)
SELECT s.id, k.column1, 0 FROM spaces s,
    (VALUES ('applause'), ('crickets'), ('drumroll'), ('sad_trombone'), ('victory'), ('rimshot')) k;
