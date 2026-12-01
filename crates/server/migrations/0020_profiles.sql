-- Profiles: the full profile page. Everything is new, so old data stays as it was; people without a row here
-- have the default look (Splash, every block on) and no games.

-- Look, facts, interests, the text block and hidden badges, as JSON (`profiles::Stored`). The uploaded
-- background is a column so the uploads GC and foreign keys see it.
CREATE TABLE profiles (
    user_id   INTEGER PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
    data      TEXT    NOT NULL DEFAULT '{}',
    bg_upload INTEGER REFERENCES uploads(id) ON DELETE SET NULL
);

-- Up to six favourite games, in order. A Steam game has `appid`; others a name with a colour or an uploaded
-- cover. Rank, role and hours are self-reported. Looking for group is on while lfg_until is in the future.
CREATE TABLE profile_games (
    user_id      INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    position     INTEGER NOT NULL,
    appid        INTEGER,
    name         TEXT    NOT NULL,
    color        TEXT    NOT NULL DEFAULT '',
    cover_upload INTEGER REFERENCES uploads(id) ON DELETE SET NULL,
    rank         TEXT    NOT NULL DEFAULT '',
    role         TEXT    NOT NULL DEFAULT '',
    hours        INTEGER NOT NULL DEFAULT 0,
    lfg_until    INTEGER,
    PRIMARY KEY (user_id, position)
);
CREATE INDEX profile_games_appid ON profile_games(appid);

-- Activity counted for badges from now on: time in calls, streams started, the most people watching one stream.
CREATE TABLE user_stats (
    user_id       INTEGER PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
    voice_ms      INTEGER NOT NULL DEFAULT 0,
    streams       INTEGER NOT NULL DEFAULT 0,
    best_audience INTEGER NOT NULL DEFAULT 0
);

-- "Usually online": the hours (since 1970, UTC) someone was seen online, kept four weeks.
CREATE TABLE online_hours (
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    hour    INTEGER NOT NULL,
    PRIMARY KEY (user_id, hour)
) WITHOUT ROWID;
CREATE INDEX online_hours_hour ON online_hours(hour);

-- When each automatic badge was first seen earned (badge key, e.g. word_streak_7).
CREATE TABLE badges_earned (
    user_id   INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    badge     TEXT    NOT NULL,
    earned_at INTEGER NOT NULL,
    PRIMARY KEY (user_id, badge)
) WITHOUT ROWID;

-- Badges a space's admins make and give. A picture is an upload (used = 1) or one of the app's icons.
CREATE TABLE space_badges (
    id          INTEGER PRIMARY KEY,
    space_id    INTEGER NOT NULL REFERENCES spaces(id) ON DELETE CASCADE,
    name        TEXT    NOT NULL,
    description TEXT    NOT NULL DEFAULT '',
    color       TEXT    NOT NULL,
    icon        TEXT    NOT NULL DEFAULT 'star',
    image_id    INTEGER REFERENCES uploads(id) ON DELETE SET NULL,
    created_by  INTEGER,
    created_at  INTEGER NOT NULL
);
CREATE INDEX space_badges_space ON space_badges(space_id);
CREATE TABLE space_badge_grants (
    badge_id INTEGER NOT NULL REFERENCES space_badges(id) ON DELETE CASCADE,
    user_id  INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    given_at INTEGER NOT NULL,
    given_by INTEGER,
    PRIMARY KEY (badge_id, user_id)
);
CREATE INDEX space_badge_grants_user ON space_badge_grants(user_id);
