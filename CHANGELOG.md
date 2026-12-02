# Changelog

<!-- Every entry starts with a bold lead phrase that reads on its own (the app's Settings › What's new lists only
     that phrase). Text for server operators goes under "### For people who run or build Laklak"; the app hides
     sections whose heading starts with "For people who". -->

## Unreleased

### Changed

- **Smoother screen shares.** Streams you watch now play 150 ms behind, so a short stutter on the sharer's side or
  the network is smoothed out instead of freezing the picture. Voice and cameras stay as quick as before.

## [0.16.1] — 2026-12-02

### Changed

- **Your whole profile is edited in one place.** Edit profile on your profile page now also has your picture, display
  name, status and photos (on About you), and a new In a space tab for your nickname, picture, status and About in
  one space. Settings › Profile shows your card with Edit profile and Open profile, and Edit Space Profile in a
  space's menu opens the In a space tab. Every Edit profile button opens the same editor.
- **Profile cards show your look.** The card you get by clicking a name uses your profile background as its banner and
  your avatar frame, instead of a flat colour.
- **Nicknames on cards and profiles.** In a space where someone has a nickname, their card and profile page show it
  first, with their own name next to the username.

## [0.16.0] — 2026-12-01

### Added

- **Turn echo cancellation and automatic gain control off.** Settings › Voice & video has a switch for each. With both
  off and noise suppression off too, your mic is sent at music quality, for playing live music to your friends.
- **Resize the member list.** Drag its left edge, like the channel list's right edge; double-click resets it.
- **Video only in calls.** A switch at the top of a call hides everyone without a camera or stream; they fold into one
  strip that still shows who's talking. Remembered on this device.
- **Invite to voice and Open chat on voice channels.** Two small buttons beside the gear: one opens the invite sheet
  for that channel (the link brings new people straight into it), the other opens the channel's chat.
- **Profiles.** Open profile on someone's card fills the main area with their profile; the member list stays. A
  header in their background with a framed avatar, languages, time zone with usual online hours, country and
  pronouns, then About and interests, what you have in common (spaces and games), their games, and their showcase:
  badges, Daily Word, photos and a text block, in the order they chose. On phones it's one column.
- **Edit your profile with a live preview.** Pick a background, accent colour, avatar frame and featured badge,
  switch blocks off and drag them into order, fill in the facts and interests, and see it as others will before
  you save.
- **Favourite games.** Search the Steam store and pick up to six, with their covers; games not on Steam can be added
  by name with a colour or your own cover. Add your rank, main role and hours, and switch on Looking for group: it
  ends when you join a call or after three hours.
- **Badges.** Laklak hands them out for Daily Word streaks and wins, hours in calls, streaming and the year you
  joined, shows how rare each one is and how far you are from the next; some unlock avatar frames. Hide any of
  them from your profile.
- **Space badges.** People who can manage a space make badges with a name, picture and colour and give them to
  members, from a profile or Space settings › Badges, and can take them back.
- **Who plays…?** Pick a game on top of the member list: people looking for a group come first, then everyone who
  plays it by rank. Their profile card leads with that game.

### Changed

- **Daily Word: three words a day, and clues.** Each language now has three words a day, played one after the
  other; your day's points (and the result posted to your space) come once all three are done. Stuck? Show a letter
  or get a hint, a short description of the word, for a point each.
- **Calls fill the screen.** Tiles share the whole call area as a grid instead of one row: streams and cameras take
  four cells, everyone else one. Talking doesn't move anyone; the mint ring shows it.
- **New stream controls.** Move the mouse over a stream: pop out sits top right; volume, quality and full screen run
  along the bottom, and the quality menu shows what you receive. Stop watching moves to the call bar, and the row of
  people under a stream folds away with its handle. Drag that row's top edge to make it as tall as you like.
- **The voice card says where you are.** "Space / Channel · time" gets its own line, and the connection signal is a
  real button next to the gear, tinted by how good your connection is.

### Fixed

- **Screen share sound works on Windows.** The desktop app now captures the sound itself: share a window and viewers
  hear only that program; share a whole screen and they hear your computer without the call, so nobody hears themselves
  back. Needs Windows 10 (version 2004) or newer.
- **The in-game overlay shows on the game's monitor.** It used to open on the monitor Laklak was on.
- **Smoother screen shares while gaming.** Where the graphics card can encode H.264, screen shares now use it instead of
  the processor, so sharing at 1440p no longer drags your game and the stream down.
- **The photo viewer's close button is reachable in the desktop app.** It sat under the title bar.
- **The talking ring around small call tiles shows in full.** Its top and bottom were cut off.
- **No more extra "sharing your screen" bar in the Windows app.** Stop a share from the call bar.
- **Daily Word: letters flip in place.** The reveal animation no longer throws the row out of the window.
- **The member list shows on phones.** The members button in a channel did nothing there.

### For people who run or build Laklak

- **Profiles need the server update.** Migration 0020 adds the profile, game, badge and activity tables (time
  in calls, streams, the hours people are online, kept four weeks); existing data is untouched. New routes:
  `GET /api/users/{id}/profile`, `PUT /api/me/profile`, `/api/spaces/{id}/badges`, `/api/spaces/{id}/games`,
  `/api/spaces/{id}/players`.
- **The server calls Steam's store search.** `GET /api/games/search` asks `store.steampowered.com` for game
  names (cached ten minutes, at most 60 calls a minute); the apps load covers straight from Steam's CDN.

## [0.15.5] — 2026-11-30

### Changed

- **The inverted logo is an app icon.** Pick it with the other app icons in Settings › Appearance; the tray shows
  your app icon again. The separate Tray icon setting is gone.

## [0.15.4] — 2026-11-30

### Fixed

- **Security update for calls.** The server's call encryption uses a maths library that had a bug on some
  processors (RUSTSEC-2026-0620). Updated to the fixed version. Server update.

## [0.15.3] — 2026-11-30

### Changed

- **Choose your tray icon.** Settings › Appearance › Tray icon: the inverted logo from 0.15.2 (still the default) or
  the same icon as the app, as before. Desktop app only; macOS keeps the app icon.

### Fixed

- **Smoother screen shares for viewers.** Since 0.13 the server misjudged how much video it could send each viewer,
  so streams climbed to full quality slowly and stuttered. It measures properly again. Server update.

## [0.15.2] — 2026-11-29

### Changed

- **A brighter tray icon.** With the Classic app icon, the icon next to the clock is now the logo inverted: a purple to
  turquoise tile with a dark L, so it stands out among the grey tray icons. The app icon itself and macOS stay as they were.

### Fixed

- **No soundboard button on older servers.** On a server still running 0.14, owners and admins saw a soundboard
  button that couldn't play anything, and a Sounds tab whose uploads failed with error 405. Both now appear once
  the server runs 0.15 or later.
- **Sharing with sound no longer fails silently.** When Windows refuses to capture your computer's sound, the whole
  share used to not start, with no message, until Share sound was turned off. Laklak now says so and offers
  "Share without sound" right there.

## [0.15.1] — 2026-11-29

### Fixed

- **Your call shows in the voice card again.** In 0.15.0 the line under your name could stay on "Online" during a
  call, without the signal icon for your connection. It shows the channel, the call time and the icon again.

## [0.15.0] — 2026-11-29

### New

- **Soundboard in your voice card.** The new button between screen share and leave opens your Space's sounds: click
  one and everyone in your call hears it, each at their own soundboard volume; the ear plays it only for you first.
  Right-click a sound to make it a favorite. One sound at a time, then a 3 second wait. Whoever plays a sound shows
  its name on their tile and in the channel list. Settings › Voice & video has "Hear soundboard sounds" and the
  soundboard volume; muting someone for you silences their sounds too.
- **Sounds in Space settings.** People with the new Manage sounds permission upload MP3, OGG or WAV clips (up to 5
  seconds and 1 MB, 24 per Space), rename them, set each one's level for everyone and delete them. Every Space starts
  with six Laklak starter sounds. Use soundboard (on for everyone) can be turned off per role or per channel in Roles
  › Voice.
- **Photos on your profile.** Add up to five photos under About me in Settings › Profile and drag them into order.
  They show as a row in your profile card, the same in every space; click one to see it whole, with arrows (or ← →) to
  the others, Save photo and Copy photo. People you blocked don't see them.
- **Report a profile photo.** In the photo viewer, ⋯ › Report photo… sends it to the server's admins. In Settings ›
  Reports they see the photo and can remove just that one, without touching the rest of the profile.
- **See who's talking without leaving your game.** The desktop app can show your call and your DMs and @mentions on
  top of a game; turn it on in Settings › Overlay. Clicks go through to the game. Press Shift + F1 to unlock it: mute,
  deafen or leave, drag the boxes, or jump to a message. It works when the game runs borderless or windowed (Windows,
  macOS, Linux on X11).

### Fixed

- **GIFs you upload stay still too.** With Play GIFs automatically off, uploaded GIFs in chat now wait to be pointed at,
  like GIFs from links and the GIF picker.

### For people who run or build Laklak

- **Soundboard storage.** Migration 0017 adds the `sounds` table, gives every existing Space the six Laklak starter
  sounds and turns on the new Use soundboard permission for @everyone. The starter clips are built into the server;
  uploaded sounds are ordinary files in the data folder and go with the usual clean-up when a sound is deleted.
- **Database migration 0018** adds `profile_photos` and `reports.photo`. `GET /api/users/{id}/photos` lists someone's
  profile photos (for people who share a space or a DM with them; an empty list for people they blocked), `PATCH /api/me`
  takes `photos` (upload ids in order, at most 5, JPG/PNG/WebP/GIF up to 8 MB) and `ServerInfo.photos` tells apps the
  server has them. Removed photos go to the uploads clean-up like replaced avatars.
- **Photo reports:** `POST /api/users/{id}/photos/{photo}/report` (same body as a message report) files a report with
  `photo: true` and the photo's upload id as `message_id`; `Report.photo_url` is set while the photo is still on the
  profile. Resolving it with `delete` removes just that photo (resolution `photo_removed`). Admin apps before 0.15 show
  it as an empty message report whose Delete removes the photo.

## [0.14.0] — 2026-11-29

### New

- **Laklak speaks Turkish and German.** Settings › Language (or the globe on the sign-in page) switches the whole app
  between English, Türkçe and Deutsch; German is still in beta. What's new is translated too, older versions stay in
  English.
- **What's new after an update.** When Laklak updates, a window shows what changed since the version you used
  last. Tick "Don't show this after updates" to stop it. Settings › What's new turns it back on and lists every
  version, one line per change: click a line for the details, or the version number at the bottom of the settings
  to get there.
- **Duplicate a channel.** Right-click a channel › Duplicate Channel makes an empty copy with the same name, topic,
  category and permissions (read-only too, if the original is).
- **Hear when someone goes live.** In your call, a short rising sound plays when someone starts sharing their screen
  and a falling one when they stop. Settings › Notifications › Sounds turns them off with the others.
- **See when it's the connection:** the signal icon in your voice card shows your connection in green, yellow or red;
  click it for ping, packet loss, jitter, what you send and receive, and a button that copies the details for bug
  reports. Others see a badge on your tile only when your line is bad.
- **Watch screen shares when you want to.** A share in your call shows as a card until you click Watch stream, and
  nothing downloads until then; Stop watching sits top right. When someone starts streaming you hear a short sound and
  get a card with Watch. Both are switches in Settings › Voice & video: "Open screen shares automatically" (off by
  default) and "Tell me when someone starts streaming".
- **Change devices where you are:** right-click (or long-press on a phone) the mic, headset or camera button in the
  voice card for its devices, with a live mic level, noise suppression, your overall volume and camera quality. A
  plain click still mutes, deafens or turns the camera on.
- **Hear when someone starts watching your stream:** a short two-note sound while you share.
- **Pop out a stream:** while you watch someone's screen, Pop out moves it into a small window that stays on top of
  your game, and a card in Laklak brings it back. On Android, leave the app while watching and the system's small
  window takes over.
- **Screen share presets:** click the lit screen button while you share for Text & detail, Smooth gaming, Low
  bandwidth and your own saved presets, the Share sound switch and the full settings. Presets you save follow you to
  your other devices.
- **Volume per person:** right-click someone in your call (in the channel list or on their tile) for their volume,
  0–200%, a separate volume for their stream, and Mute just for you. It's saved to your account and follows you to
  every device.
- **Moderators can mute someone for everyone or disconnect them** from a call (new Mute members and Move members
  permissions); the mute stays until a moderator lifts it.
- **Copy a link to a message.** Right-click a message › Copy Message Link. Clicking the link in a chat, or opening it in a browser, goes straight to the message.
- **Favorites.** Right-click a channel › Add to Favorites puts it at the top of its space. Settings › Notifications › Only favorites notify keeps the other channels quiet: they still show what's unread, and direct messages and @mentions always get through. Saved to your account, so your phone and PC match.
- **Remove a link preview.** Right-click your own message › Remove Link Preview hides its previews for good, also after you edit it.
- **Announcement and Rules channels.** Creating a channel now offers Text, Voice, Announcement and Rules. In an announcement channel only the roles you pick can post (Permissions opens right after); everyone else reads and reacts. A rules channel is read-only, new members land there first, and "I've read it" takes them on to the chat. Both sit at the top of their category, with a real megaphone and a book for icons. Read-only channels you already have are announcement channels now and work as before.
- **Bot trap.** Edit channel › Bot trap turns a channel into a trap for spam bots: whoever posts there is banned at once and their messages from the last hour are deleted. People with Manage messages are never caught. The channel gets a warning mark, a banner and a warning in the message box, and the app asks before you post. Catches show in Space settings › Bans, where Unban works as usual.
- **Slow mode.** Edit channel › Slow mode makes people wait between messages, from 5 seconds to an hour; the message box shows how long is left. People with Manage messages aren't slowed down.
- **Mouse back and forward buttons** move between the channels and spaces you visited, like a browser.
- **Privacy & safety** in Settings: choose who can message you (people in your spaces, or nobody) and who can call you (same as messages, or nobody), and whether others see you typing. Chats you already have stay open. The Blocked list moved here from My account.
- **Quiet a big space:** right-click a space › Privacy in This Space to stop DMs and calls from its members, unless you share another space with them.
- **A profile per space:** right-click a space › Edit Space Profile to give yourself a different picture and About me there, next to the nickname and status you could already set, with a preview. Only people in that space see them; Reset to main profile goes back to your usual ones.
- **Search filters you can type:** from:, in:, has: (image, file, link, video), mentions:, before: / after: / on: a date, and pinned:. Each turns into a chip, with people and channels suggested as you type. Put words in "quotes" for an exact phrase, -word leaves a word out, and the words you looked for are highlighted in the results.

### Changed

- **The lit screen button opens the share menu.** While you share, clicking it opens the share popover instead of
  stopping the share. Stop sharing is its last row, and stays in Stream settings. The built-in presets are now Text
  & detail (1080p, 15 fps), Smooth gaming (720p, 60 fps) and Low bandwidth (720p, 30 fps).
- **Pin notes can go.** Hover "… pinned a message" and click the bin, or right-click it › Delete Note; whoever
  pinned it and anyone with Manage messages can. Unpinning a message now removes its note too.
- **People in voice channels are listed A–Z**, so nobody jumps around when they join, talk or go live. In a call
  your own tile stays first.
- **Bigger status badges.** The dot on avatars is larger, so its shape (dot, moon, bar, ring) reads at a glance,
  not only its colour.
- **Share sound on and off while live.** In Stream settings, Share audio now mutes or unmutes the screen's sound at
  once, without picking the window again. If the share started without sound, "Share again with sound" asks for the
  window once more.
- **GIFs stay still** in chat until you point at them or open them. Settings › Appearance › Play GIFs automatically brings back the old way.

### Fixed

- **App sounds play on your chosen speakers.** Message, join, mute and other Laklak sounds used the system's default
  output even when Settings › Voice & video picked another; now they follow it (except in Safari, which can't).

### For people who run or build Laklak

- **Screen shares only go to people who watch them.** The call server forwards a screen share and its sound only to
  apps that asked to watch it; apps before 0.15 still get every share, so mixed versions keep working.
- **Two new role permissions, Mute members and Move members** (Voice group). Owners and administrators have them;
  give them to moderator roles in Space settings › Roles. Server mutes live in the server's memory: a restart lifts
  them.
- **Database migration 0014** runs on start: channels get a type (`text`, `announcement`, `rules`), slow mode and a bot trap switch; link previews can be removed. Channels that were read-only become announcement channels and keep who can post in them. `CreateChannel` takes `channel_type`; `UpdateChannel` takes `channel_type`, `slow_mode` (0–21600 seconds) and `bot_trap`.
- **Older apps and the bot trap:** apps from before this release (Android until its next update) show no warning in a trap channel, so their users are banned without being asked first. Name and describe trap channels so nobody posts by mistake.
- **Slow mode answers 429** with `code: "slow_mode"` and `retry_after_ms` when someone posts too soon. Older apps show the message as an error.
- **Search API filters:** `/api/search` also takes `has` (image, file, link, video), `mentions` (a user id), `pinned=true`, and `since` / `until` (unix ms); `q` understands "quoted phrases" and -word. `before` is still the paging cursor.
- **Migration 0015** adds `members.avatar_id` and `members.about` (profile per space). `Member` and `PATCH /api/spaces/{id}/members/{user}` gain `avatar` and `about`.
- **Privacy is enforced by the server:** the synced settings `dm_from`, `calls_from` and `dm_blocked_spaces` are checked when a DM is opened, on its first message, on rings and when starting a 1:1 call; refusals are 403 with `code` `dm_closed` or `call_closed`. Saving settings now keeps the keys an app doesn't send, so older apps no longer erase settings they don't know; accounts without these keys keep today's rules.

## [0.13.3] — 2026-11-28

### Added

- **Device presets** for people who switch between microphones, headsets, speakers and cameras (streamers, desk vs.
  couch). A preset holds a mic and an output, and optionally a camera, input mode and noise suppression ("Keep"
  leaves those as they are). Make them in Settings › Voice & video: "Save current setup", then name it and pick an
  icon, a colour and a keybind; drag to reorder.
- **Switch from the voice card:** a line at the bottom of the card shows the preset in use and its devices. Click it
  for the list (arrow keys, Enter or 1–9 work too). Picking a device by hand marks the preset "edited", with Update,
  Save as new and Revert in the menu. An unplugged device shows in yellow.
- **Switch without looking:** a keybind per preset and a "Next device preset" keybind (global in the desktop app),
  and presets in the Ctrl+K quick switcher. Each switch plays a short sound and shows what changed, with a button to
  go back. A device that isn't connected is skipped and the toast says so.

### Changed

- **Jost for all text** instead of Inter, which read too much like Discord. Fredoka stays for the space name and
  channel welcome. Shipped with the app, Turkish letters included.

## [0.13.2] — 2026-11-28

### Security

- **Sign-in tokens stay out of URLs.** The app's live connection used to carry your sign-in token in its address
  (`/gateway?token=…`), so web server and proxy logs kept a copy. Now the app connects to `/gateway` and sends the
  token as its first message, when the server supports it (older servers keep getting the old form). Servers still
  accept the old form from apps up to 0.13. Operators: once nobody uses 0.13 or older, nothing secret is logged; until
  then, drop `token` from your access logs (the Caddy config in `deploy/` does).
- **One-script install** (`deploy/install.sh`, docs/DEPLOY.md › One script): on a fresh Ubuntu or Debian server,
  the latest release (checksum checked) behind Caddy's HTTPS, a firewall, call socket buffers, logs kept two weeks,
  automatic security updates and nightly backups, optionally encrypted off-site with restic. Run it again to
  upgrade, with the previous version kept for rollback. `deploy/cloud-init.yaml` does it on a new cloud server's
  first boot.
- **Security headers on the web app:** scripts only from the server itself (a Content-Security-Policy with the hash
  of the app's loader, worked out again whenever the app is updated), so a script slipped into a page can't run; no
  embedding in other sites (`frame-ancestors 'none'`, `X-Frame-Options`), no MIME sniffing, the origin only as
  referrer, and camera, microphone and screen sharing for this site only. A proxy's own headers take precedence.
- **Two-factor sign-in.** Under Settings › My account, scan a QR code with an authenticator app (Google or Microsoft
  Authenticator, Aegis, 1Password and others): signing in then asks for its code as well as your password, so a
  stolen password alone isn't enough. You get 8 single-use recovery codes for a lost phone. Resetting a password by
  e-mail asks for the code too; a server admin's temporary password turns it off.
- **Report a message, block someone.** Right-click a message › Report Message… sends it to the server's admins with
  a reason (the author isn't told who). Server admins get a notice and Settings › Reports, with a copy of each
  reported message: dismiss it, delete the message, or suspend the author (signed out everywhere, can't sign in until
  the suspension is lifted). Blocking someone (right-click them › Block…) stops their direct messages and calls to
  you, and folds their messages away ("Show" opens one); Settings › My account lists who you blocked.
- **Open sign-up confirms e-mail addresses.** On a server where anyone may sign up and that can send e-mail, a new
  account needs an e-mail address, confirmed with a code mailed to it; changing it later needs a code for the new
  one. Invite-only servers are unchanged. The server warns at startup when sign-up is open but it can't send mail.
- **Limits per visitor address** on sign-ups (`LAKLAK_SIGNUPS_PER_IP_HOUR`, default 20 an hour), failed sign-ins,
  password reset requests and codes, e-mail codes and Nextcloud sign-ins, so one machine can't make accounts in bulk
  or guess passwords across many accounts. Behind a proxy on the same machine, the visitor is the last
  `X-Forwarded-For` address; private and local addresses aren't limited.
- **Dependency audit:** every change is checked against the RustSec list of vulnerable crates.

### New

- **Calls through a relay (TURN)** for networks that block the call ports (some offices, hotels, mobile networks):
  the apps fall back to the relay by themselves. Operators: set `LAKLAK_TURN_URLS` and `LAKLAK_TURN_SECRET` (coturn's
  `static-auth-secret`); the one-script install sets up coturn on UDP/TCP 3478 and TLS 5349, relaying only to the
  server itself.
- **Watchdog** (one-script install): every 5 minutes it checks that Laklak answers, here and over HTTPS, the
  certificate, its services, the disk and the backups, and posts problems to an ntfy.sh topic or a Discord or Slack
  webhook (`ALERT_URL`). `/health` now also asks the database.

### Changed

- **You and your call in one card**, at the top of the channel list under the space name (the user bar and the
  voice panel at the bottom are gone). Out of a call: your name and status, mic, headset and settings. In a call the
  status line shows the room and how long you've been in it ("General · 12:04", click it to go there) and a second
  row holds mic, headset, camera, screen and hang up. Mic and headset are mint while they're open, grey out of a
  call and red with a slash when muted; camera and screen turn mint when on. Joining, the card grows and the buttons
  pop in one after another (under a second); Reduce motion turns that off.
- **Mint for everything live:** voice connected, camera, screen sharing, the talking ring, online dots and the add
  space button use mint instead of green, with dark text on it.
- **Splash for everyone on plain Dark.** Splash has been the default look for new installs; accounts still on the
  old default (Dark, no colour theme) move to it once. Any other theme you picked stays.
- **Avatars in Splash** (people without a picture) use its four accents: turquoise, pink, yellow and mint.
- **The design's fonts:** Inter for all text and Fredoka for the space name and channel welcome, both shipped with
  the app instead of falling back to Segoe UI or the system font.

## [0.13.1] — 2026-11-27

### New

- **Calls carry about five times more people per server.** The call server used to do work for everyone in a
  call anywhere on the server whenever any audio arrived, so one server gave out below 100 people in calls. Now its
  work follows each call. In a load test, a 4-core server with `LAKLAK_MEDIA_THREADS=4` carried 400 people in calls of
  five, a fifth of them on camera, with no loss; one call thread carries about 200 people in voice calls.
- **For server operators:** `LAKLAK_MEDIA_THREADS` (default 1) runs that many call threads, one per core at
  most, each on its own UDP port from `LAKLAK_MEDIA_PORT` up (open 50000-50003 for 4). The call socket now asks for
  4 MB buffers; raise `net.core.rmem_max` and `wmem_max` (docs/DEPLOY.md step 3), or the server warns and big calls
  lose packets in bursts.
- **Load test** (`loadtest/`): puts fake chat users and callers on a server in Docker and reports delivery
  delay, media delay and loss.

### Fixed

- **Pasting an invite link as the server address works.** In the desktop app's "Server address", the link you were
  sent (`https://…/invite/CODE`) now connects to that server and fills in the invite, and an address without
  `https://` is accepted too. Before, both failed: the field only took a full address, and an invite link answered
  with a web page instead of the server.

## [0.13.0] — 2026-11-27

### New

- **Natter is now Laklak.** The new name is everywhere: the app, the window, the e-mails, the downloads
  (`Laklak_<version>_…`) and the GitHub repository (`Circuit-Biscuit/laklak`). It's a clean break with no
  migration: the app ID is now `com.circuitbiscuit.laklak` on every platform, so Laklak installs as a new app next
  to Natter (sign in again, then uninstall Natter), and the app keeps its settings under new `laklak.*` keys, so
  they start fresh. Servers are set up again too: the settings are now `LAKLAK_*` (were `NATTER_*`), the data
  folder `./laklak-data` with `laklak.db`, the default Nextcloud folder `Laklak`, and docs/DEPLOY.md uses
  `laklak.service`, `/etc/laklak.env` and `/opt/laklak`.
- **New look: the Laklak logo and the Splash theme.** The logo is an L drawn as a headset mic boom: a leaning
  stem running purple to turquoise, its foot hanging under the "a" and ending in a raised mic; it's the app icon on
  every platform (on deep indigo), the Home button, and the wordmark in the title bar and on the sign-in screen. Splash is the new default
  theme: deep indigo with a faint pink and turquoise glow behind the chat, and a pink accent. The old grey look is
  still there: pick Dark in Settings › Appearance.
- **Sign in with your e-mail address.** If your account has one, it works in the username box too, in any case. The
  server takes it from every app version; this version's sign-in screen says "Username or e-mail".
- **Watch a stream in one click.** In a voice channel's member list, the **LIVE** badge next to someone sharing
  their screen turns into **WATCH** under the pointer: click it to join (if you aren't in the call yet) and see
  their screen big. The camera icon next to someone with their camera on does the same for their camera.
- **Fill window** in calls: the button next to full screen makes the call (and a stream you're watching) fill
  the whole Laklak window, sidebars out of the way, without going full screen. Click it again or press Esc to
  go back.

### Fixed

- The web app could keep showing an older version after the server was updated (so "Forgot password?" was
  missing in the browser while the desktop app had it): browsers kept the app's start page from before the
  update. The server now has them check for a newer one each time they open Laklak; a refresh of an open tab
  picks it up.
- The call's full-screen button now also takes you out of full screen, and shows which one it will do, also
  after you left full screen with Esc.
- Status dots no longer rely on colour alone: online is a solid dot, idle a moon, Do Not Disturb a dot with a
  bar and invisible or offline a ring, everywhere a status shows (member list, your panel, profiles, the status
  menu). Screen readers read the status out.

### For people who run or build Laklak

- The server log now says why each sign-in failed: no account has that username or e-mail, or a wrong password
  (and when it worked), plus every reset code sent, rejected or used and every admin password reset. It names an
  account only when it exists and never logs passwords. `journalctl -u laklak | grep -E "sign-in|reset code"`
  (docs/DEPLOY.md).

## [0.12.0] — 2026-11-25

### New

- **Forgot password?** On the sign-in screen: enter your username or e-mail and Natter e-mails you a code (it works
  for 30 minutes). Type it in with a new password and you're signed in, and signed out everywhere else. For this,
  Natter accounts can add an e-mail address when they sign up or in Settings › My account (your password confirms
  it; nobody else sees it). Servers turn it on with their own mail account: `NATTER_SMTP_URL` and
  `NATTER_SMTP_FROM` (docs/DEPLOY.md). Accounts that sign in with Nextcloud reset their password in Nextcloud.
- **Server admins can reset a password**: right-click someone › Reset Password… gives you a temporary password to
  pass on, once, and signs them out everywhere. Works on every server, mail or not.
- **Show password:** every password box has an eye that shows what you typed, so a typo at sign-up can't lock you
  out unseen.
- **AI noise suppression.** Settings › Voice & video › Noise suppression is now Off / Standard / **Strong (AI)**,
  and Strong is the default. It runs your microphone through RNNoise, a small neural network made for calls, on
  your own device (nothing leaves it): keyboard and mouse clicks, fans, traffic and background chatter are taken
  out before anyone hears you, while your voice comes through. It adds about 10 ms. Standard is the old setting,
  the system's own filter, which only takes the edge off steady hum. If you had turned noise suppression off,
  it stays off. A change applies to a call you're in right away.

### Fixed

- Switching microphone or noise suppression during a call could leave your speaking ring lit until you spoke
  again.
- Usernames typed on a Turkish keyboard didn't sign in when they had a capital i: that keyboard's "İ" turned into
  "i" plus an invisible dot, so the name never matched (and signing up with it failed). "İ" and "ı" now count as
  "i" in usernames, on every server running this version, whichever app version signs in. The username box on
  phones no longer capitalizes or spell-checks what you type.

### For people who run or build Natter

- The server's database gains an optional e-mail per account and a table for reset codes (migration 0010); it
  updates itself on start. Reset e-mails stay off until you set `NATTER_SMTP_URL` and `NATTER_SMTP_FROM`.
- Noise suppression lives in `crates/denoise` (RNNoise through nnnoiseless, BSD-3), built to its own small wasm
  module by a Trunk pre-build hook. `trunk build` needs nothing new.

## [0.11.0] — 2026-11-23

### New

- **Natter on Google Play** (in testing for now). The Google Play app updates through Google Play, so it doesn't
  show the "new version" banner; the APK from GitHub keeps it. The two are signed differently, so moving from one
  to the other means uninstalling first.
- **Delete your account** yourself, in Settings › My account › Delete account: confirm with your password (or just
  confirm, if you signed in with Nextcloud) and it's gone at once. Your messages with their files, reactions,
  profile picture, memberships, game results, settings and sign-ins are deleted, and the links Natter made to files
  in your Nextcloud are removed. Like Discord, people who still have a DM or thread with you see "Deleted User",
  and you need to hand over or delete the spaces you own first. The server side is `DELETE /api/me`, so it works
  on every Natter server once it runs this version.
- **Resizable channel list.** Drag its right edge (200–480 px), or focus the edge and use the arrow keys;
  double-click resets it. Each computer or browser remembers its own width.
- **Swipe between screens on phones.** From the chat, swipe right for the channel list and left for the member
  list; swipe left on the channel list to get back to the chat, and right on the member list. Swiping right works
  like the back arrow (it closes an open thread or search first). Swipes that start on a text field or on something
  that scrolls sideways, like a wide code block, are left alone.
- **Privacy policy** linked in Settings › My account; the
  [privacy policy](https://circuit-biscuit.com/privacy/natter/) says what the apps and our own server keep.

### Fixed

- Signing out (or deleting your account) went back to the sign-in screen only after a reload; it stayed on
  "Connecting…" when the app had started signed in.
- The Natter logo at the top of the server list was wider than it was tall (a style meant for another page
  stretched it), so it showed an oval or a wide rounded square when hovered or selected. It's now a circle, like
  in Discord, while spaces keep their rounded-square hover.
- The sign-in screen ran off the sides on phones narrower than the sign-in card (most of them); it now fits the
  screen.
- Android: the app's native code is now aligned for 16 KB memory pages, which newer phones (Android 15+) can use
  and Google Play requires.

### For people who build Natter

- One command for an Android release: `scripts/android-release.ps1` builds the APK and the Google Play bundle,
  attaches the APK to the GitHub draft and uploads the bundle to Google Play with fastlane (lanes `play`,
  `promote`, `listing`). The store listing lives in `fastlane/metadata`. Works with a service-account key or, for
  organisations that forbid key files, with your own gcloud sign-in. See docs/DEPLOY.md › Releasing.
- Android builds no longer run trunk themselves (`tauri.android.conf.json`): build the UI first, as before.

## [0.10.0] — 2026-11-23

### New

- **Stream quality controls for screen sharing**, like Discord's Go Live window but more. **Screen** now opens a
  window before you pick what to share:
  - Presets: **Text & detail** (full screen size at 15 fps, for code, documents and slides), **Balanced** (1080p,
    30 fps) and **Smooth motion** (720p, 60 fps, for games and videos).
  - Or set it yourself: resolution (480p up to your screen's own size), frame rate (5 to 60 fps), bitrate (Auto, or
    up to 20 Mbit/s).
  - What to give up when the connection or computer can't keep up: frames (**Keep it sharp**) or resolution
    (**Keep it smooth**).
  - Whether to share the sound.

  While you're live, the new gear button next to the screen button opens the same window: every change applies at
  once, without picking the window again. It shows what's actually going out (for example "1920×1080 · 30 fps · 4.1
  Mbit/s · VP8") and says when the upload speed or your computer is holding it back. Hover any screen share to see
  the same numbers for what you receive. Your choices are remembered on each device.
- **Camera quality:** Settings › Voice & video › Camera quality sets the resolution (360p to 1080p), frame rate (15,
  30 or 60 fps) and bitrate. A camera that's on changes right away. The server's camera limit (1 Mbit/s unless its
  owner changed `NATTER_CAMERA_KBPS`) still applies, and the settings say what it is.
- **Pick the quality you receive (simulcast).** Cameras and screen shares now go out in up to three sizes at once:
  as the sender set it, 720p and 360p. Everyone in the call gets the one that suits them, so one person on a slow
  connection no longer drags everyone else down, and a fast one isn't held back. Hover someone's camera or screen
  share and choose from the menu in its corner:
  - **Auto** (the default): the server measures what your connection can take and picks for you. It starts on
    the smallest size, so the picture comes up fast, and steps up as it finds room. With several streams it shares
    your bandwidth between them, screen shares first. It steps down at once when your connection struggles.
  - **Source**: the full stream as sent. **720p** or **360p**: save bandwidth, or keep a small tile light.

  Discord picks for you; here you choose, per stream. The switch happens on the stream's next keyframe (about a
  second). Hovering a camera now shows the same numbers as a screen share (resolution, frame rate, bitrate,
  codec), so you can see what you get. Your picks stay through a reconnect. The sender's Go Live and camera settings
  still apply: they set the top size, and the smaller ones follow with the same quality per pixel. If the sender's
  upload can't carry every size, the browser drops the biggest first and you get the next one down.

  Sending three sizes takes more upload: a 1080p, 30 fps screen share sends about 9.7 Mbit/s in total instead of
  6.2. Simulcast is tested in Chromium-based apps (Windows, Android, web in Chrome or Edge); a sender whose browser
  can't do it is forwarded as one stream, as before.

### Changed

- **New Android app ID:** `com.CircuitBiscuit.natter`, the one it will have on Google Play. Android treats
  that as a different app, so this version installs next to the old Natter instead of replacing it. Install it, sign
  in, then uninstall the old one (it would keep showing the update banner). Messages and synced settings live on the
  server, so nothing is lost; only this phone's own choices (microphone, camera quality) start fresh. Desktop apps
  keep their ID and update as usual.

## [0.9.0] — 2026-11-23

### New

- **Drag and drop channels and categories in the channel list.** If you can manage channels, grab a channel and
  drop it where it should go: a line shows where it will land. Drop it on another channel to sit above or below it
  (in that channel's category), or on a category's name to put it at the top of that category. Categories drag the
  same way, between other categories. Everyone sees the new order at once. Works on desktop and the web (phones have
  no drag and drop; use the channel's settings there).
- **Channel links.** Right-click a channel › **Copy Channel Link**. Paste the link in a message and it shows as a
  card under it: **Join Voice** for a voice channel (with who's in it), **Go to Channel** for a text channel, **Open
  Thread** for a thread. Someone who can't see the channel gets a "No access" card. Inside the message the link
  shows as the channel's name, like a #channel mention; a message that's only the link shows just the card. Opening
  the link in a browser opens the web app on that channel.
- **Emoticons become emoji when you send**, as in Discord: `:)` 🙂, `:(` 🙁, `:D` 😃, `;)` 😉, `:P` 😛, `:O` 😮,
  `:|` 😐, `:/` 😕, `:'(` 😢, `>:(` 😠, `:*` 😘, `<3` ❤️ and a few more. Only a whole word converts, so links and
  times like `10:30` stay as they are, and code is never touched. Turn it off in Settings › Appearance › **Convert
  emoticons**.

### Fixed

- Radio buttons (Notifications › Notify me about, Voice & video › Input mode) sat centred above shouting upper-case
  labels. They're full-width rows now, with the picked one highlighted. The checkboxes in the create / edit channel
  windows had the same problem and line up properly again.
- **Move up / Move down** in a channel's settings sometimes did nothing (the channel ended up with the same number
  as its neighbour). They now swap it with the channel above or below.
- GitHub release pages only ever said "Natter x.y.z": the release workflow never found the changelog. Every release
  now carries its changelog section, and a version without one isn't released.

## [0.8.0] — 2026-11-21

- **GIFs, like in Discord.** A **GIF** button next to the emoji button opens a GIF picker: categories, trending
  GIFs, search, and your favourites (star a GIF; favourites follow you to every device). Picking one sends it at
  once as a message of its own, and every message that's only a picture or GIF link now shows just the picture.
  The GIFs come from KLIPY (Google shut down Tenor's API in June 2026); the server needs a free KLIPY key
  (`NATTER_KLIPY_KEY`), otherwise there's no GIF button.
- Pictures and GIFs that finish loading no longer push the newest messages out of view.
- A link preview could vanish from your own message right after you sent it.
- Settings changed quickly one after another (or GIFs starred in a row) could undo each other.

## [0.7.0] — 2026-11-21

- **Automatic updates for the desktop apps.** Natter looks for a new release on GitHub when it starts and installs
  it before the window opens. While it's running it checks every six hours, downloads the update in the background
  and shows a green **Update** button in the title bar. Natter never restarts by itself while open, so a call is
  never cut off; during a call the button asks first. Updates are signed, and Natter refuses any it can't verify.
  Installs from this version on update themselves; earlier ones need this version installed by hand once.
- **Android:** a banner says when a newer version is out and links to its APK. Android installs it after one tap,
  because apps from outside a store can't update themselves.
- **Android:** full-screen windows (Daily Word, Settings) no longer slide under the status bar and gesture bar; the
  incoming-call card and messages at the bottom keep clear of them too.

## [0.6.1] — 2026-11-20

- Desktop: the Windows title bar came back above Natter's own when updating from an earlier version (the saved
  window state remembered the old frame). Only size, position and maximised are remembered now.
- Natter is free software under the GNU AGPL v3.0 or later. The deploy guide covers servers without a Nextcloud.

## [0.6.0] — 2026-11-20

- **Daily Word:** a five-letter word game in English or Turkish, from the grid button at the top of any channel. One
  puzzle a day per language, the same for everyone; the answer stays on the server. Turkish keyboard with ç ğ ı İ ö ş
  ü, hard mode, high-contrast colours, flip / shake / bounce animations, a countdown to the next word.
- **Results channel:** finishing posts your spoiler-free grid to the space's Daily Word channel (new setting in
  Space Settings › Overview); at 09:00 the **Daily Word bot** posts yesterday's results there, @mentioning everyone who played.
- Stats (played, win %, streaks, guess distribution), who has played today, and week / month / all-time standings.
- **BOT tag** on app accounts such as the bot.
- **Space profiles:** "Edit Space Profile" in a space's menu sets the name and status you show in that space only
  (empty = your usual one). Shown in messages, the member list, profiles and your panel at the bottom left. Older
  apps still show the nickname; they show your usual status.
- **Desktop app without the Windows title bar:** a slim bar in Natter's own colours instead, with minimise,
  maximise and close (close still keeps Natter in the tray unless that's off in Settings › System). Drag it to move
  the window, double-click it to maximise; the edges still resize.
- **Camera bitrate cap:** cameras send at most 1 Mbit/s in calls (about half the browser default), set by the server
  (`NATTER_CAMERA_KBPS`, 0 = off) through the SDP it hands the apps — no app update needed. Screen shares are unchanged.
- **Space icons and avatars uploaded while signed in with Nextcloud** showed as broken images: they were stored in
  the uploader's Nextcloud but looked for on the server. Existing ones now load from their Nextcloud link; new ones
  stay on the server.
- Server: a page with "&" just before non-English text no longer stops the link-preview catch-up (fixed live).

## [0.5.0] — 2026-11-20

- **Link previews (embeds), like Discord's:** YouTube links get a card with the video's title, channel and
  thumbnail that plays right there; other links get the page's site, title, description and picture; links straight
  to a picture or video show it inline. Wrap a link in `<…>` to send it without a preview. Messages from before
  (and the history brought over from Talk) get their previews too. Settings › Appearance › "Show link previews" turns
  them off.
- Previews are fetched once by the server and cached, never from inside your network: only public addresses on the
  standard ports, redirects re-checked, small and quick downloads.

## [0.4.1] — 2026-11-20

- Phones: with a colour theme the app fell back to the desktop layout (channel list and chat side by side) once
  your synced settings arrived. One screen at a time again.

## [0.4.0] — 2026-11-20

- **Private channels and categories:** switch "Private" on when creating a channel or category, or later in its
  Permissions, and choose the roles and members who may see it; admins and the owner always can. A private
  category hides every channel in it. Members who can't see a channel don't get it, its messages, its calls, its
  threads or its search results, and they aren't in its member list; letting someone in or out updates their
  sidebar at once.
- **Channel permissions, like Discord's:** for @everyone, any role or any member, set each channel permission
  (view, send, attach, react, threads, @everyone, manage messages / threads / channel, invites, connect) to
  allow, inherit or deny. Channels get their category's settings first, then their own; threads follow their channel.
- **View channels permission** (on for @everyone); private channels show a lock in the sidebar.
- Sign-in: arriving with an invite on a server that allows Natter accounts offers one straight away.

## [0.3.0] — 2026-11-20

- **Roles, like Discord's:** create roles with a name, colour and emoji; switch 16 permissions on or off (manage
  space, roles, channels, nicknames, messages, threads; kick, ban, invite; send, attach, react, start threads,
  mention @everyone; join calls; Administrator); set what @everyone may do; drag to reorder; show a role's members as
  their own group in the member list; names take the colour of their highest role. People with Manage roles can only
  touch roles below their own and can't hand out permissions they don't have.
- **Make anyone admin:** every space has an Admin role; "Make Admin" / "Remove Admin" in a member's menu, and roles
  can be added or removed right from a profile. Existing admins were moved onto the Admin role automatically.
- **Notifications that get noticed:** a red number (mentions and DMs) or red dot (anything else unread) on the
  taskbar and tray icon and on the browser tab; our own notification sound, also for the test notification (the
  pop-ups themselves are silent so nothing doubles up); choose between four sounds; notify for all messages (new
  default) or only DMs and mentions; flash the taskbar or not.
- **Appearance:** light, dark, darker and midnight themes or follow the computer; 14 colour themes (gradients);
  nine accent colours; ten app icons (taskbar, tray, tab); cozy / compact, space between message groups, font
  scaling, zoom (desktop).
- **Accessibility:** saturation, reduce motion, always underline links.
- **Keybinds:** add your own (mute, deafen, camera, screen share, leave call, show / hide Natter); global in the
  desktop app. Push to talk now also works right after start-up, not only after visiting Settings.
- **System (desktop):** open Natter when the computer starts, start minimized to the tray, choose whether the close
  button minimizes to the tray.

## [0.2.0] — 2026-11-20

- **Android app** (Tauri, same Rust UI): APK for Android 7+, microphone/camera/notification permissions, keyboard-aware layout.
- **Phone layout** (app and mobile web): one screen at a time — channels, chat, then threads, members and search on
  top; back arrow and Android back button step back; send button; long-press menus; safe-area padding.
- **Camera selection** in Settings › Voice & video, with a live preview; switching mid-call swaps the camera instantly.
- **Web app can live under a sub-path** (e.g. `/natter/`); Nextcloud sign-in accepts invite links; with Nextcloud on and
  sign-ups closed, no local accounts at all.

## [0.1.0] — 2026-11-20

First version.

- **Chat:** spaces with text, voice and announcement channels in categories; direct messages and groups; replies (with or
  without a ping), reactions, edits, deletes, pins; `@user`, `@everyone`, `@here` and `#channel` mentions with
  autocomplete; Discord-flavoured Markdown; full-text search; uploads by drag and drop, paste or picker.
- **Threads:** start one from any message (or the channel header), open it beside the channel, see a live card under
  the original message and the thread under its channel in the sidebar; archive by hand or automatically after 7 quiet
  days; browse archived threads.
- **Unreads:** NEW marker, mention badges per channel, space, DM and taskbar; mark read / unread; synced across devices.
- **Presence:** online, automatic idle, do not disturb, invisible, custom status; typing indicators.
- **Calls:** voice channels and DM calls through the built-in SFU; camera, screen sharing with audio, mute, deafen,
  push to talk, speaking indicators, focus and full screen.
- **Nextcloud:** sign in with Nextcloud (Login Flow v2), names and avatars from Nextcloud, attachments stored in the
  sender's Nextcloud and shared by link, share files from Nextcloud, optional group restriction and auto-join space.
- **Admin:** invites with expiry and use limits, owner / admin / member roles, kick, ban, space and channel settings.
- **Desktop app:** tray with close-to-tray, notifications, taskbar badge, global push to talk, single instance,
  remembered window size; Windows installer.
