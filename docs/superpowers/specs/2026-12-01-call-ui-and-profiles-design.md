# Call UI and profiles — design

Approved 2026-12-01: every concept board on the design canvas from "Call grid" to "Who plays…?". The boards are
the visual spec; this file records what they decided and the calls made on their open questions. Canvas boards:
`CallGrid`, `CallVideoOnly`, `CallWatchStream`, `VoicePanelRow`, `ProfilePage`, `ProfileEdit`, `ProfileBadges`,
`ProfileGamePicker`, `ProfileWhoPlays`.

Two independent pieces, built in parallel on their own branches: **A. Call and voice UI**, **B. Profiles**.

## Why

- A: today's call view is one row of equal tiles with black space below; stream viewer controls overlap (pop-out and
  stop-watching cover the quality picker) and look unlike the rest; the voice card's connection sign is tiny and
  doesn't read as clickable; the voice channel row lacks quick invite / chat.
- B: users have only a small profile card. The profile page has three jobs: show off (a Steam-like showcase),
  get to know new people in a space, find teammates (who plays what, how well).

## A. Call and voice UI

- **Call grid** (board CallGrid): tiles fill the call area; the grid picks the column count that gives the biggest
  cells. An avatar is 1 cell, a stream or camera 2×2. Order: streams, cameras, avatars (you first, then join order);
  talking never reorders, the mint ring shows it. Someone streaming without a camera has one tile (the stream), with
  the ring on its name chip. Narrow window: 2 columns, videos full width 16:9. Avatar cells stop shrinking at 96 px and
  the grid scrolls. The talking ring must never be clipped.
- **Video only** (CallVideoOnly): a "Video only" chip-switch in the call header, mint when on; hidden people collapse
  into one strip (avatars, "7 without video", who's talking, "Show all"). Nobody with video: an empty state with
  "Show everyone". Per viewer, remembered on this device.
- **Watching a stream** (CallWatchStream):
  - Pop out: icon-only button, top right of the stream, visible only on hover.
  - Bottom row on the stream, on hover over a dark fade: volume (left; for you only); quality button and the stream's
    own full screen (right). The quality menu opens upward: Auto (with what it picked), Source, 720p, 360p; the live
    numbers ("Receiving 1920×1080 · 60 fps…") move into its footer. Name, LIVE badge and "N watching" top left.
    Controls fade out after 2 s without mouse movement.
  - Stop watching: a grey pill (eye-off icon + text) in the call's bottom control bar, first, divided from the rest,
    shown only while watching; not red.
  - The row of smaller tiles under a focused stream/camera gets a handle (chevron) centred on its top edge to hide it;
    hidden, the focused video grows by the row's height and only the handle stays. The call bar stays.
  - Button family: 36 px, 10 px corners, dark glass with a thin edge; on = mint.
- **Voice panel** (VoicePanelRow): a line under your name "Space / Channel · 1:31:57" (its own row; the space name
  shortens first when narrow; click opens the call). The connection sign becomes a 30 px button left of the gear,
  tinted good/fair/poor (bars fade too), hover "Ping 34 ms · click for details", click opens the existing connection
  popover.
- **Voice channel row**: small 24 px buttons beside the gear: Invite to voice (person-plus; opens the invite sheet with
  this channel picked) and Open chat (speech bubble, not an arrow). Shown on hover and always on the channel you're in.
  The gear stays for people who can edit the channel.

## B. Profiles

- **Page** (ProfilePage): opens full size in the main area from the profile card ("Open profile") and the member list;
  the member list stays. Order: header (owner's background, big avatar in a frame, name, status, facts strip:
  languages, time zone + usual online hours, country and pronouns if set; featured badge where Steam shows a level —
  no levels), "Get to know" (About, interest tags, "You have in common"), games (cover, rank, main role, hours, per-game
  LFG mint badge), then showcase blocks: badges, Daily Word stats, photos, a free text block. Blocks stay on the Splash
  ground; the owner's accent colours block icons. Phone: one column, same order.
- **Edit** (ProfileEdit): tabs "Look & blocks" (background: gradient, image set or upload; accent; avatar frame;
  featured badge; block list with on/off and drag order), "About you" (facts, interests), "Games". Live preview;
  nothing saves until Save.
- **Badges** (ProfileBadges): automatic badges from Laklak activity (Daily Word streaks and wins, hours in voice,
  streaming, "Since <year>"), locked ones with progress bars; rarity from the share of members who have it (ring
  colour + tier name, never colour alone); some unlock avatar frames (e.g. 100-day streak → Flame). Space badges have no
  rarity and carry the space's name; admins give them from a "Give a badge" sheet (name, picture, colour, what for,
  who gets it, preview).
- **Game picker** (ProfileGamePicker): search with Steam store covers, up to six favourites, order = the tray's order
  (drag, or Alt + arrows); games not on Steam can be added by name with a colour or uploaded cover.
- **Who plays…?** (ProfileWhoPlays): a game filter on top of the member list; picking a game regroups it: LFG first,
  then players sorted by rank, the rest faded; rows show rank and role. The profile popout leads with the filtered game,
  shows "in common" and an "Open profile" button.

### Calls on the open questions (the user may still change them)

1. "In common" counts shared spaces and shared games only (Laklak has no friend list).
2. Ranks are self-reported, marked with a small "self-reported" note; checking only comes with account linking later.
3. "Usually online" is derived from real activity (presence history), not typed in.
4. One profile everywhere; only the About text can differ per space, as it already can.
5. Admins can take a space badge back; members can hide any badge from their profile.
6. Steam covers load from Steam's CDN (not stored on our server); the server proxies only the store search (CORS).
   Check Steam's terms before release.
7. Looking for group switches itself off when you join a call or after 3 hours.

## Non-goals (for now)

Steam / FACEIT account linking, friends, levels, "now playing" detection.

## Constraints

Every new string in en, tr and de; changelog entries in all three CHANGELOG files, same shape. The repo is public: no
secrets, server names or real people's names. Server changes need migrations that keep old data working.
