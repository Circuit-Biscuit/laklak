-- Search folds the Turkish dotless i: unicode61 folds İ but leaves ı alone.
-- FTS indexes a generated column with ı→i; queries are folded the same way in fts_query.
ALTER TABLE messages ADD COLUMN content_fold TEXT GENERATED ALWAYS AS (replace(content, 'ı', 'i')) VIRTUAL;
DROP TRIGGER messages_fts_ai;
DROP TRIGGER messages_fts_ad;
DROP TRIGGER messages_fts_au;
DROP TABLE messages_fts;
CREATE VIRTUAL TABLE messages_fts USING fts5(
    content_fold, content = 'messages', content_rowid = 'id', tokenize = 'unicode61 remove_diacritics 2'
);
CREATE TRIGGER messages_fts_ai AFTER INSERT ON messages BEGIN
    INSERT INTO messages_fts(rowid, content_fold) VALUES (new.id, new.content_fold);
END;
CREATE TRIGGER messages_fts_ad AFTER DELETE ON messages BEGIN
    INSERT INTO messages_fts(messages_fts, rowid, content_fold) VALUES ('delete', old.id, old.content_fold);
END;
CREATE TRIGGER messages_fts_au AFTER UPDATE OF content ON messages BEGIN
    INSERT INTO messages_fts(messages_fts, rowid, content_fold) VALUES ('delete', old.id, old.content_fold);
    INSERT INTO messages_fts(rowid, content_fold) VALUES (new.id, new.content_fold);
END;
INSERT INTO messages_fts(messages_fts) VALUES ('rebuild');
