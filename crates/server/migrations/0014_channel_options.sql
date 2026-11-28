-- Channel types (#18), slow mode (#21), bot trap (#27); removed link previews (#23).
ALTER TABLE channels ADD COLUMN channel_type TEXT NOT NULL DEFAULT 'text';
ALTER TABLE channels ADD COLUMN slow_mode INTEGER NOT NULL DEFAULT 0;
ALTER TABLE channels ADD COLUMN bot_trap INTEGER NOT NULL DEFAULT 0;
ALTER TABLE message_embeds ADD COLUMN suppressed INTEGER NOT NULL DEFAULT 0;
-- Read-only channels were announcements; read_only stays set and keeps enforcing, so nobody's rights change.
UPDATE channels SET channel_type = 'announcement' WHERE read_only = 1 AND kind = 'text';
