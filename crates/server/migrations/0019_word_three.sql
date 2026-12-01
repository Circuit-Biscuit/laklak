-- Daily Word: three words a day per language, and two clues per word. `word` is 1..3; rows from before have
-- word = 0 (that day's single word). clue_letter is the revealed letter's position (from 0), clue_hint the hint.
CREATE TABLE word_plays_new (
    user_id     INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    lang        TEXT    NOT NULL,
    day         INTEGER NOT NULL,
    word        INTEGER NOT NULL DEFAULT 0,
    guesses     TEXT    NOT NULL DEFAULT '[]',
    hard        INTEGER NOT NULL DEFAULT 0,
    solved      INTEGER NOT NULL DEFAULT 0,
    finished_at INTEGER,
    space_id    INTEGER,
    clue_letter INTEGER,
    clue_hint   INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (user_id, lang, day, word)
);
INSERT INTO word_plays_new (user_id, lang, day, guesses, hard, solved, finished_at, space_id)
    SELECT user_id, lang, day, guesses, hard, solved, finished_at, space_id FROM word_plays;
DROP TABLE word_plays;
ALTER TABLE word_plays_new RENAME TO word_plays;
CREATE INDEX word_plays_day ON word_plays(lang, day);
