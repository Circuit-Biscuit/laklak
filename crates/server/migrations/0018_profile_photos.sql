-- Profile photos (#31): up to five images on your account profile, in your order. The files are uploads with
-- used = 1; removing a photo releases its upload to the GC, deleting the upload drops the row.
CREATE TABLE profile_photos (
    upload_id INTEGER PRIMARY KEY REFERENCES uploads(id) ON DELETE CASCADE,
    user_id   INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    position  INTEGER NOT NULL
);
CREATE INDEX profile_photos_user ON profile_photos(user_id, position);
-- A report of a profile photo: photo = 1, message_id holds the photo's upload id, channel_id is 0.
ALTER TABLE reports ADD COLUMN photo INTEGER NOT NULL DEFAULT 0;
