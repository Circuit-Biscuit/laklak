//! Who is in which call, the call routes, and the bridge to the SFU threads.
//!
//! Each SFU thread (`LAKLAK_MEDIA_THREADS`) has its own UDP port. A call lives on one thread: the first to join
//! picks the thread with the fewest people, everyone after joins them there.

use std::collections::{HashMap, HashSet};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use laklak_proto::{
    Event, IceServer, IceServers, Id, MAX_SOUND_MS, MessageKind, Millis, PlaySound, SOUND_COOLDOWN_MS, VoiceAnswer,
    VoiceJoin, VoiceState, VoiceUpdate, perm,
};
use str0m::bwe::Bitrate;
use str0m::change::SdpOffer;
use str0m::media::Mid;
use str0m::{Candidate, Rtc};
use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};

use crate::auth::Auth;
use crate::sfu::{SfuCmd, SfuEvent};
use crate::{ApiErr, Config, R, St, bad, db, forbidden, internal, messages, not_found, now_ms};

struct Entry {
    state: VoiceState,
    client: u64,
    /// The SFU thread the call runs on.
    worker: usize,
    /// The channel's space, if it has one.
    space: Option<Id>,
}

/// Most screen shares one app may watch at once.
const MAX_WATCHING: usize = 64;

pub struct Voice {
    /// Address announced to call clients, per SFU thread.
    candidates: Vec<SocketAddr>,
    workers: Vec<std::sync::mpsc::Sender<SfuCmd>>,
    states: Mutex<HashMap<Id, Entry>>,
    /// DM calls in progress: channel → ("X started a call" message, start time).
    calls: Mutex<HashMap<Id, (Id, Millis)>>,
    /// Members a moderator muted: (space, user).
    // ponytail: lost on restart; persist in a table if moderators ask.
    server_muted: Mutex<HashSet<(Id, Id)>>,
    /// When each person may play their next soundboard sound.
    // ponytail: in memory, lost on restart; fine for a 3 s wait.
    sound_ready: Mutex<HashMap<Id, Instant>>,
    next_client: AtomicU64,
}

/// The local address the OS would use to reach the internet. Connecting a UDP socket sends nothing.
fn outbound_ip() -> IpAddr {
    UdpSocket::bind("0.0.0.0:0")
        .and_then(|s| s.connect("8.8.8.8:80").and_then(|_| s.local_addr()))
        .map(|a| a.ip())
        .unwrap_or(IpAddr::V4(Ipv4Addr::LOCALHOST))
}

/// Socket buffer the call socket asks for. Media comes in bursts (a video frame is several packets): with Linux's
/// default (~200 KB) the load test lost packets at 100 callers while the SFU thread was only 60% busy.
const MEDIA_BUFFER: usize = 4 << 20;

/// The call socket, with big buffers. Linux caps them at `net.core.rmem_max`/`wmem_max` (see docs/DEPLOY.md).
fn media_socket(port: u16) -> std::io::Result<UdpSocket> {
    use socket2::{Domain, Protocol, Socket, Type};
    let s = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))?;
    let _ = s.set_recv_buffer_size(MEDIA_BUFFER);
    let _ = s.set_send_buffer_size(MEDIA_BUFFER);
    s.bind(&SocketAddr::from((Ipv4Addr::UNSPECIFIED, port)).into())?;
    // Linux reports twice what it granted.
    let got = s.recv_buffer_size()?;
    if got < MEDIA_BUFFER {
        tracing::warn!(
            "call socket buffer is {} KB (wanted {} KB): raise net.core.rmem_max and wmem_max, or big calls lose packets",
            got / 1024,
            MEDIA_BUFFER / 1024
        );
    }
    Ok(s.into())
}

impl Voice {
    pub fn start(cfg: &Config) -> anyhow::Result<(Voice, UnboundedReceiver<SfuEvent>)> {
        str0m::crypto::from_feature_flags().install_process_default();
        let ip = cfg.public_ip.unwrap_or_else(outbound_ip);
        let (ev_tx, ev_rx) = unbounded_channel();
        let (mut candidates, mut workers) = (vec![], vec![]);
        for i in 0..cfg.media_threads {
            // Port 0 (tests): any free port for each.
            let port = match cfg.media_port {
                0 => 0,
                p => p.checked_add(i).ok_or_else(|| anyhow::anyhow!("LAKLAK_MEDIA_PORT + threads is over 65535"))?,
            };
            let socket = media_socket(port)?;
            let candidate = SocketAddr::new(ip, socket.local_addr()?.port());
            let (cmd_tx, cmd_rx) = std::sync::mpsc::channel();
            let events = ev_tx.clone();
            std::thread::Builder::new()
                .name(format!("sfu{i}"))
                .spawn(move || crate::sfu::run(socket, candidate, cmd_rx, events))?;
            candidates.push(candidate);
            workers.push(cmd_tx);
        }
        let voice = Voice {
            candidates,
            workers,
            states: Mutex::default(),
            calls: Mutex::default(),
            server_muted: Mutex::default(),
            sound_ready: Mutex::default(),
            next_client: AtomicU64::new(1),
        };
        Ok((voice, ev_rx))
    }

    /// "ip:port", or "ip:first-last" with several threads.
    pub fn media_addrs(&self) -> String {
        match (self.candidates.first(), self.candidates.last()) {
            (Some(a), Some(b)) if a != b => format!("{a}-{}", b.port()),
            (Some(a), _) => a.to_string(),
            _ => "none".into(),
        }
    }

    fn command(&self, worker: usize, cmd: SfuCmd) {
        let _ = self.workers[worker].send(cmd);
    }

    pub fn states_in(&self, channels: &HashSet<Id>) -> Vec<VoiceState> {
        let g = self.states.lock().unwrap();
        let mut out: Vec<VoiceState> = g
            .values()
            .filter(|e| channels.contains(&e.state.channel_id))
            .map(|e| e.state.clone())
            .collect();
        out.sort_by_key(|s| s.joined_at);
        out
    }

    /// Everyone in a call now.
    pub fn all_states(&self) -> Vec<VoiceState> {
        self.states.lock().unwrap().values().map(|e| e.state.clone()).collect()
    }

    pub fn users_in(&self, channels: &HashSet<Id>) -> Vec<Id> {
        self.states_in(channels)
            .into_iter()
            .map(|s| s.user_id)
            .collect()
    }

    fn room_empty(&self, channel: Id) -> bool {
        !self
            .states
            .lock()
            .unwrap()
            .values()
            .any(|e| e.state.channel_id == channel)
    }
}

async fn broadcast(st: &St, channel: Id, ev: &Event) -> R<()> {
    let ch = db::channel(&st.db, channel).await?;
    st.hub.send(&db::audience(&st.db, &ch).await?, ev);
    Ok(())
}

pub async fn join(
    State(st): State<St>,
    auth: Auth,
    Path(ch): Path<Id>,
    Json(req): Json<VoiceJoin>,
) -> R<Json<VoiceAnswer>> {
    let me = auth.user;
    let acc = db::access(&st.db, me, ch).await?;
    if !acc.ch.kind.has_voice() {
        return Err(bad("channel_no_calls", "that channel has no calls"));
    }
    if !acc.has(perm::CONNECT) {
        return Err(forbidden("call_denied", "you don't have permission to join calls here"));
    }
    // Starting a 1:1 call follows the other person's privacy settings, as ringing does (its call message would
    // otherwise make the chat "existing"); answering their call stays open.
    if acc.ch.kind == laklak_proto::ChannelKind::Dm
        && let Some(&other) = acc.ch.recipients.iter().find(|&&u| u != me)
        && !st.voice.states.lock().unwrap().get(&other).is_some_and(|e| e.state.channel_id == ch)
        && let Some(line) = crate::moderation::refusal(&st, me, other, true, acc.ch.last_message_id.is_some()).await?
    {
        return Err(crate::moderation::closed("call_closed", line));
    }
    if req.tracks.len() > 8 || req.tracks.keys().any(|m| m.is_empty() || m.len() > 16) {
        return Err(bad("track_list_invalid", "bad track list"));
    }
    if req.watching.as_ref().is_some_and(|w| w.len() > MAX_WATCHING) {
        return Err(bad("watch_list_invalid", "bad watch list"));
    }
    let kinds: HashMap<Mid, _> = req
        .tracks
        .iter()
        .map(|(m, k)| (Mid::from(m.as_str()), *k))
        .collect();
    let offer =
        SdpOffer::from_sdp_string(&req.sdp).map_err(|e| bad("sdp_invalid", format!("bad SDP offer: {e}")))?;

    disconnect(&st, me).await?; // one call at a time

    let client = st.voice.next_client.fetch_add(1, Ordering::Relaxed);
    let server_muted = acc.ch.space_id.is_some_and(|sp| st.voice.server_muted.lock().unwrap().contains(&(sp, me)));
    let state = VoiceState {
        user_id: me,
        channel_id: ch,
        muted: req.muted,
        deafened: req.deafened,
        video: false,
        screen: false,
        joined_at: now_ms(),
        watching: req.watching.clone().unwrap_or_default(),
        server_muted,
    };
    // Pick the call's thread and take the seat under one lock, so two people starting a call together land on the
    // same thread.
    let (rtc, answer, first, worker) = {
        let mut g = st.voice.states.lock().unwrap();
        let joined = g.values().find(|e| e.state.channel_id == ch).map(|e| e.worker);
        let worker = joined.unwrap_or_else(|| {
            let mut load = vec![0usize; st.voice.workers.len()];
            for e in g.values() {
                load[e.worker] += 1;
            }
            (0..load.len()).min_by_key(|&w| load[w]).unwrap_or(0)
        });
        // Bandwidth estimation picks the simulcast layer each viewer gets on Auto (sfu.rs).
        let mut rtc = Rtc::builder().enable_bwe(Some(Bitrate::kbps(1500))).build(Instant::now());
        let candidate = Candidate::host(st.voice.candidates[worker], "udp")
            .map_err(|e| internal(format!("candidate: {e:?}")))?;
        rtc.add_local_candidate(candidate);
        let answer = rtc
            .sdp_api()
            .accept_offer(offer)
            .map_err(|e| bad("sdp_unusable", format!("can't use that SDP offer: {e}")))?;
        g.insert(
            me,
            Entry {
                state: state.clone(),
                client,
                worker,
                space: acc.ch.space_id,
            },
        );
        (rtc, answer, joined.is_none(), worker)
    };
    st.voice.command(worker, SfuCmd::Join {
        client,
        user: me,
        room: ch,
        rtc: Box::new(rtc),
        kinds: kinds.clone(),
        camera_kbps: st.cfg.camera_kbps,
        watching: req.watching.map(|w| w.into_iter().collect()),
        server_muted,
    });
    broadcast(&st, ch, &Event::VoiceStateUpdate(state)).await?;
    crate::profiles::joined_call(&st, me, ch).await;

    if first && acc.dm() {
        let msg = messages::post_system(&st, &acc.ch, me, MessageKind::Call, None, "").await?;
        st.voice
            .calls
            .lock()
            .unwrap()
            .insert(ch, (msg.id, now_ms()));
    }
    Ok(Json(VoiceAnswer {
        sdp: crate::sfu::cap_camera(&answer.to_sdp_string(), &kinds, st.cfg.camera_kbps),
    }))
}

/// Relay servers for this user's calls, with credentials good for a day (coturn's `use-auth-secret`: the user name
/// is the expiry time, the password its HMAC-SHA1 with the shared secret).
pub async fn ice(State(st): State<St>, auth: Auth) -> Json<IceServers> {
    let (urls, Some(secret)) = (&st.cfg.turn_urls, &st.cfg.turn_secret) else {
        return Json(IceServers::default());
    };
    if urls.is_empty() {
        return Json(IceServers::default());
    }
    let username = format!("{}:{}", now_ms() / 1000 + 24 * 3600, auth.user);
    let credential = turn_credential(secret, &username);
    Json(IceServers { ice_servers: vec![IceServer { urls: urls.clone(), username, credential }] })
}

fn turn_credential(secret: &str, username: &str) -> String {
    use hmac::{KeyInit, Mac};
    let mut mac = hmac::Hmac::<sha1::Sha1>::new_from_slice(secret.as_bytes()).expect("HMAC takes any key");
    mac.update(username.as_bytes());
    data_encoding::BASE64.encode(&mac.finalize().into_bytes())
}

pub async fn update(
    State(st): State<St>,
    auth: Auth,
    Json(req): Json<VoiceUpdate>,
) -> R<StatusCode> {
    if req.watching.as_ref().is_some_and(|w| w.len() > MAX_WATCHING) {
        return Err(bad("watch_list_invalid", "bad watch list"));
    }
    let started;
    let state = {
        let mut g = st.voice.states.lock().unwrap();
        let e = g
            .get_mut(&auth.user)
            .ok_or_else(|| not_found("call_not_found", "call (you're not in one)"))?;
        let s = &mut e.state;
        started = req.screen == Some(true) && !s.screen;
        s.muted = req.muted.unwrap_or(s.muted);
        s.deafened = req.deafened.unwrap_or(s.deafened);
        s.video = req.video.unwrap_or(s.video);
        s.screen = req.screen.unwrap_or(s.screen);
        if let Some(w) = req.watching {
            s.watching = w.clone();
            let (client, worker) = (e.client, e.worker);
            st.voice.command(worker, SfuCmd::Watch { client, users: w.into_iter().collect() });
        }
        e.state.clone()
    };
    let ch = state.channel_id;
    broadcast(&st, ch, &Event::VoiceStateUpdate(state)).await?;
    crate::profiles::call_changed(&st, auth.user, ch, started).await;
    Ok(StatusCode::NO_CONTENT)
}

/// One sound per person at a time, then `SOUND_COOLDOWN_MS`: Ok = when the next may start, Err = how long to wait.
fn cooldown(ready: Option<Instant>, now: Instant, ms: u32) -> Result<Instant, Duration> {
    match ready {
        Some(r) if r > now => Err(r - now),
        _ => Ok(now + Duration::from_millis(u64::from(ms + SOUND_COOLDOWN_MS))),
    }
}

fn too_soon(wait: Duration) -> ApiErr {
    ApiErr {
        status: StatusCode::TOO_MANY_REQUESTS,
        msg: "wait a moment before the next sound".into(),
        retry_after_ms: Some(wait.as_millis() as u64),
        code: "sound_cooldown",
        args: Vec::new(),
    }
}

/// Play a soundboard sound in your call. Every app that sees the channel hears of it; the ones in the call play it.
pub async fn play_sound(State(st): State<St>, auth: Auth, Json(req): Json<PlaySound>) -> R<StatusCode> {
    let me = auth.user;
    let (channel, space, muted) = st
        .voice
        .states
        .lock()
        .unwrap()
        .get(&me)
        .map(|e| (e.state.channel_id, e.space, e.state.server_muted))
        .ok_or_else(|| not_found("call_not_found", "call (you're not in one)"))?;
    let space = space.ok_or_else(|| bad("soundboard_space_only", "the soundboard works in a space's voice channels"))?;
    if muted {
        return Err(forbidden("soundboard_muted", "a moderator muted you, so you can't play sounds"));
    }
    // Spam is refused before any database work (checked again below, under the lock, with the sound's length).
    let early = st.voice.sound_ready.lock().unwrap().get(&me).copied();
    cooldown(early, Instant::now(), 0).map_err(too_soon)?;
    if !db::access(&st.db, me, channel).await?.has(perm::USE_SOUNDBOARD) {
        return Err(forbidden("soundboard_denied", "you can't use the soundboard here"));
    }
    let sound = crate::sounds::list(&st.db, space)
        .await?
        .into_iter()
        .find(|s| s.id == req.sound_id)
        .ok_or_else(|| not_found("sound_not_found", "sound"))?;
    {
        let mut ready = st.voice.sound_ready.lock().unwrap();
        let next = cooldown(ready.get(&me).copied(), Instant::now(), sound.duration_ms.min(MAX_SOUND_MS)).map_err(too_soon)?;
        ready.insert(me, next);
    }
    broadcast(&st, channel, &Event::SoundPlay { channel_id: channel, user_id: me, sound }).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// May `me` do `need` to `target`? The permission comes from the call channel when `target` is in a call in
/// this space (so channel overrides count), else from the space; and `me` must outrank them.
async fn moderate(st: &St, space: Id, me: Id, target: Id, need: u64) -> R<()> {
    let channel = st
        .voice
        .states
        .lock()
        .unwrap()
        .get(&target)
        .filter(|e| e.space == Some(space))
        .map(|e| e.state.channel_id);
    let (mine, my_rank) = db::my_perms(&st.db, space, me).await?;
    let allowed = match channel {
        Some(ch) => db::access(&st.db, me, ch).await?.has(need),
        None => mine & need == need,
    };
    if !allowed {
        return Err(forbidden("call_action_denied", "you can't do that to them"));
    }
    let (_, their_rank) = db::perms(&st.db, space, target).await?.ok_or_else(|| not_found("member_not_found", "member"))?;
    if their_rank >= my_rank {
        return Err(forbidden("call_action_denied", "you can't do that to them"));
    }
    Ok(())
}

async fn set_muted(st: &St, space: Id, me: Id, target: Id, on: bool) -> R<StatusCode> {
    moderate(st, space, me, target, perm::MUTE_MEMBERS).await?;
    {
        let mut set = st.voice.server_muted.lock().unwrap();
        if on { set.insert((space, target)) } else { set.remove(&(space, target)) };
    }
    let state = {
        let mut g = st.voice.states.lock().unwrap();
        g.get_mut(&target).filter(|e| e.space == Some(space)).map(|e| {
            e.state.server_muted = on;
            st.voice.command(e.worker, SfuCmd::ServerMute { client: e.client, on });
            e.state.clone()
        })
    };
    if let Some(s) = state {
        broadcast(st, s.channel_id, &Event::VoiceStateUpdate(s)).await?;
    }
    Ok(StatusCode::NO_CONTENT)
}

pub async fn mute_member(State(st): State<St>, auth: Auth, Path((space, target)): Path<(Id, Id)>) -> R<StatusCode> {
    set_muted(&st, space, auth.user, target, true).await
}

pub async fn unmute_member(State(st): State<St>, auth: Auth, Path((space, target)): Path<(Id, Id)>) -> R<StatusCode> {
    set_muted(&st, space, auth.user, target, false).await
}

/// Hang a member up. Their app leaves on the `VoiceLeave` it gets.
pub async fn disconnect_member(State(st): State<St>, auth: Auth, Path((space, target)): Path<(Id, Id)>) -> R<StatusCode> {
    moderate(&st, space, auth.user, target, perm::MOVE_MEMBERS).await?;
    let here = st.voice.states.lock().unwrap().get(&target).is_some_and(|e| e.space == Some(space));
    if !here {
        return Err(not_found("call_not_found", "call"));
    }
    disconnect(&st, target).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn leave(State(st): State<St>, auth: Auth) -> R<StatusCode> {
    disconnect(&st, auth.user).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn ring(State(st): State<St>, auth: Auth, Path(ch): Path<Id>) -> R<StatusCode> {
    let acc = db::access(&st.db, auth.user, ch).await?;
    if !acc.dm() {
        return Err(bad("dm_rings_only", "only direct messages ring"));
    }
    // Nobody who blocked the caller (or was blocked by them) gets rung.
    let mut ring = vec![];
    for &r in &acc.ch.recipients {
        if r == auth.user || crate::moderation::between(&st, auth.user, r).await? {
            continue;
        }
        match crate::moderation::refusal(&st, auth.user, r, true, acc.ch.last_message_id.is_some()).await? {
            None => ring.push(r),
            Some(line) if acc.ch.kind == laklak_proto::ChannelKind::Dm => return Err(crate::moderation::closed("call_closed", line)),
            Some(_) => {}
        }
    }
    st.hub.send(
        &ring,
        &Event::CallRing {
            channel_id: ch,
            caller_id: auth.user,
        },
    );
    Ok(StatusCode::NO_CONTENT)
}

/// Hang `user` up, if they are in a call.
pub async fn disconnect(st: &St, user: Id) -> R<()> {
    let entry = st.voice.states.lock().unwrap().remove(&user);
    if let Some(e) = entry {
        st.voice.command(e.worker, SfuCmd::Leave { client: e.client });
        left(st, e.state).await?;
    }
    Ok(())
}

async fn left(st: &St, state: VoiceState) -> R<()> {
    crate::profiles::left_call(st, &state).await;
    let ch = state.channel_id;
    // The channel may be gone already (deleted with people in it).
    if db::channel(&st.db, ch).await.is_err() {
        st.voice.calls.lock().unwrap().remove(&ch);
        return Ok(());
    }
    broadcast(
        st,
        ch,
        &Event::VoiceLeave {
            user_id: state.user_id,
            channel_id: ch,
        },
    )
    .await?;
    if st.voice.room_empty(ch) {
        let call = st.voice.calls.lock().unwrap().remove(&ch);
        if let Some((msg, started)) = call {
            let secs = ((now_ms() - started) / 1000).max(1);
            sqlx::query("UPDATE messages SET content = ? WHERE id = ?")
                .bind(secs.to_string())
                .bind(msg)
                .execute(&st.db)
                .await?;
            if let Ok(m) = db::message(&st.db, ch, msg).await {
                broadcast(st, ch, &Event::MessageUpdate(m)).await?;
            }
        }
    }
    Ok(())
}

/// The SFU reports dead connections; drop their voice state unless the user already rejoined.
pub async fn watch_sfu(st: St, mut events: UnboundedReceiver<SfuEvent>) {
    while let Some(SfuEvent::Gone { client }) = events.recv().await {
        let state = {
            let mut g = st.voice.states.lock().unwrap();
            let user = g.iter().find(|(_, e)| e.client == client).map(|(u, _)| *u);
            user.and_then(|u| g.remove(&u)).map(|e| e.state)
        };
        if let Some(s) = state
            && let Err(e) = left(&st, s).await
        {
            tracing::warn!("voice leave after drop: {e:?}");
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::{cooldown, turn_credential};

    #[test]
    fn one_sound_then_three_seconds() {
        let t0 = std::time::Instant::now();
        let next = cooldown(None, t0, 2000).unwrap();
        assert_eq!(next - t0, Duration::from_millis(5000));
        assert_eq!(cooldown(Some(next), t0 + Duration::from_millis(1000), 500), Err(Duration::from_millis(4000)));
        assert!(cooldown(Some(next), next, 500).is_ok(), "ready again exactly then");
    }

    #[test]
    fn turn_credentials() {
        // RFC 2202's HMAC-SHA1 test case 2, and a TURN user name as coturn's REST API expects it.
        assert_eq!(turn_credential("Jefe", "what do ya want for nothing?"), "7/zfauXrL6LSdBbV8YTfnCWafHk=");
        assert_eq!(turn_credential("turn-secret", "1800000000:42"), "Sn7xpP0Q3BaxaNyq+z3OCUZ08Zg=");
    }
}
