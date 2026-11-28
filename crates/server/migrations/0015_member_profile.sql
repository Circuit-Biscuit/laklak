-- Per-space profile (#30): a picture and About me shown in one space instead of your own.
ALTER TABLE members ADD COLUMN avatar_id INTEGER REFERENCES uploads(id) ON DELETE SET NULL;
ALTER TABLE members ADD COLUMN about TEXT;
