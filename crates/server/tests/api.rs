//! End to end: real server on an ephemeral port, REST via the router, live events over a real WebSocket,
//! plus a fake Nextcloud for sign-in and file storage.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Router;
use axum::body::Body;
use axum::extract::{Path, State};
use axum::http::{Method, Request, StatusCode};
use axum::routing::{any, delete, get, post};
use futures_util::StreamExt;
use laklak_proto::{Event, Id, MAX_PHOTO_BYTES, Registration, id_time, perm};
use serde_json::{Value, json};
use tokio_tungstenite::tungstenite::Message as WsMessage;
use tower::ServiceExt;

async fn call(
    app: &Router,
    method: &str,
    path: &str,
    token: Option<&str>,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let mut req = Request::builder().method(method).uri(path);
    if let Some(t) = token {
        req = req.header("authorization", format!("Bearer {t}"));
    }
    let req = match body {
        Some(b) => req
            .header("content-type", "application/json")
            .body(Body::from(b.to_string())),
        None => req.body(Body::empty()),
    }
    .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    let status = res.status();
    let bytes = axum::body::to_bytes(res.into_body(), usize::MAX)
        .await
        .unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

type Ws =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

/// Join a call with a throwaway str0m peer (mic + data channel).
async fn join_call(app: &Router, token: &str, channel: Id) -> StatusCode {
    let mut rtc = str0m::Rtc::builder().build(std::time::Instant::now());
    let mut change = rtc.sdp_api();
    let mic = change.add_media(str0m::media::MediaKind::Audio, str0m::media::Direction::SendOnly, None, None, None);
    change.add_channel("signal".into());
    let (offer, _) = change.apply().unwrap();
    let join = json!({"sdp": offer.to_sdp_string(), "tracks": {mic.to_string(): "mic"}, "muted": false, "deafened": false});
    call(app, "POST", &format!("/api/channels/{channel}/voice"), Some(token), Some(join)).await.0
}

async fn next_event(ws: &mut Ws, want: impl Fn(&Event) -> bool) -> Event {
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            if let WsMessage::Text(t) = ws.next().await.expect("socket open").expect("frame") {
                let ev: Event = serde_json::from_str(t.as_str()).expect("event json");
                if want(&ev) {
                    return ev;
                }
            }
        }
    })
    .await
    .expect("event in time")
}

/// Just enough Nextcloud: login flow v2, cloud/user, WebDAV MKCOL/PUT, shares, app password delete.
#[derive(Default)]
struct FakeNc {
    polls: Mutex<u32>,
    log: Mutex<Vec<String>>,
}

async fn fake_nextcloud() -> (String, Arc<FakeNc>) {
    let nc = Arc::new(FakeNc::default());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let b = base.clone();
    let app = Router::new()
        .route("/index.php/login/v2", post(move || async move { axum::Json(json!({"poll": {"token": "tok", "endpoint": "x"}, "login": format!("{b}/login")})) }))
        .route(
            "/index.php/login/v2/poll",
            post(|State(nc): State<Arc<FakeNc>>| async move {
                let mut n = nc.polls.lock().unwrap();
                *n += 1;
                if *n == 1 {
                    return (StatusCode::NOT_FOUND, axum::Json(json!([])));
                }
                (StatusCode::OK, axum::Json(json!({"server": "x", "loginName": "alice@example.test", "appPassword": "app-pw"})))
            }),
        )
        .route(
            "/ocs/v2.php/cloud/user",
            get(|| async { axum::Json(json!({"ocs": {"meta": {}, "data": {"id": "alice", "display-name": "Alice K", "groups": ["staff"]}}})) }),
        )
        .route("/index.php/avatar/{id}/{size}", get(|| async { StatusCode::NOT_FOUND }))
        .route(
            "/remote.php/dav/files/{*path}",
            any(|State(nc): State<Arc<FakeNc>>, method: Method, Path(path): Path<String>| async move {
                nc.log.lock().unwrap().push(format!("{method} {path}"));
                StatusCode::CREATED
            }),
        )
        .route(
            "/ocs/v2.php/apps/files_sharing/api/v1/shares",
            get(|| async { axum::Json(json!({"ocs": {"meta": {}, "data": []}})) }).post({
                let b = base.clone();
                move || async move { axum::Json(json!({"ocs": {"meta": {}, "data": {"id": 7, "url": format!("{b}/s/abc")}}})) }
            }),
        )
        .route(
            "/ocs/v2.php/apps/files_sharing/api/v1/shares/{id}",
            delete(|State(nc): State<Arc<FakeNc>>, Path(id): Path<String>| async move {
                nc.log.lock().unwrap().push(format!("UNSHARE {id}"));
                axum::Json(json!({"ocs": {"meta": {}, "data": []}}))
            }),
        )
        .route(
            "/ocs/v2.php/core/apppassword",
            delete(|State(nc): State<Arc<FakeNc>>| async move {
                nc.log.lock().unwrap().push("FORGET app-pw".into());
                axum::Json(json!({"ocs": {"meta": {}, "data": []}}))
            }),
        )
        .with_state(nc.clone());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (base, nc)
}

async fn eventually(nc: &FakeNc, line: &str) {
    for _ in 0..50 {
        if nc.log.lock().unwrap().iter().any(|l| l == line) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!(
        "fake Nextcloud never saw {line:?}; log: {:?}",
        nc.log.lock().unwrap()
    );
}

#[tokio::test]
async fn full_flow() {
    let data = std::env::temp_dir().join(format!("laklak-test-{}", rand::random::<u64>()));
    let (nc_base, nc) = fake_nextcloud().await;
    let cfg = laklak_server::Config {
        bind: "127.0.0.1:0".parse().unwrap(),
        data: data.clone(),
        name: "Test".into(),
        registration: Registration::Invite,
        max_upload: 10 * 1024 * 1024,
        media_port: 0,
        media_threads: 2,
        signups_per_ip_hour: 20,
        turn_urls: vec!["turn:turn.example.org:3478?transport=udp".into()],
        turn_secret: Some("turn-secret".into()),
        camera_kbps: 1000,
        game_utc_offset_min: 60,
        public_ip: Some("127.0.0.1".parse().unwrap()),
        web_dir: None,
        nextcloud_url: Some(nc_base.clone()),
        nextcloud_group: Some("staff".into()),
        nextcloud_folder: "Laklak".into(),
        autojoin_space: None,
        klipy_key: Some("klipy-test".into()),
        // Reset e-mails land in a folder as .eml files.
        smtp_url: Some(format!("file://{}", data.join("mail").display())),
        smtp_from: Some("Laklak <laklak@example.org>".into()),
    };
    let (app, _st) = laklak_server::build(cfg).await.unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn({
        let app = app.clone();
        async move { axum::serve(listener, app).await.unwrap() }
    });

    // First account becomes admin.
    let (s, info) = call(&app, "GET", "/api/info", None, None).await;
    assert_eq!(
        (s, info["first_run"].as_bool()),
        (StatusCode::OK, Some(true))
    );
    assert_eq!(info["nextcloud"].as_str(), Some(nc_base.as_str()));
    assert!(info["klipy_key"].is_null(), "the GIF key is for signed-in users only");
    assert_eq!(info["camera_kbps"], 1000, "apps show the camera limit");
    assert_eq!(info["email_reset"], true, "apps offer Forgot password?");
    let (s, a) = call(
        &app,
        "POST",
        "/api/auth/register",
        None,
        Some(json!({"username": "alice", "password": "hunter2hunter2"})),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{a}");
    let t1 = a["token"].as_str().unwrap().to_string();
    let u1 = a["user"]["id"].as_i64().unwrap();
    assert_eq!(a["user"]["admin"], json!(true));
    // Case doesn't matter, also from a Turkish keyboard (capital i = "İ").
    let (s, _) = call(&app, "POST", "/api/auth/login", None, Some(json!({"username": " ALİCE", "password": "hunter2hunter2"}))).await;
    assert_eq!(s, StatusCode::OK);

    // Space with default channels.
    let (s, space) = call(
        &app,
        "POST",
        "/api/spaces",
        Some(&t1),
        Some(json!({"name": "Circuit Biscuit"})),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{space}");
    let sid = space["id"].as_i64().unwrap();
    assert_eq!(space["users"].as_array().unwrap().len(), 1);
    let general: Id = space["channels"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["name"] == "general")
        .unwrap()["id"]
        .as_i64()
        .unwrap();

    // Invite-only registration.
    let (s, _) = call(
        &app,
        "POST",
        "/api/auth/register",
        None,
        Some(json!({"username": "bob", "password": "hunter2hunter2"})),
    )
    .await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    let (_, inv) = call(
        &app,
        "POST",
        &format!("/api/spaces/{sid}/invites"),
        Some(&t1),
        Some(json!({})),
    )
    .await;
    let code = inv["code"].as_str().unwrap().to_string();
    let (s, b) = call(
        &app,
        "POST",
        "/api/auth/register",
        None,
        Some(json!({"username": "bob", "password": "hunter2hunter2", "invite": code})),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{b}");
    let t2 = b["token"].as_str().unwrap().to_string();
    let u2 = b["user"]["id"].as_i64().unwrap();
    let (_, preview) = call(&app, "GET", &format!("/api/invites/{code}"), None, None).await;
    assert_eq!(preview["member_count"], json!(2));

    // User 2 goes live.
    let (mut ws, _) = tokio_tungstenite::connect_async(format!("ws://{addr}/gateway?token={t2}"))
        .await
        .unwrap();
    next_event(&mut ws, |e| matches!(e, Event::Hello { .. })).await;
    let Event::Ready(ready) = next_event(&mut ws, |e| matches!(e, Event::Ready(_))).await else {
        unreachable!()
    };
    assert_eq!(ready.user.id, u2);
    assert_eq!(ready.server.klipy_key.as_deref(), Some("klipy-test"));
    assert_eq!(ready.spaces.len(), 1);
    assert!(ready.users.iter().any(|u| u.id == u1));
    assert!(!ready.nextcloud);
    assert!(ready.server.gateway_identify);

    // Without ?token= the first frame signs in (keeps the token out of URLs and proxy logs); a bad one is refused.
    use futures_util::SinkExt;
    let identify = |token: &str| WsMessage::Text(serde_json::to_string(&laklak_proto::Op::Identify { token: token.into() }).unwrap().into());
    let (mut ws_id, _) = tokio_tungstenite::connect_async(format!("ws://{addr}/gateway")).await.unwrap();
    ws_id.send(identify(&t2)).await.unwrap();
    next_event(&mut ws_id, |e| matches!(e, Event::Hello { .. })).await;
    let Event::Ready(r) = next_event(&mut ws_id, |e| matches!(e, Event::Ready(_))).await else { unreachable!() };
    assert_eq!(r.user.id, u2);
    drop(ws_id);
    let (mut ws_bad, _) = tokio_tungstenite::connect_async(format!("ws://{addr}/gateway")).await.unwrap();
    ws_bad.send(identify("not-a-token")).await.unwrap();
    next_event(&mut ws_bad, |e| matches!(e, Event::InvalidSession)).await;

    // A Laklak account on a server next to a Nextcloud can't browse or share Nextcloud files.
    let (s, _) = call(&app, "GET", "/api/nextcloud/files?path=/", Some(&t2), None).await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    let (s, _) = call(&app, "POST", "/api/nextcloud/share", Some(&t2), Some(json!({"path": "/Laklak/x.txt"}))).await;
    assert_eq!(s, StatusCode::FORBIDDEN);

    // A mention, sent twice with the same nonce, lands once and pings once.
    let msg = json!({"content": format!("hi <@{u2}>"), "nonce": "n1"});
    let (s, m) = call(
        &app,
        "POST",
        &format!("/api/channels/{general}/messages"),
        Some(&t1),
        Some(msg.clone()),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{m}");
    let mid = m["id"].as_i64().unwrap();
    let Event::MessageCreate(got) = next_event(
        &mut ws,
        |e| matches!(e, Event::MessageCreate(m) if m.content.starts_with("hi")),
    )
    .await
    else {
        unreachable!()
    };
    assert_eq!((got.id, got.mentions.clone()), (mid, vec![u2]));
    let Event::ReadStateUpdate(rs) = next_event(
        &mut ws,
        |e| matches!(e, Event::ReadStateUpdate(r) if r.channel_id == general),
    )
    .await
    else {
        unreachable!()
    };
    assert_eq!(rs.mention_count, 1);
    let (_, again) = call(
        &app,
        "POST",
        &format!("/api/channels/{general}/messages"),
        Some(&t1),
        Some(msg),
    )
    .await;
    assert_eq!(again["id"].as_i64(), Some(mid));

    // Reading clears the ping.
    let (s, _) = call(
        &app,
        "POST",
        &format!("/api/channels/{general}/ack"),
        Some(&t2),
        Some(json!({"message_id": mid})),
    )
    .await;
    assert_eq!(s, StatusCode::NO_CONTENT);
    let Event::ReadStateUpdate(rs) =
        next_event(&mut ws, |e| matches!(e, Event::ReadStateUpdate(_))).await
    else {
        unreachable!()
    };
    assert_eq!((rs.last_read_id, rs.mention_count), (mid, 0));

    // Search.
    let (s, found) = call(&app, "GET", "/api/search?q=hi", Some(&t2), None).await;
    assert_eq!(s, StatusCode::OK, "{found}");
    assert!(
        found["messages"]
            .as_array()
            .unwrap()
            .iter()
            .any(|m| m["id"].as_i64() == Some(mid))
    );

    // Reactions.
    let thumbs = "/reactions/%F0%9F%91%8D";
    let (s, _) = call(
        &app,
        "PUT",
        &format!("/api/channels/{general}/messages/{mid}{thumbs}"),
        Some(&t2),
        None,
    )
    .await;
    assert_eq!(s, StatusCode::NO_CONTENT);
    next_event(&mut ws, |e| matches!(e, Event::ReactionAdd { emoji, user_id, .. } if emoji == "👍" && *user_id == u2)).await;
    let (_, list) = call(
        &app,
        "GET",
        &format!("/api/channels/{general}/messages?limit=10"),
        Some(&t2),
        None,
    )
    .await;
    let listed = list
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["id"].as_i64() == Some(mid))
        .unwrap()
        .clone();
    assert_eq!(listed["reactions"], json!([{"emoji": "👍", "users": [u2]}]));
    call(
        &app,
        "DELETE",
        &format!("/api/channels/{general}/messages/{mid}{thumbs}"),
        Some(&t2),
        None,
    )
    .await;
    next_event(&mut ws, |e| matches!(e, Event::ReactionRemove { .. })).await;

    // Edit: author only.
    let (s, _) = call(
        &app,
        "PATCH",
        &format!("/api/channels/{general}/messages/{mid}"),
        Some(&t2),
        Some(json!({"content": "x"})),
    )
    .await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    let (s, _) = call(
        &app,
        "PATCH",
        &format!("/api/channels/{general}/messages/{mid}"),
        Some(&t1),
        Some(json!({"content": "hello all"})),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    next_event(&mut ws, |e| matches!(e, Event::MessageUpdate(m) if m.content == "hello all" && m.edited_at.is_some())).await;

    // A reply with "@ ON" mentions (and pings) the author it answers.
    let (s, reply) = call(
        &app,
        "POST",
        &format!("/api/channels/{general}/messages"),
        Some(&t2),
        Some(json!({"content": "yo", "reply_to": mid, "reply_ping": true})),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{reply}");
    assert_eq!(
        (
            reply["mentions"].clone(),
            reply["reply"]["author_id"].as_i64()
        ),
        (json!([u1]), Some(u1))
    );

    // Threads: started from a message, which then carries a preview.
    let (s, th) = call(
        &app,
        "POST",
        &format!("/api/channels/{general}/threads"),
        Some(&t1),
        Some(json!({"message_id": mid})),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{th}");
    let tid = th["id"].as_i64().unwrap();
    assert_eq!(
        (
            th["kind"].as_str(),
            th["name"].as_str(),
            th["thread"]["starter_id"].as_i64()
        ),
        (Some("thread"), Some("hello all"), Some(mid))
    );
    next_event(
        &mut ws,
        |e| matches!(e, Event::ChannelCreate(c) if c.id == tid),
    )
    .await;
    next_event(&mut ws, |e| matches!(e, Event::MessageUpdate(m) if m.id == mid && m.thread.as_ref().is_some_and(|t| t.id == tid))).await;
    let (s, _) = call(
        &app,
        "POST",
        &format!("/api/channels/{general}/threads"),
        Some(&t2),
        Some(json!({"message_id": mid})),
    )
    .await;
    assert_eq!(s, StatusCode::CONFLICT);
    let (s, _) = call(
        &app,
        "POST",
        &format!("/api/channels/{tid}/messages"),
        Some(&t2),
        Some(json!({"content": "in thread"})),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    let (_, threads) = call(
        &app,
        "GET",
        &format!("/api/channels/{general}/threads"),
        Some(&t2),
        None,
    )
    .await;
    assert_eq!(threads[0]["thread"]["message_count"], json!(1));
    // Archive: the starter or an admin, not anyone.
    let (s, _) = call(
        &app,
        "PATCH",
        &format!("/api/channels/{tid}"),
        Some(&t2),
        Some(json!({"archived": true})),
    )
    .await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    let (s, _) = call(
        &app,
        "PATCH",
        &format!("/api/channels/{tid}"),
        Some(&t1),
        Some(json!({"archived": true})),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    next_event(&mut ws, |e| matches!(e, Event::ChannelUpdate(c) if c.id == tid && c.thread.as_ref().is_some_and(|t| t.archived))).await;
    // Posting brings it back.
    call(
        &app,
        "POST",
        &format!("/api/channels/{tid}/messages"),
        Some(&t2),
        Some(json!({"content": "again"})),
    )
    .await;
    next_event(&mut ws, |e| matches!(e, Event::ChannelUpdate(c) if c.id == tid && c.thread.as_ref().is_some_and(|t| !t.archived))).await;
    let (_, threads) = call(
        &app,
        "GET",
        &format!("/api/channels/{general}/threads"),
        Some(&t2),
        None,
    )
    .await;
    assert_eq!(
        (
            threads[0]["thread"]["message_count"].clone(),
            threads[0]["thread"]["archived"].clone()
        ),
        (json!(2), json!(false))
    );

    // Pin notes: unpinning removes the note; deleting the note by hand first doesn't break unpinning.
    let pins = format!("/api/channels/{general}/pins/{mid}");
    let list = format!("/api/channels/{general}/messages?limit=50");
    let notes = async || {
        let (_, log) = call(&app, "GET", &list, Some(&t1), None).await;
        log.as_array().unwrap().iter().filter(|m| m["kind"] == "pin" && m["reply"]["id"] == mid).map(|m| m["id"].clone()).collect::<Vec<_>>()
    };
    assert_eq!(call(&app, "PUT", &pins, Some(&t1), None).await.0, StatusCode::NO_CONTENT);
    assert_eq!(notes().await.len(), 1);
    assert_eq!(call(&app, "DELETE", &pins, Some(&t1), None).await.0, StatusCode::NO_CONTENT);
    assert!(notes().await.is_empty(), "unpin purges its note");
    // The pinner (or Manage messages) may delete the note; then unpinning still works.
    assert_eq!(call(&app, "PUT", &pins, Some(&t1), None).await.0, StatusCode::NO_CONTENT);
    let note = notes().await[0].clone();
    let note_path = format!("/api/channels/{general}/messages/{note}");
    assert_eq!(call(&app, "DELETE", &note_path, Some(&t2), None).await.0, StatusCode::FORBIDDEN);
    assert_eq!(call(&app, "DELETE", &note_path, Some(&t1), None).await.0, StatusCode::NO_CONTENT);
    assert_eq!(call(&app, "DELETE", &pins, Some(&t1), None).await.0, StatusCode::NO_CONTENT);
    let (_, log) = call(&app, "GET", &list, Some(&t1), None).await;
    assert!(log.as_array().unwrap().iter().any(|m| m["id"] == mid), "the pinned message itself stays");

    // Delete.
    let (s, _) = call(
        &app,
        "DELETE",
        &format!("/api/channels/{general}/messages/{mid}"),
        Some(&t1),
        None,
    )
    .await;
    assert_eq!(s, StatusCode::NO_CONTENT);
    next_event(
        &mut ws,
        |e| matches!(e, Event::MessageDelete { id, .. } if *id == mid),
    )
    .await;

    // Roles: every space starts with an Admin role; @everyone has the defaults.
    let admin_role = space["roles"][0]["id"].as_i64().unwrap();
    assert_eq!(space["roles"][0]["name"], json!("Admin"));
    assert_eq!(space["roles"][0]["permissions"], json!(perm::ADMINISTRATOR));
    assert_eq!(space["everyone_permissions"], json!(perm::EVERYONE_DEFAULT));
    let new_channel = json!({"name": "ops", "kind": "text"});
    let (s, _) = call(&app, "POST", &format!("/api/spaces/{sid}/channels"), Some(&t2), Some(new_channel.clone())).await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    // A "Mods" role that can manage channels and roles; everyone hears about it.
    let (s, mods) = call(
        &app,
        "POST",
        &format!("/api/spaces/{sid}/roles"),
        Some(&t1),
        Some(json!({"name": "Mods", "color": "#23A55A", "emoji": "🛠️", "permissions": perm::MANAGE_CHANNELS | perm::MANAGE_ROLES, "hoist": true})),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{mods}");
    assert_eq!(mods["color"], json!("#23a55a"));
    let mods = mods["id"].as_i64().unwrap();
    let Event::RolesUpdate { roles, .. } = next_event(&mut ws, |e| matches!(e, Event::RolesUpdate { .. })).await else {
        unreachable!()
    };
    assert_eq!(roles.iter().map(|r| (r.id, r.position)).collect::<Vec<_>>(), vec![(admin_role, 2), (mods, 1)]);
    let role_path = |user: Id, role: Id| format!("/api/spaces/{sid}/members/{user}/roles/{role}");
    let (s, _) = call(&app, "PUT", &role_path(u2, mods), Some(&t1), None).await;
    assert_eq!(s, StatusCode::NO_CONTENT);
    let Event::MemberUpdate { member, .. } = next_event(&mut ws, |e| matches!(e, Event::MemberUpdate { .. })).await else {
        unreachable!()
    };
    assert_eq!((member.user_id, member.roles.clone()), (u2, vec![mods]));
    // Now the member can do what the role allows…
    let (s, _) = call(&app, "POST", &format!("/api/spaces/{sid}/channels"), Some(&t2), Some(new_channel)).await;
    assert_eq!(s, StatusCode::OK);
    // …but nothing above their own highest role, and no permissions they don't have.
    let (s, _) = call(&app, "PATCH", &format!("/api/spaces/{sid}/roles/{admin_role}"), Some(&t2), Some(json!({"name": "Mine"}))).await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    let (s, _) = call(&app, "PUT", &role_path(u2, admin_role), Some(&t2), None).await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    let (s, _) = call(&app, "POST", &format!("/api/spaces/{sid}/roles"), Some(&t2), Some(json!({"name": "Root", "permissions": perm::ADMINISTRATOR}))).await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    let (s, helpers) = call(&app, "POST", &format!("/api/spaces/{sid}/roles"), Some(&t2), Some(json!({"name": "Helpers"}))).await;
    assert_eq!(s, StatusCode::OK);
    let helpers = helpers["id"].as_i64().unwrap();
    let reorder = |ids: Vec<Id>| Some(json!({ "ids": ids }));
    let (s, _) = call(&app, "PUT", &format!("/api/spaces/{sid}/roles"), Some(&t2), reorder(vec![admin_role, helpers, mods])).await;
    assert_eq!(s, StatusCode::FORBIDDEN, "can't lift a role above your own");
    let (s, _) = call(&app, "PUT", &format!("/api/spaces/{sid}/roles"), Some(&t1), reorder(vec![admin_role, helpers, mods])).await;
    assert_eq!(s, StatusCode::NO_CONTENT, "the owner can");
    // @everyone without Send messages can't post.
    let without_send = perm::EVERYONE_DEFAULT & !perm::SEND_MESSAGES;
    let (s, _) = call(&app, "PATCH", &format!("/api/spaces/{sid}"), Some(&t1), Some(json!({"everyone_permissions": without_send}))).await;
    assert_eq!(s, StatusCode::NO_CONTENT);
    let post = || Some(json!({"content": "still here?"}));
    let (s, _) = call(&app, "POST", &format!("/api/channels/{general}/messages"), Some(&t2), post()).await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    let (s, _) = call(&app, "PATCH", &format!("/api/spaces/{sid}"), Some(&t1), Some(json!({"everyone_permissions": perm::EVERYONE_DEFAULT}))).await;
    assert_eq!(s, StatusCode::NO_CONTENT);
    // Making someone admin is giving them the Admin role; older apps see role "admin".
    let (s, _) = call(&app, "PUT", &role_path(u2, admin_role), Some(&t1), None).await;
    assert_eq!(s, StatusCode::NO_CONTENT);
    let Event::MemberUpdate { member, .. } = next_event(&mut ws, |e| matches!(e, Event::MemberUpdate { member, .. } if member.roles.contains(&admin_role))).await else {
        unreachable!()
    };
    assert_eq!(serde_json::to_value(member.role).unwrap(), json!("admin"));
    let (s, _) = call(&app, "DELETE", &format!("/api/spaces/{sid}/roles/{helpers}"), Some(&t2), None).await;
    assert_eq!(s, StatusCode::NO_CONTENT, "admins manage the roles below theirs");
    let (s, _) = call(&app, "PATCH", &format!("/api/spaces/{sid}/members/{u2}"), Some(&t1), Some(json!({"role": "member"}))).await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "the old role field is gone");
    let (s, _) = call(&app, "DELETE", &role_path(u2, admin_role), Some(&t1), None).await;
    assert_eq!(s, StatusCode::NO_CONTENT);

    // Private channels: hidden from members without access, everywhere.
    let (s, _) = call(&app, "DELETE", &role_path(u2, mods), Some(&t1), None).await;
    assert_eq!(s, StatusCode::NO_CONTENT);
    let hide = json!({"id": sid, "kind": "role", "allow": 0, "deny": perm::VIEW_CHANNEL});
    let (s, secret) = call(&app, "POST", &format!("/api/spaces/{sid}/channels"), Some(&t1),
        Some(json!({"name": "secret", "kind": "text", "overwrites": [hide.clone()]}))).await;
    assert_eq!(s, StatusCode::OK, "{secret}");
    let secret = secret["id"].as_i64().unwrap();
    let msgs = |ch: Id| format!("/api/channels/{ch}/messages");
    let (s, _) = call(&app, "GET", &msgs(secret), Some(&t2), None).await;
    assert_eq!(s, StatusCode::NOT_FOUND, "a private channel looks like no channel");
    let (s, _) = call(&app, "POST", &msgs(secret), Some(&t2), Some(json!({"content": "let me in"}))).await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    // Its messages never reach them: the next message they hear about is the one in #general.
    call(&app, "POST", &msgs(secret), Some(&t1), Some(json!({"content": "classified plans @everyone"}))).await;
    call(&app, "POST", &msgs(general), Some(&t1), Some(json!({"content": "public note"}))).await;
    let Event::MessageCreate(m) = next_event(&mut ws, |e| matches!(e, Event::MessageCreate(_))).await else { unreachable!() };
    assert_eq!((m.channel_id, m.content.as_str()), (general, "public note"));
    let found = |t: &str| {
        let t = t.to_string();
        let app = app.clone();
        async move { call(&app, "GET", "/api/search?q=classified", Some(&t), None).await.1["total"].as_i64() }
    };
    assert_eq!((found(&t1).await, found(&t2).await), (Some(1), Some(0)), "search skips what you can't see");
    // A member without Manage roles can't change who sees it.
    let me_in = json!({"kind": "member", "allow": perm::VIEW_CHANNEL, "deny": 0});
    let (s, _) = call(&app, "PUT", &format!("/api/channels/{secret}/permissions/{u2}"), Some(&t2), Some(me_in.clone())).await;
    assert_eq!(s, StatusCode::NOT_FOUND, "they can't even see it");
    // Letting them in sends them the space again, now with the channel; taking it back removes it.
    let (s, _) = call(&app, "PUT", &format!("/api/channels/{secret}/permissions/{u2}"), Some(&t1), Some(me_in)).await;
    assert_eq!(s, StatusCode::NO_CONTENT);
    let Event::SpaceCreate(seen) = next_event(&mut ws, |e| matches!(e, Event::SpaceCreate(_))).await else { unreachable!() };
    assert!(seen.channels.iter().any(|c| c.id == secret));
    let (s, list) = call(&app, "GET", &msgs(secret), Some(&t2), None).await;
    assert_eq!(s, StatusCode::OK, "{list}");
    let (s, _) = call(&app, "DELETE", &format!("/api/channels/{secret}/permissions/{u2}"), Some(&t1), None).await;
    assert_eq!(s, StatusCode::NO_CONTENT);
    let Event::SpaceCreate(seen) = next_event(&mut ws, |e| matches!(e, Event::SpaceCreate(_))).await else { unreachable!() };
    assert!(!seen.channels.iter().any(|c| c.id == secret));
    // A private category hides the channels in it.
    let (_, cat) = call(&app, "POST", &format!("/api/spaces/{sid}/channels"), Some(&t1),
        Some(json!({"name": "Staff", "kind": "category", "overwrites": [hide]}))).await;
    let (_, inside) = call(&app, "POST", &format!("/api/spaces/{sid}/channels"), Some(&t1),
        Some(json!({"name": "payroll", "kind": "text", "parent_id": cat["id"]}))).await;
    let (s, _) = call(&app, "GET", &msgs(inside["id"].as_i64().unwrap()), Some(&t2), None).await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    let (s, _) = call(&app, "GET", &msgs(inside["id"].as_i64().unwrap()), Some(&t1), None).await;
    assert_eq!(s, StatusCode::OK, "the owner sees everything");

    // Daily Word: guesses are checked on the server; the result posts (spoiler-free) to the space's game channel.
    let (s, _) = call(&app, "PATCH", &format!("/api/spaces/{sid}"), Some(&t1), Some(json!({"game_channel_id": general}))).await;
    assert_eq!(s, StatusCode::NO_CONTENT);
    let guess = |w: &str| Some(json!({"lang": "en", "word": w, "space_id": sid}));
    let (s, e) = call(&app, "POST", "/api/games/word/guess", Some(&t1), guess("qzxvj")).await;
    assert_eq!((s, e["error"].as_str()), (StatusCode::BAD_REQUEST, Some("not in the word list")));
    let (_, ov) = call(&app, "GET", &format!("/api/games/word?lang=en&space_id={sid}"), Some(&t1), None).await;
    assert_eq!((ov["today"]["status"].as_str(), ov["today"]["word"].as_u64(), ov["today"]["answer"].is_null()), (Some("playing"), Some(1), true), "{ov}");
    // Clues come from the server, a point each; the answer still doesn't.
    let clue = |c: &str| Some(json!({"lang": "en", "clue": c, "space_id": sid}));
    let (s, ov) = call(&app, "POST", "/api/games/word/clue", Some(&t1), clue("hint")).await;
    assert_eq!(s, StatusCode::OK, "{ov}");
    assert!(ov["today"]["hint"].as_str().is_some_and(|h| !h.is_empty()), "{ov}");
    let (_, ov) = call(&app, "POST", "/api/games/word/clue", Some(&t1), clue("letter")).await;
    assert_eq!(ov["today"]["letter"].as_array().map(Vec::len), Some(2), "{ov}");
    assert_eq!((ov["today"]["words"][0]["clues"].as_u64(), ov["today"]["answer"].is_null()), (Some(2), true), "{ov}");
    // Three words a day, in order; each one's answer once it's finished.
    let mut answers = vec![];
    let mut last = Value::Null;
    for k in 1..=3 {
        for w in ["house", "water", "light", "music", "plant", "table"] {
            let (s, ov) = call(&app, "POST", "/api/games/word/guess", Some(&t1), guess(w)).await;
            assert_eq!(s, StatusCode::OK, "{ov}");
            assert_eq!(ov["today"]["word"].as_u64(), Some(k));
            assert_eq!(ov["today"]["guesses"].as_array().unwrap().last().unwrap()["marks"].as_array().unwrap().len(), 5);
            last = ov;
            if last["today"]["status"] != "playing" {
                break;
            }
        }
        assert_ne!(last["today"]["status"], "playing");
        let answer = last["today"]["answer"].as_str().unwrap_or_default().to_string();
        assert_eq!(answer.len(), 5, "the answer once you've finished: {last}");
        answers.push(answer);
        if k < 3 {
            assert!(last["all_time"].as_array().unwrap().is_empty(), "the day counts once all three are done");
            let (_, ov) = call(&app, "GET", &format!("/api/games/word?lang=en&space_id={sid}"), Some(&t1), None).await;
            assert_eq!((ov["today"]["word"].as_u64(), ov["today"]["guesses"].as_array().map(Vec::len)), (Some(k + 1), Some(0)), "the next word");
        }
    }
    let (s, _) = call(&app, "POST", "/api/games/word/guess", Some(&t1), guess("house")).await;
    assert_eq!(s, StatusCode::CONFLICT, "three words a day");
    let (s, _) = call(&app, "POST", "/api/games/word/clue", Some(&t1), clue("hint")).await;
    assert_eq!(s, StatusCode::CONFLICT);
    let Event::MessageCreate(result) = next_event(&mut ws, |e| matches!(e, Event::MessageCreate(m) if m.content.starts_with("Daily Word"))).await else {
        unreachable!()
    };
    assert_eq!((result.channel_id, result.author_id), (general, u1));
    assert!(result.content.contains("🟩") || result.content.contains("⬛"), "{}", result.content);
    assert!(result.content.contains("💡💡"), "the clues show: {}", result.content);
    let lower = result.content.to_lowercase();
    assert!(answers.iter().all(|a| !lower.contains(a.as_str())), "no spoilers");
    let total: i64 = last["today"]["words"].as_array().unwrap().iter().map(|w| w["points"].as_i64().unwrap()).sum();
    assert_eq!(last["today"]["share"].as_str(), Some(result.content.as_str()));
    assert_eq!((last["players"][0]["user_id"].clone(), last["players"][0]["done"].as_u64()), (json!(u1), Some(3)));
    assert_eq!((last["all_time"][0]["user_id"].clone(), last["all_time"][0]["points"].as_i64()), (json!(u1), Some(total)));

    // Space profile: your own nickname and status in one space; nobody else sets your status.
    let me2 = format!("/api/spaces/{sid}/members/{u2}");
    let (s, _) = call(&app, "PATCH", &me2, Some(&t2), Some(json!({"nickname": "Bee", "custom_status": "On holiday"}))).await;
    assert_eq!(s, StatusCode::NO_CONTENT);
    let Event::MemberUpdate { member, .. } = next_event(&mut ws, |e| matches!(e, Event::MemberUpdate { member, .. } if member.user_id == u2)).await else {
        unreachable!()
    };
    assert_eq!((member.nickname.as_deref(), member.custom_status.as_deref()), (Some("Bee"), Some("On holiday")));
    let (s, _) = call(&app, "PATCH", &me2, Some(&t1), Some(json!({"custom_status": "Fired"}))).await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    let (s, _) = call(&app, "PATCH", &me2, Some(&t2), Some(json!({"custom_status": ""}))).await;
    assert_eq!(s, StatusCode::NO_CONTENT);
    let Event::MemberUpdate { member, .. } = next_event(&mut ws, |e| matches!(e, Event::MemberUpdate { member, .. } if member.user_id == u2)).await else {
        unreachable!()
    };
    assert_eq!((member.nickname.as_deref(), member.custom_status), (Some("Bee"), None), "back to their usual status");

    // Local upload, served back with safe headers.
    let png: &[u8] =
        b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x02\0\0\0\x03\x08\x06\0\0\0\x9d\x07\xab\x0f";
    let req = Request::post("/api/uploads")
        .header("authorization", format!("Bearer {t1}"))
        .header("content-type", "image/png")
        .header("x-filename", "dot.png")
        .body(Body::from(png))
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let att: Value = serde_json::from_slice(
        &axum::body::to_bytes(res.into_body(), usize::MAX)
            .await
            .unwrap(),
    )
    .unwrap();
    assert_eq!(
        (att["width"].as_i64(), att["height"].as_i64()),
        (Some(2), Some(3))
    );
    let res = app
        .clone()
        .oneshot(
            Request::get(att["url"].as_str().unwrap())
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    assert_eq!(res.headers()["content-type"], "image/png");
    assert_eq!(res.headers()["x-content-type-options"], "nosniff");

    // Relay credentials for calls: day-long, named after the user, signed with the shared secret; signed in only.
    let (s, ice) = call(&app, "GET", "/api/voice/ice", Some(&t1), None).await;
    assert_eq!(s, StatusCode::OK, "{ice}");
    let server = &ice["ice_servers"][0];
    assert_eq!(server["urls"], json!(["turn:turn.example.org:3478?transport=udp"]));
    let username = server["username"].as_str().unwrap();
    assert!(username.ends_with(&format!(":{u1}")), "{username}");
    assert_eq!(server["credential"].as_str().unwrap().len(), 28, "base64 of 20 bytes");
    assert_eq!(call(&app, "GET", "/api/voice/ice", None, None).await.0, StatusCode::UNAUTHORIZED);

    // Calls: a str0m peer offers mic + data channel; the SFU answers and everyone sees the voice state.
    let voice: Id = space["channels"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["kind"] == "voice")
        .unwrap()["id"]
        .as_i64()
        .unwrap();
    let mut peer = str0m::Rtc::builder().build(std::time::Instant::now());
    let mut change = peer.sdp_api();
    let mic = change.add_media(
        str0m::media::MediaKind::Audio,
        str0m::media::Direction::SendOnly,
        None,
        None,
        None,
    );
    change.add_channel("signal".into());
    let (offer, pending) = change.apply().unwrap();
    let join = json!({"sdp": offer.to_sdp_string(), "tracks": {mic.to_string(): "mic"}, "muted": false, "deafened": false});
    let (s, ans) = call(
        &app,
        "POST",
        &format!("/api/channels/{voice}/voice"),
        Some(&t1),
        Some(join),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{ans}");
    let answer = str0m::change::SdpAnswer::from_sdp_string(ans["sdp"].as_str().unwrap()).unwrap();
    peer.sdp_api().accept_answer(pending, answer).unwrap();
    next_event(
        &mut ws,
        |e| matches!(e, Event::VoiceStateUpdate(v) if v.user_id == u1 && v.channel_id == voice),
    )
    .await;
    call(
        &app,
        "PATCH",
        "/api/voice",
        Some(&t1),
        Some(json!({"muted": true})),
    )
    .await;
    next_event(
        &mut ws,
        |e| matches!(e, Event::VoiceStateUpdate(v) if v.muted),
    )
    .await;
    let (s, _) = call(&app, "PATCH", "/api/voice", Some(&t1), Some(json!({"watching": [u2]}))).await;
    assert_eq!(s, StatusCode::NO_CONTENT);
    next_event(&mut ws, |e| matches!(e, Event::VoiceStateUpdate(v) if v.user_id == u1 && v.watching == vec![u2])).await;
    let many: Vec<Id> = (1..=65).collect();
    let (s, _) = call(&app, "PATCH", "/api/voice", Some(&t1), Some(json!({"watching": many}))).await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "watch lists are capped");
    assert_eq!(join_call(&app, &t2, voice).await, StatusCode::OK);
    let mute = |who: Id| format!("/api/spaces/{sid}/voice/{who}/mute");
    assert_eq!(call(&app, "PUT", &mute(u1), Some(&t2), None).await.0, StatusCode::FORBIDDEN, "no Mute members");
    assert_eq!(call(&app, "PUT", &mute(u2), Some(&t1), None).await.0, StatusCode::NO_CONTENT);
    next_event(&mut ws, |e| matches!(e, Event::VoiceStateUpdate(v) if v.user_id == u2 && v.server_muted)).await;
    assert_eq!(call(&app, "DELETE", &format!("/api/spaces/{sid}/voice/{u2}"), Some(&t1), None).await.0, StatusCode::NO_CONTENT);
    next_event(&mut ws, |e| matches!(e, Event::VoiceLeave { user_id, .. } if *user_id == u2)).await;
    assert_eq!(join_call(&app, &t2, voice).await, StatusCode::OK);
    next_event(&mut ws, |e| matches!(e, Event::VoiceStateUpdate(v) if v.user_id == u2 && v.server_muted)).await; // survives rejoin
    assert_eq!(call(&app, "DELETE", &mute(u2), Some(&t1), None).await.0, StatusCode::NO_CONTENT);
    next_event(&mut ws, |e| matches!(e, Event::VoiceStateUpdate(v) if v.user_id == u2 && !v.server_muted)).await;
    assert_eq!(call(&app, "DELETE", &format!("/api/spaces/{sid}/voice/{u1}"), Some(&t2), None).await.0, StatusCode::FORBIDDEN, "no Move members");
    // With Administrator (every permission) u2 still ranks below the owner: refused on rank, not permission.
    assert_eq!(call(&app, "PUT", &role_path(u2, admin_role), Some(&t1), None).await.0, StatusCode::NO_CONTENT);
    assert_eq!(call(&app, "DELETE", &format!("/api/spaces/{sid}/voice/{u1}"), Some(&t2), None).await.0, StatusCode::FORBIDDEN, "can't disconnect the owner");
    assert_eq!(call(&app, "DELETE", &role_path(u2, admin_role), Some(&t1), None).await.0, StatusCode::NO_CONTENT);
    call(&app, "DELETE", "/api/voice", Some(&t1), None).await;
    next_event(
        &mut ws,
        |e| matches!(e, Event::VoiceLeave { user_id, .. } if *user_id == u1),
    )
    .await;
    call(&app, "DELETE", "/api/voice", Some(&t2), None).await;

    // Sign in with Nextcloud: pending, then approved; the username "alice" is taken so it gets a suffix.
    let (s, start) = call(&app, "POST", "/api/auth/nextcloud", None, None).await;
    assert_eq!(s, StatusCode::OK, "{start}");
    let poll = json!({"flow": start["flow"], "device": "test"});
    let (_, pending) = call(
        &app,
        "POST",
        "/api/auth/nextcloud/poll",
        None,
        Some(poll.clone()),
    )
    .await;
    assert_eq!(pending, Value::Null);
    let (s, nca) = call(&app, "POST", "/api/auth/nextcloud/poll", None, Some(poll)).await;
    assert_eq!(s, StatusCode::OK, "{nca}");
    assert_eq!(
        (
            nca["user"]["username"].as_str(),
            nca["user"]["display_name"].as_str()
        ),
        (Some("alice2"), Some("Alice K"))
    );
    let t3 = nca["token"].as_str().unwrap().to_string();

    // Avatars and space icons (uploaded without a channel) stay on the server, even for Nextcloud sessions.
    let req = Request::post("/api/uploads")
        .header("authorization", format!("Bearer {t3}"))
        .header("content-type", "image/png")
        .header("x-filename", "me.png")
        .body(Body::from(png))
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    let local: Value = serde_json::from_slice(&axum::body::to_bytes(res.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert!(local["url"].as_str().unwrap().starts_with("/files/"), "{local}");
    assert!(local["link"].is_null());

    // Its attachments go to Nextcloud and come back as a public link; deleting the message removes the share.
    let req = Request::post("/api/uploads")
        .header("authorization", format!("Bearer {t3}"))
        .header("content-type", "image/png")
        .header("x-filename", "dot%20one.png")
        .header("x-channel-id", general.to_string())
        .body(Body::from(png))
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let att: Value = serde_json::from_slice(
        &axum::body::to_bytes(res.into_body(), usize::MAX)
            .await
            .unwrap(),
    )
    .unwrap();
    assert_eq!(
        att["url"].as_str().unwrap(),
        format!("{nc_base}/s/abc/download/dot%20one.png")
    );
    assert_eq!(att["link"].as_str().unwrap(), format!("{nc_base}/s/abc"));
    assert!(
        nc.log
            .lock()
            .unwrap()
            .contains(&"PUT alice/Laklak/Uploads/dot one.png".to_string())
    );
    let (_, dm) = call(
        &app,
        "POST",
        "/api/dms",
        Some(&t3),
        Some(json!({"recipients": [u1]})),
    )
    .await;
    assert_eq!(
        dm.get("error").map(|_| ()),
        Some(()),
        "strangers can't be DMed: {dm}"
    );
    let (_, inv) = call(
        &app,
        "POST",
        &format!("/api/spaces/{sid}/invites"),
        Some(&t1),
        Some(json!({})),
    )
    .await;
    call(
        &app,
        "POST",
        &format!("/api/invites/{}", inv["code"].as_str().unwrap()),
        Some(&t3),
        None,
    )
    .await;
    let (s, m) = call(
        &app,
        "POST",
        &format!("/api/channels/{general}/messages"),
        Some(&t3),
        Some(json!({"content": "", "attachments": [att["id"]]})),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{m}");
    let (s, _) = call(
        &app,
        "DELETE",
        &format!("/api/channels/{general}/messages/{}", m["id"]),
        Some(&t3),
        None,
    )
    .await;
    assert_eq!(s, StatusCode::NO_CONTENT);
    eventually(&nc, "UNSHARE 7").await;

    // Signing out of a Nextcloud session drops its app password there.
    call(&app, "POST", "/api/auth/logout", Some(&t3), None).await;
    eventually(&nc, "FORGET app-pw").await;
    let (s, _) = call(&app, "GET", "/api/me/sessions", Some(&t3), None).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);

    // Deleting your account, Nextcloud first: sign in again, share a file, then a confirm is enough.
    let nc_sign_in = || async {
        let (_, start) = call(&app, "POST", "/api/auth/nextcloud", None, None).await;
        let (s, a) = call(&app, "POST", "/api/auth/nextcloud/poll", None, Some(json!({"flow": start["flow"], "device": "test"}))).await;
        assert_eq!(s, StatusCode::OK, "{a}");
        a
    };
    let nca = nc_sign_in().await;
    let (t4, u3) = (nca["token"].as_str().unwrap().to_string(), nca["user"]["id"].as_i64().unwrap());
    let req = Request::post("/api/uploads")
        .header("authorization", format!("Bearer {t4}"))
        .header("content-type", "image/png")
        .header("x-filename", "bye.png")
        .header("x-channel-id", general.to_string())
        .body(Body::from(png))
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    let att: Value = serde_json::from_slice(&axum::body::to_bytes(res.into_body(), usize::MAX).await.unwrap()).unwrap();
    let (s, shared) = call(&app, "POST", &msgs(general), Some(&t4), Some(json!({"content": "", "attachments": [att["id"]]}))).await;
    assert_eq!(s, StatusCode::OK, "{shared}");
    nc.log.lock().unwrap().clear();
    let (s, _) = call(&app, "DELETE", "/api/me", Some(&t4), Some(json!({}))).await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "nothing happens without the confirm");
    let (s, _) = call(&app, "DELETE", "/api/me", Some(&t4), Some(json!({"confirm": true}))).await;
    assert_eq!(s, StatusCode::NO_CONTENT);
    assert!(nc.log.lock().unwrap().contains(&"UNSHARE 7".to_string()), "links go while the app password still works");
    eventually(&nc, "FORGET app-pw").await;
    let (s, _) = call(&app, "GET", "/api/me/sessions", Some(&t4), None).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
    // Others see the message go, the member leave, and the name turn into "Deleted User".
    next_event(&mut ws, |e| matches!(e, Event::MessageDelete { id, .. } if Some(*id) == shared["id"].as_i64())).await;
    next_event(&mut ws, |e| matches!(e, Event::MemberRemove { user_id, .. } if *user_id == u3)).await;
    let Event::UserUpdate(gone) = next_event(&mut ws, |e| matches!(e, Event::UserUpdate(u) if u.id == u3)).await else {
        unreachable!()
    };
    assert_eq!((gone.display_name.as_str(), gone.avatar, gone.about.as_str()), ("Deleted User", None, ""));
    // The Nextcloud login is let go: signing in again makes a new account (and "alice2" is free again).
    let again = nc_sign_in().await;
    assert_ne!(again["user"]["id"].as_i64(), Some(u3));
    assert_eq!(again["user"]["username"].as_str(), Some("alice2"));

    // A local account confirms with its password, and nobody can leave their spaces without an owner.
    let delete_me = |t: &str, pw: &str| {
        let (t, pw, app) = (t.to_string(), pw.to_string(), app.clone());
        async move { call(&app, "DELETE", "/api/me", Some(&t), Some(json!({"password": pw}))).await }
    };
    let (s, e) = delete_me(&t1, "hunter2hunter2").await;
    assert_eq!((s, e["error"].as_str()), (StatusCode::CONFLICT, Some("transfer or delete your spaces first")));
    let (s, _) = delete_me(&t2, "not-my-password").await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    let (mut ws1, _) = tokio_tungstenite::connect_async(format!("ws://{addr}/gateway?token={t1}")).await.unwrap();
    next_event(&mut ws1, |e| matches!(e, Event::Ready(_))).await;
    let (_, bye) = call(&app, "POST", &msgs(general), Some(&t1), Some(json!({"content": "bye bob"}))).await;
    let bye = bye["id"].as_i64().unwrap();
    let (s, _) = call(&app, "PUT", &format!("/api/channels/{general}/messages/{bye}{thumbs}"), Some(&t2), None).await;
    assert_eq!(s, StatusCode::NO_CONTENT);
    let (s, _) = delete_me(&t2, "hunter2hunter2").await;
    assert_eq!(s, StatusCode::NO_CONTENT);
    next_event(&mut ws, |e| matches!(e, Event::InvalidSession)).await;
    next_event(&mut ws1, |e| matches!(e, Event::MemberRemove { space_id, user_id } if *space_id == sid && *user_id == u2)).await;
    next_event(&mut ws1, |e| matches!(e, Event::UserUpdate(u) if u.id == u2 && u.display_name == "Deleted User")).await;
    // Their messages (threads too) and reactions are gone, and the password no longer signs in.
    let (_, list) = call(&app, "GET", &format!("{}?limit=100", msgs(general)), Some(&t1), None).await;
    let list = list.as_array().unwrap();
    assert!(list.iter().all(|m| m["author_id"].as_i64() != Some(u2)), "{list:?}");
    assert_eq!(list.iter().find(|m| m["id"].as_i64() == Some(bye)).unwrap()["reactions"], json!([]));
    let (_, in_thread) = call(&app, "GET", &msgs(tid), Some(&t1), None).await;
    assert_eq!(in_thread, json!([]));
    let (s, _) = call(&app, "POST", "/api/auth/login", None, Some(json!({"username": "bob", "password": "hunter2hunter2"}))).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);

    // Lost password: a server admin gives a local account a temporary one, and it's signed out everywhere.
    let (s, c) = call(&app, "POST", "/api/auth/register", None, Some(json!({"username": "carol", "password": "hunter2hunter2", "invite": code}))).await;
    assert_eq!(s, StatusCode::OK, "{c}");
    let (t5, u5) = (c["token"].as_str().unwrap().to_string(), c["user"]["id"].as_i64().unwrap());
    let reset = |t: &str, u: i64| {
        let (t, app) = (t.to_string(), app.clone());
        async move { call(&app, "POST", &format!("/api/users/{u}/password"), Some(&t), None).await }
    };
    assert_eq!(reset(&t5, u1).await.0, StatusCode::FORBIDDEN, "server admins only");
    let (s, r) = reset(&t1, u5).await;
    assert_eq!(s, StatusCode::OK, "{r}");
    let temp = r["password"].as_str().unwrap().to_string();
    assert_eq!(temp.len(), 14, "{temp}");
    let (s, _) = call(&app, "GET", "/api/me/sessions", Some(&t5), None).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
    let login = |pw: &str| {
        let (pw, app) = (pw.to_string(), app.clone());
        async move { call(&app, "POST", "/api/auth/login", None, Some(json!({"username": "carol", "password": pw}))).await.0 }
    };
    assert_eq!(login("hunter2hunter2").await, StatusCode::UNAUTHORIZED);
    assert_eq!(login(&temp).await, StatusCode::OK);
    // Not yourself, not a Nextcloud account, not a deleted one.
    assert_eq!(reset(&t1, u1).await.0, StatusCode::BAD_REQUEST);
    assert_eq!(reset(&t1, again["user"]["id"].as_i64().unwrap()).await.0, StatusCode::BAD_REQUEST);
    assert_eq!(reset(&t1, u2).await.0, StatusCode::NOT_FOUND);

    // Forgot password: an e-mail address (confirmed with the password) gets a code that resets it.
    let (_, c) = call(&app, "POST", "/api/auth/login", None, Some(json!({"username": "carol", "password": temp}))).await;
    let t6 = c["token"].as_str().unwrap().to_string();
    let set_email = |pw: &str| {
        let (pw, t, app) = (pw.to_string(), t6.clone(), app.clone());
        async move { call(&app, "PUT", "/api/me/email", Some(&t), Some(json!({"email": " Carol@Example.org", "password": pw}))).await.0 }
    };
    assert_eq!(set_email("hunter2hunter2").await, StatusCode::FORBIDDEN);
    assert_eq!(set_email(&temp).await, StatusCode::NO_CONTENT);
    let forgot = |login: &str| {
        let (login, app) = (login.to_string(), app.clone());
        async move { call(&app, "POST", "/api/auth/forgot", None, Some(json!({"login": login}))).await.0 }
    };
    assert_eq!(forgot("nobody@example.org").await, StatusCode::NO_CONTENT, "same answer for unknown accounts");
    assert_eq!(forgot("carol@example.org").await, StatusCode::NO_CONTENT);
    let mail_dir = data.join("mail");
    let mut mail = String::new();
    for _ in 0..50 {
        if let Some(f) = std::fs::read_dir(&mail_dir).ok().and_then(|mut d| d.next()) {
            mail = std::fs::read_to_string(f.unwrap().path()).unwrap();
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    assert!(mail.contains("To: carol@example.org"), "{mail}");
    let code = mail.lines().find_map(|l| l.trim().strip_prefix("Subject: Your Laklak reset code: ")).expect("code in the subject").to_string();
    assert_eq!(code.len(), 9, "{code}");
    let reset_code = |c: &str, pw: &str| {
        let (c, pw, app) = (c.to_string(), pw.to_string(), app.clone());
        async move {
            call(&app, "POST", "/api/auth/reset", None, Some(json!({"login": "Carol", "code": c, "new_password": pw}))).await
        }
    };
    assert_eq!(reset_code("AAAA-AAAA", "carols-new-one").await.0, StatusCode::BAD_REQUEST);
    let (s, r) = reset_code(&format!(" {} ", code.to_lowercase()), "carols-new-one").await;
    assert_eq!(s, StatusCode::OK, "{r}");
    assert!(r["token"].is_string());
    assert_eq!(reset_code(&code, "another-one-1").await.0, StatusCode::BAD_REQUEST, "a code works once");
    assert_eq!(login(&temp).await, StatusCode::UNAUTHORIZED);
    assert_eq!(login("carols-new-one").await, StatusCode::OK);
    let (s, _) = call(&app, "GET", "/api/me/sessions", Some(&t6), None).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED, "the reset signed the others out");

    // The e-mail address signs in too, in any case; a wrong password or an unknown address doesn't.
    let by_email = |e: &str, pw: &str| {
        let (e, pw, app) = (e.to_string(), pw.to_string(), app.clone());
        async move { call(&app, "POST", "/api/auth/login", None, Some(json!({"username": e, "password": pw}))).await.0 }
    };
    assert_eq!(by_email(" CAROL@example.org", "carols-new-one").await, StatusCode::OK);
    assert_eq!(by_email("carol@example.org", "not-her-password").await, StatusCode::UNAUTHORIZED);
    assert_eq!(by_email("nobody@example.org", "carols-new-one").await, StatusCode::UNAUTHORIZED);
    assert_eq!(by_email("carol@", "carols-new-one").await, StatusCode::UNAUTHORIZED);

    // Per-address limits: behind a local proxy the visitor is the last X-Forwarded-For entry. 30 failed sign-ins
    // from one public address lock that address out (even with the right password), not another one, and never a
    // private address.
    let login_from = |ip: &str, user: &str, pw: &str| {
        let req = Request::post("/api/auth/login")
            .header("content-type", "application/json")
            .header("x-forwarded-for", format!("198.51.100.1, {ip}"))
            .body(Body::from(json!({"username": user, "password": pw}).to_string()))
            .unwrap();
        let app = app.clone();
        async move { app.oneshot(req).await.unwrap().status() }
    };
    for i in 0..30 {
        assert_eq!(login_from("203.0.113.9", &format!("nobody{i}"), "x").await, StatusCode::UNAUTHORIZED);
    }
    assert_eq!(login_from("203.0.113.9", "carol", "carols-new-one").await, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(login_from("203.0.113.10", "carol", "carols-new-one").await, StatusCode::OK);
    for i in 0..31 {
        assert_eq!(login_from("10.0.0.5", &format!("lan{i}"), "x").await, StatusCode::UNAUTHORIZED);
    }

    // Two-factor sign-in: set up, confirmed with a code, then sign-ins need a fresh code (each works once) or a
    // recovery code (used up); turning it off needs a code too.
    let totp_at = |secret: &str, offset: i64| {
        use hmac::{KeyInit, Mac};
        let key = data_encoding::BASE32_NOPAD.decode(secret.as_bytes()).unwrap();
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64;
        let mut mac = hmac::Hmac::<sha1::Sha1>::new_from_slice(&key).unwrap();
        mac.update(&((now / 30 + offset) as u64).to_be_bytes());
        let h = mac.finalize().into_bytes();
        let o = (h[19] & 0x0f) as usize;
        format!("{:06}", u32::from_be_bytes([h[o] & 0x7f, h[o + 1], h[o + 2], h[o + 3]]) % 1_000_000)
    };
    let (_, carol) = call(&app, "POST", "/api/auth/login", None, Some(json!({"username": "carol", "password": "carols-new-one"}))).await;
    let tc = carol["token"].as_str().unwrap().to_string();
    let (s, setup) = call(&app, "POST", "/api/me/2fa/setup", Some(&tc), None).await;
    assert_eq!(s, StatusCode::OK, "{setup}");
    let secret = setup["secret"].as_str().unwrap().to_string();
    assert!(setup["uri"].as_str().unwrap().starts_with("otpauth://totp/Test:carol?secret="));
    assert!(setup["qr_svg"].as_str().unwrap().contains("<svg"));
    let (s, _) = call(&app, "POST", "/api/me/2fa/enable", Some(&tc), Some(json!({"code": "000000"}))).await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "a wrong code doesn't turn it on");
    let (s, on) = call(&app, "POST", "/api/me/2fa/enable", Some(&tc), Some(json!({"code": totp_at(&secret, 0)}))).await;
    assert_eq!(s, StatusCode::OK, "{on}");
    let recovery: Vec<String> = serde_json::from_value(on["recovery_codes"].clone()).unwrap();
    assert_eq!(recovery.len(), 8);
    let login = |totp: Option<String>| {
        let app = app.clone();
        async move { call(&app, "POST", "/api/auth/login", None, Some(json!({"username": "carol", "password": "carols-new-one", "totp": totp}))).await }
    };
    let (s, e) = login(None).await;
    assert_eq!((s, e["code"].as_str()), (StatusCode::UNAUTHORIZED, Some("totp_required")));
    let (s, e) = login(Some("123456".into())).await;
    assert_eq!((s, e["code"].as_str()), (StatusCode::UNAUTHORIZED, Some("totp_wrong")));
    let (s, _) = login(Some(totp_at(&secret, 0))).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED, "the code that turned it on is used up");
    let (s, _) = login(Some(totp_at(&secret, 1))).await;
    assert_eq!(s, StatusCode::OK, "a fresh code signs in");
    let (s, _) = login(Some(recovery[0].to_uppercase())).await;
    assert_eq!(s, StatusCode::OK, "a recovery code signs in, in any case");
    let (s, _) = login(Some(recovery[0].clone())).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED, "once");
    let (s, _) = call(&app, "POST", "/api/me/2fa/disable", Some(&tc), Some(json!({"code": "999999"}))).await;
    assert_eq!(s, StatusCode::FORBIDDEN, "not 401: that would sign the app out");
    let (s, _) = call(&app, "POST", "/api/me/2fa/disable", Some(&tc), Some(json!({"code": recovery[1]}))).await;
    assert_eq!(s, StatusCode::NO_CONTENT);
    assert_eq!(login(None).await.0, StatusCode::OK, "off again");

    // Moderation: a report keeps a copy for the server's admins; blocks stop DMs; suspending ends every session
    // and refuses sign-in until lifted. Admins can't be suspended.
    let (_, m) = call(&app, "POST", &format!("/api/channels/{general}/messages"), Some(&tc), Some(json!({"content": "buy cheap pills"}))).await;
    let mid = m["id"].as_i64().unwrap();
    let report = |t: &str| {
        let (t, app) = (t.to_string(), app.clone());
        async move { call(&app, "POST", &format!("/api/channels/{general}/messages/{mid}/report"), Some(&t), Some(json!({"reason": "spam"}))).await.0 }
    };
    assert_eq!(report(&t1).await, StatusCode::NO_CONTENT);
    assert_eq!(report(&t1).await, StatusCode::NO_CONTENT, "again: still one report");
    assert_eq!(report(&tc).await, StatusCode::BAD_REQUEST, "not your own message");
    assert_eq!(call(&app, "GET", "/api/reports", Some(&tc), None).await.0, StatusCode::FORBIDDEN);
    let (_, list) = call(&app, "GET", "/api/reports", Some(&t1), None).await;
    let open: Vec<&Value> = list["reports"].as_array().unwrap().iter().filter(|r| r["resolved_at"].is_null()).collect();
    assert_eq!(open.len(), 1, "{list}");
    assert_eq!((open[0]["content"].as_str(), open[0]["reason"].as_str()), (Some("buy cheap pills"), Some("spam")));
    let rid = open[0]["id"].as_i64().unwrap();
    assert_eq!(call(&app, "PUT", &format!("/api/me/blocks/{u1}"), Some(&tc), None).await.0, StatusCode::NO_CONTENT);
    assert_eq!(call(&app, "POST", "/api/dms", Some(&t1), Some(json!({"recipients": [u5]}))).await.0, StatusCode::FORBIDDEN);
    assert_eq!(call(&app, "DELETE", &format!("/api/me/blocks/{u1}"), Some(&tc), None).await.0, StatusCode::NO_CONTENT);
    assert_eq!(call(&app, "POST", "/api/dms", Some(&t1), Some(json!({"recipients": [u5]}))).await.0, StatusCode::OK);
    let (s, _) = call(&app, "POST", &format!("/api/reports/{rid}/resolve"), Some(&t1), Some(json!({"action": "suspend"}))).await;
    assert_eq!(s, StatusCode::NO_CONTENT);
    assert_eq!(call(&app, "GET", "/api/me/sessions", Some(&tc), None).await.0, StatusCode::UNAUTHORIZED, "signed out");
    assert_eq!(login(None).await.0, StatusCode::FORBIDDEN, "suspended");
    let (_, list) = call(&app, "GET", "/api/reports", Some(&t1), None).await;
    assert_eq!(list["reports"][0]["resolution"].as_str(), Some("suspended"));
    assert_eq!(list["suspended"][0]["id"].as_i64(), Some(u5));
    assert_eq!(call(&app, "PUT", &format!("/api/users/{u1}/suspended"), Some(&t1), Some(json!({"suspended": true}))).await.0, StatusCode::FORBIDDEN);
    assert_eq!(call(&app, "PUT", &format!("/api/users/{u5}/suspended"), Some(&t1), Some(json!({"suspended": false}))).await.0, StatusCode::NO_CONTENT);
    assert_eq!(login(None).await.0, StatusCode::OK, "lifted");

    let _ = std::fs::remove_dir_all(data);
}

/// Open sign-up on a server that sends e-mail: an address is confirmed with an e-mailed code before an account gets
/// it, at sign-up and when changing it later.
#[tokio::test]
async fn open_signup_confirms_email() {
    let data = std::env::temp_dir().join(format!("laklak-test-{}", rand::random::<u64>()));
    let mail_dir = data.join("mail");
    let cfg = laklak_server::Config {
        bind: "127.0.0.1:0".parse().unwrap(),
        data: data.clone(),
        name: "Test".into(),
        registration: Registration::Open,
        max_upload: 1024 * 1024,
        media_port: 0,
        media_threads: 1,
        signups_per_ip_hour: 20,
        turn_urls: vec![],
        turn_secret: None,
        camera_kbps: 1000,
        game_utc_offset_min: 60,
        public_ip: Some("127.0.0.1".parse().unwrap()),
        web_dir: None,
        nextcloud_url: None,
        nextcloud_group: None,
        nextcloud_folder: "Laklak".into(),
        autojoin_space: None,
        klipy_key: None,
        smtp_url: Some(format!("file://{}", mail_dir.display())),
        smtp_from: Some("Laklak <laklak@example.org>".into()),
    };
    let (app, st) = laklak_server::build(cfg).await.unwrap();
    // The code in the mail to `to`.
    let code_for = async |to: &str| {
        for _ in 0..50 {
            let found = std::fs::read_dir(&mail_dir).into_iter().flatten().flatten().find_map(|f| {
                let m = std::fs::read_to_string(f.path()).ok()?;
                m.contains(&format!("To: {to}")).then_some(m)
            });
            if let Some(m) = found {
                return m.lines().find_map(|l| l.trim().strip_prefix("Subject: Your Laklak code: ")).unwrap().to_string();
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        panic!("no mail to {to}");
    };
    let register = |body: Value| call(&app, "POST", "/api/auth/register", None, Some(body));

    // The first (admin) account needs no code.
    let (s, a) = register(json!({"username": "admin", "password": "hunter2hunter2"})).await;
    assert_eq!(s, StatusCode::OK, "{a}");
    assert_eq!(call(&app, "GET", "/api/info", None, None).await.1["email_confirm"], true);

    let (s, e) = register(json!({"username": "bob", "password": "hunter2hunter2"})).await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "an address is needed: {e}");
    let bob = json!({"username": "bob", "password": "hunter2hunter2", "email": "Bob@Example.org"});
    let (s, e) = register(bob.clone()).await;
    assert_eq!((s, e["code"].as_str()), (StatusCode::BAD_REQUEST, Some("email_code_sent")), "{e}");
    let code = code_for("bob@example.org").await;
    let with = |c: &str| {
        let mut b = bob.clone();
        b["email_code"] = json!(c);
        b
    };
    let (s, e) = register(with("AAAA-AAAA")).await;
    assert_eq!((s, e["code"].as_str()), (StatusCode::BAD_REQUEST, Some("email_code_wrong")), "{e}");
    let (s, a) = register(with(&code.to_lowercase())).await;
    assert_eq!(s, StatusCode::OK, "{a}");
    let tb = a["token"].as_str().unwrap().to_string();
    let (s, _) = register(with(&code)).await;
    assert_eq!(s, StatusCode::CONFLICT, "used up, and bob exists");
    let (s, _) = register(json!({"username": "bob2", "password": "hunter2hunter2", "email": "bob@example.org"})).await;
    assert_eq!(s, StatusCode::CONFLICT, "the address is taken: no code goes out");

    // A new address is confirmed too; it can't be removed.
    let set = |email: &str, code: Option<&str>| {
        call(&app, "PUT", "/api/me/email", Some(&tb), Some(json!({"email": email, "password": "hunter2hunter2", "code": code})))
    };
    assert_eq!(set("", None).await.0, StatusCode::BAD_REQUEST);
    assert_eq!(set("bob@example.org", None).await.0, StatusCode::NO_CONTENT, "unchanged: no code");
    let (s, e) = set("robert@example.org", None).await;
    assert_eq!(e["code"].as_str(), Some("email_code_sent"), "{s} {e}");
    let code = code_for("robert@example.org").await;
    assert_eq!(set("robert@example.org", Some(&code)).await.0, StatusCode::NO_CONTENT);
    let saved: Option<String> = sqlx::query_scalar("SELECT email FROM users WHERE username = 'bob'").fetch_one(&st.db).await.unwrap();
    assert_eq!(saved.as_deref(), Some("robert@example.org"));

    let _ = std::fs::remove_dir_all(data);
}

/// An invite-only server with an owner (alice) and a member (bob) in one space; later tests use more of it.
#[allow(dead_code)]
struct Two {
    app: Router,
    st: laklak_server::St,
    data: std::path::PathBuf,
    owner: String,
    sid: Id,
    general: Id,
    voice: Id,
    bob: String,
    bob_id: Id,
}

async fn two_members() -> Two {
    let data = std::env::temp_dir().join(format!("laklak-test-{}", rand::random::<u64>()));
    let cfg = laklak_server::Config {
        bind: "127.0.0.1:0".parse().unwrap(),
        data: data.clone(),
        name: "Test".into(),
        registration: Registration::Invite,
        max_upload: 1024 * 1024,
        media_port: 0,
        media_threads: 1,
        signups_per_ip_hour: 20,
        turn_urls: vec![],
        turn_secret: None,
        camera_kbps: 1000,
        game_utc_offset_min: 60,
        public_ip: Some("127.0.0.1".parse().unwrap()),
        web_dir: None,
        nextcloud_url: None,
        nextcloud_group: None,
        nextcloud_folder: "Laklak".into(),
        autojoin_space: None,
        klipy_key: None,
        smtp_url: None,
        smtp_from: None,
    };
    let (app, st) = laklak_server::build(cfg).await.unwrap();
    let (s, a) = call(&app, "POST", "/api/auth/register", None, Some(json!({"username": "alice", "password": "hunter2hunter2"}))).await;
    assert_eq!(s, StatusCode::OK, "{a}");
    let owner = a["token"].as_str().unwrap().to_string();
    let (_, space) = call(&app, "POST", "/api/spaces", Some(&owner), Some(json!({"name": "Circuit Biscuit"}))).await;
    let sid = space["id"].as_i64().unwrap();
    let find = |f: &dyn Fn(&Value) -> bool| space["channels"].as_array().unwrap().iter().find(|c| f(c)).unwrap()["id"].as_i64().unwrap();
    let general = find(&|c| c["name"] == "general");
    let voice = find(&|c| c["kind"] == "voice");
    let (_, inv) = call(&app, "POST", &format!("/api/spaces/{sid}/invites"), Some(&owner), Some(json!({}))).await;
    let code = inv["code"].as_str().unwrap();
    let (s, b) = call(&app, "POST", "/api/auth/register", None, Some(json!({"username": "bob", "password": "hunter2hunter2", "invite": code}))).await;
    assert_eq!(s, StatusCode::OK, "{b}");
    Two { app, st, data, owner, sid, general, voice, bob: b["token"].as_str().unwrap().to_string(), bob_id: b["user"]["id"].as_i64().unwrap() }
}

#[tokio::test]
async fn channel_types() {
    let t = two_members().await;
    let post = async |tok: &str, ch: Id| call(&t.app, "POST", &format!("/api/channels/{ch}/messages"), Some(tok), Some(json!({"content": "hi"}))).await;
    let create = async |body: Value| call(&t.app, "POST", &format!("/api/spaces/{}/channels", t.sid), Some(&t.owner), Some(body)).await;
    // Rules: read-only.
    let (s, rules) = create(json!({"name": "rules", "kind": "text", "channel_type": "rules"})).await;
    assert_eq!(s, StatusCode::OK, "{rules}");
    assert_eq!((rules["channel_type"].as_str(), rules["read_only"].as_bool()), (Some("rules"), Some(true)));
    let rules_id = rules["id"].as_i64().unwrap();
    assert_eq!(post(&t.bob, rules_id).await.0, StatusCode::FORBIDDEN);
    // Announcement: @everyone may not send, the owner may.
    let (_, news) = create(json!({"name": "news", "kind": "text", "channel_type": "announcement"})).await;
    let news_id = news["id"].as_i64().unwrap();
    assert_eq!(news["read_only"], json!(false));
    let everyone = news["overwrites"].as_array().unwrap().iter().find(|o| o["id"].as_i64() == Some(t.sid)).expect("@everyone overwrite");
    assert_ne!(everyone["deny"].as_u64().unwrap() & perm::SEND_MESSAGES, 0);
    assert_eq!(post(&t.bob, news_id).await.0, StatusCode::FORBIDDEN);
    assert_eq!(post(&t.owner, news_id).await.0, StatusCode::OK);
    // Back to text: bob posts again.
    let (s, _) = call(&t.app, "PATCH", &format!("/api/channels/{news_id}"), Some(&t.owner), Some(json!({"channel_type": "text"}))).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(post(&t.bob, news_id).await.0, StatusCode::OK);
    // Rules → Announcement drops read-only (else roles allowed in Permissions still couldn't post).
    let (_, ann) = call(&t.app, "PATCH", &format!("/api/channels/{rules_id}"), Some(&t.owner), Some(json!({"channel_type": "announcement"}))).await;
    assert_eq!((ann["channel_type"].as_str(), ann["read_only"].as_bool()), (Some("announcement"), Some(false)));
    assert_eq!(post(&t.bob, rules_id).await.0, StatusCode::FORBIDDEN);
    // Only text channels have a type.
    assert_eq!(create(json!({"name": "Hall", "kind": "voice", "channel_type": "rules"})).await.0, StatusCode::BAD_REQUEST);
    let (s, _) = call(&t.app, "PATCH", &format!("/api/channels/{}", t.voice), Some(&t.owner), Some(json!({"channel_type": "rules"}))).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    // Review focus 3: a migrated announcement (read_only=1, type set by 0014) saved with the same type keeps its rules.
    let (_, old) = create(json!({"name": "old-news", "kind": "text"})).await;
    let old_id = old["id"].as_i64().unwrap();
    call(&t.app, "PATCH", &format!("/api/channels/{old_id}"), Some(&t.owner), Some(json!({"read_only": true}))).await;
    sqlx::query("UPDATE channels SET channel_type = 'announcement' WHERE id = ?").bind(old_id).execute(&t.st.db).await.unwrap();
    let (_, same) = call(&t.app, "PATCH", &format!("/api/channels/{old_id}"), Some(&t.owner), Some(json!({"name": "old-news", "channel_type": "announcement"}))).await;
    assert_eq!((same["read_only"].as_bool(), same["overwrites"].as_array().map(Vec::len)), (Some(true), Some(0)));
    let _ = std::fs::remove_dir_all(&t.data);
}

#[tokio::test]
async fn slow_mode() {
    let t = two_members().await;
    let req = async |m: &str, p: String, tok: &str, b: Option<Value>| call(&t.app, m, &p, Some(tok), b).await;
    let patch = async |tok: &str, ch: Id, n: u32| req("PATCH", format!("/api/channels/{ch}"), tok, Some(json!({"slow_mode": n}))).await;
    let post = async |tok: &str, body: Value| req("POST", format!("/api/channels/{}/messages", t.general), tok, Some(body)).await;
    assert_eq!(patch(&t.bob, t.general, 60).await.0, StatusCode::FORBIDDEN);
    let (s, c) = patch(&t.owner, t.general, 60).await;
    assert_eq!((s, c["slow_mode"].as_u64()), (StatusCode::OK, Some(60)));
    assert_eq!(patch(&t.owner, t.general, 21601).await.0, StatusCode::BAD_REQUEST);
    assert_eq!(patch(&t.owner, t.voice, 5).await.0, StatusCode::BAD_REQUEST);
    let (s, one) = post(&t.bob, json!({"content": "one", "nonce": "s1"})).await;
    assert_eq!(s, StatusCode::OK, "{one}");
    let (s, e) = post(&t.bob, json!({"content": "two"})).await;
    assert_eq!((s, e["code"].as_str()), (StatusCode::TOO_MANY_REQUESTS, Some("slow_mode")), "{e}");
    let ms = e["retry_after_ms"].as_u64().unwrap();
    assert!(ms > 0 && ms <= 60_000, "{e}");
    let (s, again) = post(&t.bob, json!({"content": "one", "nonce": "s1"})).await;
    assert_eq!((s, &again["id"]), (StatusCode::OK, &one["id"]));
    assert_eq!(post(&t.owner, json!({"content": "a"})).await.0, StatusCode::OK);
    assert_eq!(post(&t.owner, json!({"content": "b"})).await.0, StatusCode::OK);
}

#[tokio::test]
async fn settings_merge() {
    let t = two_members().await;
    let put = async |b: Value| call(&t.app, "PUT", "/api/me/settings", Some(&t.bob), Some(b)).await.0;
    assert_eq!(put(json!({"favorites": [1, 2], "theme": "dark"})).await, StatusCode::NO_CONTENT);
    // An older client saves without the newer fields.
    assert_eq!(put(json!({"theme": "light"})).await, StatusCode::NO_CONTENT);
    let s: String = sqlx::query_scalar("SELECT settings FROM users WHERE id = ?").bind(t.bob_id).fetch_one(&t.st.db).await.unwrap();
    let s: Value = serde_json::from_str(&s).unwrap();
    assert_eq!((&s["theme"], &s["favorites"]), (&json!("light"), &json!([1, 2])), "{s}");
}

#[tokio::test]
async fn bot_trap() {
    let t = two_members().await;
    let req = async |m: &str, p: String, tok: &str, b: Option<Value>| call(&t.app, m, &p, Some(tok), b).await;
    let post = async |tok: &str, ch: Id| req("POST", format!("/api/channels/{ch}/messages"), tok, Some(json!({"content": "hello"}))).await;
    let bans = async || req("GET", format!("/api/spaces/{}/bans", t.sid), &t.owner, None).await.1;
    let (_, trap) = req("POST", format!("/api/spaces/{}/channels", t.sid), &t.owner, Some(json!({"name": "dont-post-here", "kind": "text"}))).await;
    let trap = trap["id"].as_i64().unwrap();
    let patch = json!({"bot_trap": true});
    assert_eq!(req("PATCH", format!("/api/channels/{trap}"), &t.bob, Some(patch.clone())).await.0, StatusCode::FORBIDDEN);
    let (s, c) = req("PATCH", format!("/api/channels/{trap}"), &t.owner, Some(patch.clone())).await;
    assert_eq!((s, c["bot_trap"].as_bool()), (StatusCode::OK, Some(true)));
    assert_eq!(req("PATCH", format!("/api/channels/{}", t.voice), &t.owner, Some(patch)).await.0, StatusCode::BAD_REQUEST);
    let (s, hello) = post(&t.bob, t.general).await;
    assert_eq!(s, StatusCode::OK);
    let hello_id = hello["id"].as_i64().unwrap();
    // Someone who can't post gets the normal 403, no ban.
    let ow = format!("/api/channels/{trap}/permissions/{}", t.bob_id);
    let deny = json!({"kind": "member", "allow": 0, "deny": perm::SEND_MESSAGES});
    req("PUT", ow.clone(), &t.owner, Some(deny)).await;
    assert_eq!(post(&t.bob, trap).await.0, StatusCode::FORBIDDEN);
    assert_eq!(bans().await, json!([]));
    req("DELETE", ow, &t.owner, None).await;
    // Manage channels alone can't arm a trap (it bans people).
    let (_, mc) = req("POST", format!("/api/spaces/{}/roles", t.sid), &t.owner, Some(json!({"name": "Chan", "permissions": perm::MANAGE_CHANNELS | perm::SEND_MESSAGES}))).await;
    let mcp = format!("/api/spaces/{}/members/{}/roles/{}", t.sid, t.bob_id, mc["id"].as_i64().unwrap());
    req("PUT", mcp.clone(), &t.owner, None).await;
    assert_eq!(req("PATCH", format!("/api/channels/{}", t.general), &t.bob, Some(json!({"bot_trap": true}))).await.0, StatusCode::FORBIDDEN);
    req("DELETE", mcp, &t.owner, None).await;
    // Manage messages is safe.
    let (_, role) = req("POST", format!("/api/spaces/{}/roles", t.sid), &t.owner, Some(json!({"name": "Mods", "permissions": perm::MANAGE_MESSAGES | perm::SEND_MESSAGES}))).await;
    let rp = format!("/api/spaces/{}/members/{}/roles/{}", t.sid, t.bob_id, role["id"].as_i64().unwrap());
    req("PUT", rp.clone(), &t.owner, None).await;
    assert_eq!(post(&t.bob, trap).await.0, StatusCode::OK);
    assert_eq!(bans().await, json!([]));
    req("DELETE", rp, &t.owner, None).await;
    assert_eq!(post(&t.owner, trap).await.0, StatusCode::OK);
    // Anyone else is banned and swept.
    assert_eq!(post(&t.bob, trap).await.0, StatusCode::FORBIDDEN);
    let b = bans().await;
    assert_eq!(b.as_array().unwrap().len(), 1, "{b}");
    assert_eq!((b[0]["user_id"].as_i64(), b[0]["reason"].as_str()), (Some(t.bob_id), Some("Bot trap: posted in #dont-post-here")));
    let (_, msgs) = req("GET", format!("/api/channels/{}/messages", t.general), &t.owner, None).await;
    assert!(msgs.as_array().unwrap().iter().all(|m| m["id"].as_i64() != Some(hello_id)));
    let (_, tm) = req("GET", format!("/api/channels/{trap}/messages"), &t.owner, None).await;
    let authors: Vec<_> = tm.as_array().unwrap().iter().map(|m| m["author_id"].as_i64()).collect();
    assert!(!authors.contains(&Some(t.bob_id)) && !authors.is_empty(), "{tm}");
    assert_eq!(req("GET", format!("/api/channels/{}/messages", t.general), &t.bob, None).await.0, StatusCode::NOT_FOUND);
    let _ = std::fs::remove_dir_all(&t.data);
}

#[tokio::test]
async fn suppress_embeds() {
    let t = two_members().await;
    let url = "https://static.klipy.com/ii/x/cat.gif";
    let (s, m) = call(&t.app, "POST", &format!("/api/channels/{}/messages", t.general), Some(&t.bob), Some(json!({"content": url}))).await;
    assert_eq!(s, StatusCode::OK, "{m}");
    let mid = m["id"].as_i64().unwrap();
    let list = async || {
        let (_, l) = call(&t.app, "GET", &format!("/api/channels/{}/messages", t.general), Some(&t.bob), None).await;
        l.as_array().unwrap().iter().find(|x| x["id"].as_i64() == Some(mid)).unwrap()["embeds"].clone()
    };
    let mut n = 0;
    for _ in 0..50 {
        n = list().await.as_array().unwrap().len();
        if n == 1 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    assert_eq!(n, 1, "the link previews");
    let path = format!("/api/channels/{}/messages/{mid}/embeds", t.general);
    assert_eq!(call(&t.app, "DELETE", &path, Some(&t.owner), None).await.0, StatusCode::FORBIDDEN);
    assert_eq!(call(&t.app, "DELETE", &format!("/api/channels/{}/messages/{mid}/embeds", t.voice), Some(&t.bob), None).await.0, StatusCode::NOT_FOUND);
    assert_eq!(call(&t.app, "DELETE", &path, Some(&t.bob), None).await.0, StatusCode::NO_CONTENT);
    assert_eq!(list().await, json!([]));
    let flag: i64 = sqlx::query_scalar("SELECT suppressed FROM message_embeds WHERE message_id = ?").bind(mid).fetch_one(&t.st.db).await.unwrap();
    assert_eq!(flag, 1);
    // Editing the message does not bring the preview back.
    let (s, _) = call(&t.app, "PATCH", &format!("/api/channels/{}/messages/{mid}", t.general), Some(&t.bob), Some(json!({"content": format!("{url} again")}))).await;
    assert_eq!(s, StatusCode::OK);
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    assert_eq!(list().await, json!([]));
}

// Track C helpers: an open-signup server without e-mail, so accounts need no codes.
async fn open_server() -> (Router, laklak_server::St, std::path::PathBuf) {
    let data = std::env::temp_dir().join(format!("laklak-test-{}", rand::random::<u64>()));
    let cfg = laklak_server::Config {
        bind: "127.0.0.1:0".parse().unwrap(),
        data: data.clone(),
        name: "Test".into(),
        registration: Registration::Open,
        max_upload: 1024 * 1024,
        media_port: 0,
        media_threads: 1,
        signups_per_ip_hour: 100,
        turn_urls: vec![],
        turn_secret: None,
        camera_kbps: 1000,
        game_utc_offset_min: 60,
        public_ip: Some("127.0.0.1".parse().unwrap()),
        web_dir: None,
        nextcloud_url: None,
        nextcloud_group: None,
        nextcloud_folder: "Laklak".into(),
        autojoin_space: None,
        klipy_key: None,
        smtp_url: None,
        smtp_from: None,
    };
    let (app, st) = laklak_server::build(cfg).await.unwrap();
    (app, st, data)
}

/// Registers `username` and returns (token, user id).
async fn signup(app: &Router, username: &str, display: &str) -> (String, Id) {
    let body = json!({"username": username, "password": "hunter2hunter2", "display_name": display});
    let (s, a) = call(app, "POST", "/api/auth/register", None, Some(body)).await;
    assert_eq!(s, StatusCode::OK, "{a}");
    (a["token"].as_str().unwrap().to_string(), a["user"]["id"].as_i64().unwrap())
}

const PNG_2X3: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x02\0\0\0\x03\x08\x06\0\0\0\x9d\x07\xab\x0f";

/// Uploads a 2×3 PNG (not tied to a channel) and returns its upload id.
async fn upload_png(app: &Router, token: &str) -> Id {
    upload_raw(app, token, "image/png", PNG_2X3).await
}

async fn upload_raw(app: &Router, token: &str, content_type: &str, body: &'static [u8]) -> Id {
    let req = Request::post("/api/uploads")
        .header("authorization", format!("Bearer {token}"))
        .header("content-type", content_type)
        .header("x-filename", "f.bin")
        .body(Body::from(body))
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let att: Value = serde_json::from_slice(&axum::body::to_bytes(res.into_body(), usize::MAX).await.unwrap()).unwrap();
    att["id"].as_i64().unwrap()
}

#[tokio::test]
async fn profile_photos() {
    let (app, st, data) = open_server().await;
    let (ta, alice) = signup(&app, "alice", "Alice").await;
    let (tb, bob) = signup(&app, "bob", "Bob").await;
    let (tc, _) = signup(&app, "carol", "Carol").await;
    assert_eq!(call(&app, "GET", "/api/info", None, None).await.1["photos"], true);
    let (_, space) = call(&app, "POST", "/api/spaces", Some(&ta), Some(json!({"name": "Home"}))).await;
    let sid = space["id"].as_i64().unwrap();
    let (_, inv) = call(&app, "POST", &format!("/api/spaces/{sid}/invites"), Some(&ta), Some(json!({}))).await;
    call(&app, "POST", &format!("/api/invites/{}", inv["code"].as_str().unwrap()), Some(&tb), None).await;
    let mut p = vec![];
    for _ in 0..6 { p.push(upload_png(&app, &tb).await); }
    let set = |ids: Value| { let (app, tb) = (app.clone(), tb.clone()); async move { call(&app, "PATCH", "/api/me", Some(&tb), Some(json!({"photos": ids}))).await } };
    let photos = |t: String| { let app = app.clone(); async move { call(&app, "GET", &format!("/api/users/{bob}/photos"), Some(&t), None).await } };
    let ids = |v: &Value| v.as_array().unwrap().iter().map(|x| x["id"].as_i64().unwrap()).collect::<Vec<Id>>();
    let used = |id: Id| { let db = st.db.clone(); async move { sqlx::query_as::<_, (i64, i64)>("SELECT used, created_at FROM uploads WHERE id = ?").bind(id).fetch_one(&db).await.unwrap() } };
    let code = |r: (StatusCode, Value)| (r.0, r.1["code"].as_str().map(String::from));
    let bad = |c: &str| (StatusCode::BAD_REQUEST, Some(c.to_string()));

    assert_eq!(code(set(json!(p)).await), bad("photos_too_many"));
    assert_eq!(set(json!([p[0], p[1], p[2]])).await.0, StatusCode::OK);
    let (s, v) = photos(ta.clone()).await;
    assert_eq!((s, ids(&v)), (StatusCode::OK, vec![p[0], p[1], p[2]]));
    assert!(v[0]["url"].as_str().unwrap().starts_with("/files/"));
    assert_eq!(photos(tb.clone()).await.0, StatusCode::OK, "your own");
    assert_eq!(photos(tc.clone()).await.0, StatusCode::NOT_FOUND, "carol shares nothing with bob");
    assert_eq!(used(p[1]).await.0, 1);
    // Reorder and remove one: it goes to the uploads GC.
    assert_eq!(set(json!([p[2], p[0], p[2]])).await.0, StatusCode::OK);
    assert_eq!(ids(&photos(ta.clone()).await.1), [p[2], p[0]], "duplicates dropped");
    assert_eq!(used(p[1]).await, (0, 0));
    assert_eq!(code(set(json!([p[2], p[0], p[1]])).await), bad("upload_unknown"), "a released photo can't come back (a stale list)");
    // What can't be a photo; a refused save changes nothing.
    let txt = upload_raw(&app, &tb, "text/plain", b"hello").await;
    assert_eq!(code(set(json!([txt])).await), bad("upload_not_image"));
    let bmp = upload_raw(&app, &tb, "image/bmp", PNG_2X3).await;
    assert_eq!(code(set(json!([bmp])).await), bad("photo_type"));
    sqlx::query("UPDATE uploads SET size = ? WHERE id = ?").bind(MAX_PHOTO_BYTES as i64 + 1).bind(p[3]).execute(&st.db).await.unwrap();
    let (s, e) = set(json!([p[3]])).await;
    assert_eq!((s, e["code"].as_str(), e["args"]["max"].as_str()), (StatusCode::BAD_REQUEST, Some("photo_too_large"), Some("8")));
    assert_eq!(call(&app, "PATCH", "/api/me", Some(&tb), Some(json!({"avatar": p[4]}))).await.0, StatusCode::OK);
    assert_eq!(code(set(json!([p[4]])).await), bad("upload_unknown"), "the avatar can't double as a photo");
    assert_eq!(call(&app, "PATCH", "/api/me", Some(&tb), Some(json!({"avatar": p[4]}))).await.0, StatusCode::OK, "re-saving the same avatar");
    assert_eq!(code(call(&app, "PATCH", "/api/me", Some(&tb), Some(json!({"avatar": p[2]}))).await), bad("upload_unknown"), "a photo can't double as the avatar");
    let (_, sp2) = call(&app, "POST", "/api/spaces", Some(&tb), Some(json!({"name": "Bob's"}))).await;
    let r = call(&app, "PATCH", &format!("/api/spaces/{}", sp2["id"]), Some(&tb), Some(json!({"icon": p[2]}))).await;
    assert_eq!(code(r), bad("upload_unknown"), "nor as a space icon");
    assert_eq!(call(&app, "DELETE", &format!("/api/spaces/{}", sp2["id"]), Some(&tb), None).await.0, StatusCode::NO_CONTENT);
    // A refused photo list changes nothing else in the same save.
    assert_eq!(code(call(&app, "PATCH", "/api/me", Some(&tb), Some(json!({"about": "changed", "photos": [txt]}))).await), bad("upload_not_image"));
    let about: String = sqlx::query_scalar("SELECT about FROM users WHERE id = ?").bind(bob).fetch_one(&st.db).await.unwrap();
    assert_ne!(about, "changed");
    let a1 = upload_png(&app, &ta).await;
    assert_eq!(code(set(json!([a1])).await), bad("upload_unknown"), "someone else's upload");
    assert_eq!(ids(&photos(ta.clone()).await.1), [p[2], p[0]]);
    // People bob blocked see none; unblocking brings them back.
    assert_eq!(call(&app, "PUT", &format!("/api/me/blocks/{alice}"), Some(&tb), None).await.0, StatusCode::NO_CONTENT);
    assert_eq!(photos(ta.clone()).await, (StatusCode::OK, json!([])));
    assert_eq!(call(&app, "DELETE", &format!("/api/me/blocks/{alice}"), Some(&tb), None).await.0, StatusCode::NO_CONTENT);
    assert_eq!(ids(&photos(ta.clone()).await.1).len(), 2);
    // An app that doesn't know photos leaves them alone.
    assert_eq!(call(&app, "PATCH", "/api/me", Some(&tb), Some(json!({"about": "hi"}))).await.0, StatusCode::OK);
    assert_eq!(ids(&photos(ta.clone()).await.1).len(), 2);
    // Deleting the account takes them along.
    assert_eq!(call(&app, "DELETE", "/api/me", Some(&tb), Some(json!({"password": "hunter2hunter2"}))).await.0, StatusCode::NO_CONTENT);
    let left: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM profile_photos WHERE user_id = ?").bind(bob).fetch_one(&st.db).await.unwrap();
    assert_eq!(left, 0);
    std::fs::remove_dir_all(data).ok();
}

#[tokio::test]
async fn photo_reports() {
    let (app, st, data) = open_server().await;
    let (ta, _) = signup(&app, "alice", "Alice").await; // first account: server admin
    let (tb, bob) = signup(&app, "bob", "Bob").await;
    let (tc, _) = signup(&app, "carol", "Carol").await;
    let (td, _) = signup(&app, "dave", "Dave").await;
    // alice's space; bob and carol join; dave shares nothing
    let (_, space) = call(&app, "POST", "/api/spaces", Some(&ta), Some(json!({"name": "Home"}))).await;
    let sid = space["id"].as_i64().unwrap();
    let (_, inv) = call(&app, "POST", &format!("/api/spaces/{sid}/invites"), Some(&ta), Some(json!({}))).await;
    for t in [&tb, &tc] {
        call(&app, "POST", &format!("/api/invites/{}", inv["code"].as_str().unwrap()), Some(t), None).await;
    }
    let (p0, p1) = (upload_png(&app, &tb).await, upload_png(&app, &tb).await);
    assert_eq!(call(&app, "PATCH", "/api/me", Some(&tb), Some(json!({"photos": [p0, p1]}))).await.0, StatusCode::OK);
    let report = |t: String, photo: Id| { let app = app.clone(); async move {
        call(&app, "POST", &format!("/api/users/{bob}/photos/{photo}/report"), Some(&t), Some(json!({"reason": "spam"}))).await } };
    assert_eq!(report(tc.clone(), p0).await.0, StatusCode::NO_CONTENT);
    assert_eq!(report(tc.clone(), p0).await.0, StatusCode::NO_CONTENT, "again: still one report");
    assert_eq!(report(tb.clone(), p0).await.1["code"], "report_own_photo");
    let a1 = upload_png(&app, &ta).await;
    assert_eq!(report(tc.clone(), a1).await.1["code"], "photo_not_found");
    assert_eq!(report(td.clone(), p0).await.1["code"], "user_not_found");
    let open = |list: &Value| list["reports"].as_array().unwrap().iter().filter(|r| r["resolved_at"].is_null()).cloned().collect::<Vec<Value>>();
    let (_, list) = call(&app, "GET", "/api/reports", Some(&ta), None).await;
    assert_eq!(open(&list).len(), 1);
    let r = &open(&list)[0];
    assert_eq!((r["photo"].clone(), r["message_id"].clone(), r["message_exists"].clone(), r["author_id"].clone()), (json!(true), json!(p0), json!(true), json!(bob)));
    assert!(r["photo_url"].as_str().unwrap().starts_with("/files/"));
    let rid = r["id"].as_i64().unwrap();
    assert_eq!(call(&app, "POST", &format!("/api/reports/{rid}/resolve"), Some(&ta), Some(json!({"action": "delete"}))).await.0, StatusCode::NO_CONTENT);
    let (_, v) = call(&app, "GET", &format!("/api/users/{bob}/photos"), Some(&tc), None).await;
    assert_eq!(v.as_array().unwrap().iter().map(|x| x["id"].as_i64().unwrap()).collect::<Vec<_>>(), [p1], "only that photo goes");
    // bob's app still holds the old list: saving it can't bring the removed photo back.
    let (s, e) = call(&app, "PATCH", "/api/me", Some(&tb), Some(json!({"photos": [p0, p1]}))).await;
    assert_eq!((s, e["code"].as_str()), (StatusCode::BAD_REQUEST, Some("upload_unknown")));
    let (_, v) = call(&app, "GET", &format!("/api/users/{bob}/photos"), Some(&tc), None).await;
    assert_eq!(v.as_array().unwrap().len(), 1);
    let used: i64 = sqlx::query_scalar("SELECT used FROM uploads WHERE id = ?").bind(p0).fetch_one(&st.db).await.unwrap();
    assert_eq!(used, 0);
    // The owner removed it before an admin looked.
    assert_eq!(report(tc.clone(), p1).await.0, StatusCode::NO_CONTENT);
    assert_eq!(call(&app, "PATCH", "/api/me", Some(&tb), Some(json!({"photos": []}))).await.0, StatusCode::OK);
    let (_, list) = call(&app, "GET", "/api/reports", Some(&ta), None).await;
    let r = &open(&list)[0];
    assert_eq!((r["message_exists"].clone(), r["photo_url"].clone()), (json!(false), Value::Null));
    let rid = r["id"].as_i64().unwrap();
    assert_eq!(call(&app, "POST", &format!("/api/reports/{rid}/resolve"), Some(&ta), Some(json!({"action": "delete"}))).await.0, StatusCode::NO_CONTENT);
    let (_, list) = call(&app, "GET", "/api/reports", Some(&ta), None).await;
    assert!(list["reports"].as_array().unwrap().iter().all(|r| r["resolution"] == "photo_removed"));
    std::fs::remove_dir_all(data).ok();
}

#[tokio::test]
async fn track_c_helpers() {
    let (app, _st, data) = open_server().await;
    let (ta, _) = signup(&app, "alice", "Alice").await;
    let (_, bob) = signup(&app, "bob", "Bob").await;
    assert!(bob > 0);
    assert!(upload_png(&app, &ta).await > 0);
    let _ = std::fs::remove_dir_all(data);
}

#[tokio::test]
async fn search_filters() {
    let (app, _st, data) = open_server().await;
    let (ta, _) = signup(&app, "alice", "Alice").await;
    let (tb, bob) = signup(&app, "bob", "Bob").await;
    let (_, space) = call(&app, "POST", "/api/spaces", Some(&ta), Some(json!({"name": "Maps"}))).await;
    let sid = space["id"].as_i64().unwrap();
    let general = space["channels"].as_array().unwrap().iter().find(|c| c["name"] == "general").unwrap()["id"].as_i64().unwrap();
    let (_, other) = call(&app, "POST", &format!("/api/spaces/{sid}/channels"), Some(&ta), Some(json!({"name": "other", "kind": "text"}))).await;
    let other = other["id"].as_i64().unwrap();
    let (_, inv) = call(&app, "POST", &format!("/api/spaces/{sid}/invites"), Some(&ta), Some(json!({}))).await;
    call(&app, "POST", &format!("/api/invites/{}", inv["code"].as_str().unwrap()), Some(&tb), None).await;

    let post = |ch: Id, tok: String, body: Value| {
        let app = app.clone();
        async move {
            tokio::time::sleep(Duration::from_millis(2)).await;
            let (s, m) = call(&app, "POST", &format!("/api/channels/{ch}/messages"), Some(&tok), Some(body)).await;
            assert_eq!(s, StatusCode::OK, "{m}");
            m["id"].as_i64().unwrap()
        }
    };
    let m1 = post(general, ta.clone(), json!({"content": "map callouts https://example.test/x"})).await;
    let png = upload_png(&app, &ta).await;
    let m2 = post(general, ta.clone(), json!({"content": "map pool", "attachments": [png]})).await;
    let m3 = post(other, ta.clone(), json!({"content": format!("map <@{bob}>")})).await;
    let (s, _) = call(&app, "PUT", &format!("/api/channels/{other}/pins/{m3}"), Some(&ta), None).await;
    assert_eq!(s, StatusCode::NO_CONTENT);
    let m4 = post(general, tb.clone(), json!({"content": "map for tonight"})).await;

    let ids = |qs: &str| {
        let (app, ta, uri) = (app.clone(), ta.clone(), format!("/api/search?space_id={sid}&{qs}"));
        async move {
            let (s, r) = call(&app, "GET", &uri, Some(&ta), None).await;
            let ids: Vec<Id> = r["messages"].as_array().map(|a| a.iter().map(|m| m["id"].as_i64().unwrap()).collect()).unwrap_or_default();
            (s, ids, r["total"].as_i64().unwrap_or(-1))
        }
    };
    assert_eq!(ids("q=map&has=link").await.1, [m1]);
    assert_eq!(ids("q=map&has=image").await.1, [m2]);
    assert_eq!(ids("q=map&has=image").await.2, 1, "COUNT gets the same filters");
    assert_eq!(ids("q=map&has=file").await.1, [m2]);
    assert!(ids("q=map&has=video").await.1.is_empty());
    assert_eq!(ids(&format!("q=&mentions={bob}")).await.1, [m3]);
    assert_eq!(ids("q=&pinned=true").await.1, [m3]);
    assert_eq!(ids(&format!("q=map&author_id={bob}")).await.1, [m4]);
    assert_eq!(ids("q=map%20-pool").await.1, [m4, m3, m1]);
    assert_eq!(ids("q=%22map%20pool%22").await.1, [m2]);
    assert_eq!(ids(&format!("q=map&channel_id={other}")).await.1, [m3]);
    assert_eq!(ids(&format!("q=&channel_id={other}")).await.1, [m3]);
    assert_eq!(ids(&format!("q=map&since={}", id_time(m3))).await.1, [m4, m3]);
    assert_eq!(ids(&format!("q=map&until={}", id_time(m3))).await.1, [m2, m1]);
    assert_eq!(ids("q=-pool").await.0, StatusCode::BAD_REQUEST);
    assert_eq!(ids(&format!("q=-pool&channel_id={other}")).await.0, StatusCode::BAD_REQUEST);
    assert_eq!(ids("q=-pool&has=link").await.0, StatusCode::BAD_REQUEST);
    assert_eq!(ids("q=%22").await.0, StatusCode::BAD_REQUEST);
    assert_eq!(ids("q=map&has=gif").await.0, StatusCode::BAD_REQUEST);
    let _ = std::fs::remove_dir_all(data);
}

#[tokio::test]
async fn space_profile() {
    let (app, st, data) = open_server().await;
    let (ta, alice) = signup(&app, "alice", "Alice").await;
    let (tb, bob) = signup(&app, "bob", "Bob").await;
    let (_, space) = call(&app, "POST", "/api/spaces", Some(&ta), Some(json!({"name": "Home"}))).await;
    let sid = space["id"].as_i64().unwrap();
    let (a1, a2, a3) = (upload_png(&app, &ta).await, upload_png(&app, &ta).await, upload_png(&app, &ta).await);
    let me = format!("/api/spaces/{sid}/members/{alice}");
    let patch = |path: String, token: String, body: Value| {
        let app = app.clone();
        async move { call(&app, "PATCH", &path, Some(&token), Some(body)).await.0 }
    };
    let used = |id: Id| {
        let db = st.db.clone();
        async move { sqlx::query_scalar::<_, i64>("SELECT used FROM uploads WHERE id = ?").bind(id).fetch_one(&db).await.unwrap() }
    };
    assert_eq!(patch(me.clone(), ta.clone(), json!({"avatar": a1, "about": "Support main"})).await, StatusCode::NO_CONTENT);
    let (_, inv) = call(&app, "POST", &format!("/api/spaces/{sid}/invites"), Some(&ta), Some(json!({}))).await;
    let (s, joined) = call(&app, "POST", &format!("/api/invites/{}", inv["code"].as_str().unwrap()), Some(&tb), None).await;
    assert_eq!(s, StatusCode::OK, "{joined}");
    let alice_m = joined["members"].as_array().unwrap().iter().find(|m| m["user_id"] == alice).unwrap();
    assert!(alice_m["avatar"].as_str().unwrap().starts_with("/files/"));
    assert_eq!(alice_m["about"], "Support main");
    assert_eq!(patch(me.clone(), tb.clone(), json!({"about": "hacked"})).await, StatusCode::FORBIDDEN);
    assert_eq!(patch(me.clone(), ta.clone(), json!({"about": "x".repeat(191)})).await, StatusCode::BAD_REQUEST);
    assert_eq!(patch(me.clone(), ta.clone(), json!({"avatar": a2})).await, StatusCode::NO_CONTENT);
    assert_eq!((used(a1).await, used(a2).await), (0, 1), "the replaced picture goes to the GC");
    assert_eq!(patch(me.clone(), ta.clone(), json!({"avatar": 0, "about": ""})).await, StatusCode::NO_CONTENT);
    let row: (Option<Id>, Option<String>) = sqlx::query_as("SELECT avatar_id, about FROM members WHERE space_id = ? AND user_id = ?")
        .bind(sid).bind(alice).fetch_one(&st.db).await.unwrap();
    assert_eq!(row, (None, None));
    assert_eq!(used(a2).await, 0);
    // Leaving releases the picture.
    let b1 = upload_png(&app, &tb).await;
    let bob_path = format!("/api/spaces/{sid}/members/{bob}");
    assert_eq!(patch(bob_path.clone(), tb.clone(), json!({"avatar": b1})).await, StatusCode::NO_CONTENT);
    assert_eq!(used(b1).await, 1);
    let (s, _) = call(&app, "DELETE", &bob_path, Some(&tb), None).await;
    assert_eq!(s, StatusCode::NO_CONTENT);
    assert_eq!(used(b1).await, 0);
    // Deleting the space releases the rest.
    assert_eq!(patch(me, ta.clone(), json!({"avatar": a3})).await, StatusCode::NO_CONTENT);
    assert_eq!(used(a3).await, 1);
    let (s, _) = call(&app, "DELETE", &format!("/api/spaces/{sid}"), Some(&ta), None).await;
    assert_eq!(s, StatusCode::NO_CONTENT);
    assert_eq!(used(a3).await, 0);
    std::fs::remove_dir_all(data).ok();
}

#[tokio::test]
async fn privacy() {
    let (app, _st, data) = open_server().await;
    let (ta, alice) = signup(&app, "alice", "Alice").await;
    let (tb, bob) = signup(&app, "bob", "Bob").await;
    let (tc, _) = signup(&app, "carol", "Carol").await;
    let put = |t: &str, v: Value| {
        let (app, t) = (app.clone(), t.to_string());
        async move { call(&app, "PUT", "/api/me/settings", Some(&t), Some(v)).await }
    };
    let dm = |t: &str, ids: Value| {
        let (app, t) = (app.clone(), t.to_string());
        async move { call(&app, "POST", "/api/dms", Some(&t), Some(json!({"recipients": ids}))).await }
    };
    let send = |t: &str, ch: Id, text: &str| {
        let (app, t, text) = (app.clone(), t.to_string(), text.to_string());
        async move { call(&app, "POST", &format!("/api/channels/{ch}/messages"), Some(&t), Some(json!({"content": text}))).await }
    };
    // A space of alice's; `who` joins through an invite.
    let space = |name: &'static str, who: Vec<String>| {
        let (app, ta) = (&app, &ta);
        async move {
            let (_, sp) = call(app, "POST", "/api/spaces", Some(ta), Some(json!({"name": name}))).await;
            let sid = sp["id"].as_i64().unwrap();
            let (_, inv) = call(app, "POST", &format!("/api/spaces/{sid}/invites"), Some(ta), Some(json!({}))).await;
            for t in who {
                let (s, _) = call(app, "POST", &format!("/api/invites/{}", inv["code"].as_str().unwrap()), Some(&t), None).await;
                assert_eq!(s, StatusCode::OK);
            }
            sid
        }
    };
    let s1 = space("s1", vec![tb.clone(), tc.clone()]).await;

    let (s, d) = dm(&tb, json!([alice])).await;
    assert_eq!(s, StatusCode::OK);
    let d_ab = d["id"].as_i64().unwrap();
    put(&ta, json!({"dm_from": "nobody"})).await;
    let (s, e) = send(&tb, d_ab, "hi").await;
    assert_eq!((s, e["code"].as_str()), (StatusCode::FORBIDDEN, Some("dm_closed")));
    assert_eq!(e["error"], "Alice isn't taking messages.");
    assert_eq!(dm(&tc, json!([alice])).await.0, StatusCode::FORBIDDEN);
    assert_eq!(dm(&tc, json!([alice, bob])).await.0, StatusCode::FORBIDDEN, "group DMs too");
    assert_eq!(send(&ta, d_ab, "hey bob").await.0, StatusCode::OK, "she can still write");
    assert_eq!(send(&tb, d_ab, "hi").await.0, StatusCode::OK, "chats you already have stay open");

    put(&ta, json!({"dm_from": "spaces", "dm_blocked_spaces": [s1]})).await;
    let (s, e) = dm(&tc, json!([alice])).await;
    assert_eq!(
        (s, e["error"].as_str()),
        (StatusCode::FORBIDDEN, Some("Alice only accepts messages from people in their spaces."))
    );
    space("s2", vec![tc.clone()]).await;
    assert_eq!(dm(&tc, json!([alice])).await.0, StatusCode::OK, "unless you share another space");

    put(&ta, json!({"calls_from": "nobody"})).await;
    let ring = format!("/api/channels/{d_ab}/ring");
    let (s, e) = call(&app, "POST", &ring, Some(&tb), None).await;
    assert_eq!((s, e["code"].as_str()), (StatusCode::FORBIDDEN, Some("call_closed")));
    put(&ta, json!({"dm_from": "spaces", "calls_from": "same", "dm_blocked_spaces": []})).await;
    assert_eq!(call(&app, "POST", &ring, Some(&tb), None).await.0, StatusCode::NO_CONTENT, "defaults = today's rules");
    // Settings of the wrong type are ignored (today's rules), never a 500 for the people who message you.
    put(&ta, json!({"dm_from": false, "calls_from": 0, "dm_blocked_spaces": "1,2"})).await;
    assert_eq!(send(&tb, d_ab, "still fine").await.0, StatusCode::OK);
    assert_eq!(dm(&tc, json!([alice])).await.0, StatusCode::OK);
    assert_eq!(call(&app, "POST", &ring, Some(&tb), None).await.0, StatusCode::NO_CONTENT);

    // Starting a call in an empty DM doesn't get round "Nobody" (its call message would make the chat "existing").
    let d_ac = dm(&tc, json!([alice])).await.1["id"].as_i64().unwrap();
    put(&ta, json!({"dm_from": "nobody"})).await;
    let join = json!({"sdp": "", "tracks": {}, "muted": false, "deafened": false});
    let (s, e) = call(&app, "POST", &format!("/api/channels/{d_ac}/voice"), Some(&tc), Some(join)).await;
    assert_eq!((s, e["code"].as_str()), (StatusCode::FORBIDDEN, Some("call_closed")));
    // An older app saves only the keys it knows; the privacy settings stay.
    put(&ta, json!({"recent_emoji": ["x"]})).await;
    let (s, e) = send(&tc, d_ac, "hi").await;
    assert_eq!((s, e["code"].as_str()), (StatusCode::FORBIDDEN, Some("dm_closed")));

    // No privacy settings, no shared space any more, empty DM: the first message still goes through.
    let (td, _) = signup(&app, "dave", "Dave").await;
    let (te, erin) = signup(&app, "erin", "Erin").await;
    let s3 = space("s3", vec![td.clone(), te.clone()]).await;
    let d_de = dm(&td, json!([erin])).await.1["id"].as_i64().unwrap();
    let (s, _) = call(&app, "DELETE", &format!("/api/spaces/{s3}/members/{erin}"), Some(&te), None).await;
    assert_eq!(s, StatusCode::NO_CONTENT);
    assert_eq!(send(&td, d_de, "hi erin").await.0, StatusCode::OK);
    let _ = std::fs::remove_dir_all(data);
}

#[tokio::test]
async fn new_space_uses_creator_language() {
    let (app, _st, data) = open_server().await;
    let (t, _) = signup(&app, "tuna", "Tuna").await;
    call(&app, "PUT", "/api/me/settings", Some(&t), Some(json!({"lang": "tr"}))).await;
    let (s, sp) = call(&app, "POST", "/api/spaces", Some(&t), Some(json!({"name": "Ev"}))).await;
    assert_eq!(s, StatusCode::OK, "{sp}");
    let names: Vec<&str> = sp["channels"].as_array().unwrap().iter().map(|c| c["name"].as_str().unwrap()).collect();
    assert!(names.contains(&"Yazı Kanalları") && names.contains(&"genel"), "{names:?}");
    assert_eq!(sp["roles"][0]["name"], json!("Yönetici"));
    let _ = std::fs::remove_dir_all(data);
}

#[tokio::test]
async fn search_folds_turkish_i() {
    let (app, _st, data) = open_server().await;
    let (ta, _) = signup(&app, "alice", "Alice").await;
    let (_, space) = call(&app, "POST", "/api/spaces", Some(&ta), Some(json!({"name": "Tr"}))).await;
    let ch = space["channels"].as_array().unwrap().iter().find(|c| c["name"] == "general").unwrap()["id"].as_i64().unwrap();
    let mut ids = vec![];
    for c in ["kırmızı araba", "İstanbul", "plain english"] {
        let (s, m) = call(&app, "POST", &format!("/api/channels/{ch}/messages"), Some(&ta), Some(json!({"content": c}))).await;
        assert_eq!(s, StatusCode::OK, "{m}");
        ids.push(m["id"].as_i64().unwrap());
    }
    for (q, want) in [("kirmizi", 0), ("KIRMIZI", 0), ("kırmızı", 0), ("istanbul", 1), ("İstanbul", 1), ("ISTANBUL", 1), ("english", 2)] {
        let (s, r) = call(&app, "GET", &format!("/api/search?q={q}"), Some(&ta), None).await;
        assert_eq!(s, StatusCode::OK, "{q}: {r}");
        let got: Vec<i64> = r["messages"].as_array().unwrap().iter().map(|m| m["id"].as_i64().unwrap()).collect();
        assert_eq!(got, [ids[want]], "query {q}");
    }
    let _ = std::fs::remove_dir_all(data);
}

/// A database that already holds messages (migrations 0001-0015) upgrades to 0016 and searches folded.
#[tokio::test]
async fn fold_migration_upgrades_existing_messages() {
    use sqlx::{sqlite::{SqliteConnectOptions, SqlitePoolOptions}, Executor};
    let opts = SqliteConnectOptions::new().filename(":memory:").foreign_keys(false);
    let db = SqlitePoolOptions::new().max_connections(1).connect_with(opts).await.unwrap();
    let m = sqlx::migrate!("../server/migrations");
    let apply = |lo: i64, hi: i64| {
        let db = db.clone();
        let sqls: Vec<_> = m.iter().filter(|x| x.version > lo && x.version <= hi).map(|x| x.sql.clone()).collect();
        async move { for s in sqls { db.execute(sqlx::raw_sql(s)).await.unwrap(); } }
    };
    apply(0, 15).await;
    for (id, c) in [(1, "kırmızı araba"), (2, "plain english")] {
        sqlx::query("INSERT INTO messages (id, channel_id, author_id, content) VALUES (?, 1, 1, ?)").bind(id).bind(c).execute(&db).await.unwrap();
    }
    apply(15, 16).await;
    let find = |q: &'static str| {
        let db = db.clone();
        async move { sqlx::query_scalar::<_, i64>("SELECT rowid FROM messages_fts WHERE messages_fts MATCH ?").bind(q).fetch_all(&db).await.unwrap() }
    };
    assert_eq!(find("\"kirmizi\"*").await, [1]);
    assert_eq!(find("\"english\"*").await, [2]);
}

/// Uploads some bytes without a channel and returns its upload id.
async fn upload_bytes(app: &Router, token: &str, bytes: Vec<u8>, ct: &str) -> Id {
    let req = Request::post("/api/uploads")
        .header("authorization", format!("Bearer {token}"))
        .header("content-type", ct)
        .header("x-filename", "clip.wav")
        .body(Body::from(bytes))
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let att: Value = serde_json::from_slice(&axum::body::to_bytes(res.into_body(), usize::MAX).await.unwrap()).unwrap();
    att["id"].as_i64().unwrap()
}

/// An 8-bit mono 8 kHz WAV of `ms` milliseconds.
fn wav(ms: usize) -> Vec<u8> {
    let len = ms * 8;
    let mut b = b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x40\x1f\0\0\x40\x1f\0\0\x01\0\x08\0data".to_vec();
    b.extend((len as u32).to_le_bytes());
    b.resize(b.len() + len, 128);
    b
}

#[tokio::test]
async fn sounds_in_space_settings() {
    let t = two_members().await;
    let (_, sp) = call(&t.app, "POST", "/api/spaces", Some(&t.owner), Some(json!({"name": "Fresh"}))).await;
    let starters: Vec<&str> = sp["sounds"].as_array().unwrap().iter().map(|s| s["starter"].as_str().unwrap()).collect();
    assert_eq!(starters, laklak_proto::STARTER_SOUNDS, "a new space gets the starters");
    assert_eq!(sp["sounds"][0]["name"], json!(""));
    let url = sp["sounds"][0]["url"].as_str().unwrap();
    let res = t.app.clone().oneshot(Request::get(url).body(Body::empty()).unwrap()).await.unwrap();
    assert_eq!((res.status(), res.headers()["content-type"].to_str().unwrap()), (StatusCode::OK, "audio/wav"));

    let path = format!("/api/spaces/{}/sounds", t.sid);
    let clip = upload_bytes(&t.app, &t.owner, wav(1000), "audio/wav").await;
    let long = upload_bytes(&t.app, &t.owner, wav(5200), "audio/wav").await;
    let body = |up: Id, ms: u32| json!({"upload_id": up, "name": "Bruh", "duration_ms": ms});
    assert_eq!(call(&t.app, "POST", &path, Some(&t.bob), Some(body(clip, 1000))).await.0, StatusCode::FORBIDDEN, "no Manage sounds");
    let png = upload_png(&t.app, &t.owner).await;
    let (s, e) = call(&t.app, "POST", &path, Some(&t.owner), Some(body(png, 1000))).await;
    assert_eq!((s, e["code"].as_str()), (StatusCode::BAD_REQUEST, Some("sound_bad_type")));
    let (s, e) = call(&t.app, "POST", &path, Some(&t.owner), Some(body(long, 2000))).await;
    assert_eq!((s, e["code"].as_str()), (StatusCode::BAD_REQUEST, Some("sound_too_long")), "the server measures; the claim doesn't count");
    let (s, snd) = call(&t.app, "POST", &path, Some(&t.owner), Some(body(clip, 4000))).await;
    assert_eq!(s, StatusCode::OK, "{snd}");
    let id = snd["id"].as_i64().unwrap();
    assert_eq!((snd["volume"].as_u64(), snd["added_by"].as_i64().is_some(), snd["duration_ms"].as_u64()), (Some(100), true, Some(1000)));
    let (s, e) = call(&t.app, "POST", &path, Some(&t.owner), Some(body(clip, 1000))).await;
    assert_eq!((s, e["code"].as_str()), (StatusCode::BAD_REQUEST, Some("upload_unknown")), "an upload makes one sound");

    let one = format!("{path}/{id}");
    assert_eq!(call(&t.app, "PATCH", &one, Some(&t.owner), Some(json!({"volume": 150, "name": "Tamam mı?"}))).await.0, StatusCode::NO_CONTENT);
    let (vol, name): (i64, String) = sqlx::query_as("SELECT volume, name FROM sounds WHERE id = ?").bind(id).fetch_one(&t.st.db).await.unwrap();
    assert_eq!((vol, name.as_str()), (100, "Tamam mı?"), "level capped at 100%");

    // 24 per space: 6 starters + 1 + 17 more rows = full.
    for i in 0..17 {
        sqlx::query("INSERT INTO sounds (space_id, starter, created_at) VALUES (?, 'applause', ?)").bind(t.sid).bind(i).execute(&t.st.db).await.unwrap();
    }
    let wav2 = upload_bytes(&t.app, &t.owner, wav(1000), "audio/wav").await;
    let (s, e) = call(&t.app, "POST", &path, Some(&t.owner), Some(body(wav2, 1000))).await;
    assert_eq!((s, e["code"].as_str()), (StatusCode::CONFLICT, Some("sounds_full")));

    assert_eq!(call(&t.app, "DELETE", &one, Some(&t.owner), None).await.0, StatusCode::NO_CONTENT);
    let used: i64 = sqlx::query_scalar("SELECT used FROM uploads WHERE id = ?").bind(clip).fetch_one(&t.st.db).await.unwrap();
    assert_eq!(used, 0, "the file goes to the upload GC");
    assert_eq!(call(&t.app, "DELETE", &one, Some(&t.owner), None).await.0, StatusCode::NOT_FOUND);
    let _ = std::fs::remove_dir_all(&t.data);
}

/// Spaces from before 0.15 get the starters and Use soundboard for @everyone.
#[tokio::test]
async fn soundboard_migration_seeds_existing_spaces() {
    use sqlx::{sqlite::{SqliteConnectOptions, SqlitePoolOptions}, Executor};
    let opts = SqliteConnectOptions::new().filename(":memory:").foreign_keys(false);
    let db = SqlitePoolOptions::new().max_connections(1).connect_with(opts).await.unwrap();
    let m = sqlx::migrate!("../server/migrations");
    let apply = |lo: i64, hi: i64| {
        let db = db.clone();
        let sqls: Vec<_> = m.iter().filter(|x| x.version > lo && x.version <= hi).map(|x| x.sql.clone()).collect();
        async move { for s in sqls { db.execute(sqlx::raw_sql(s)).await.unwrap(); } }
    };
    apply(0, 16).await;
    let old = (perm::EVERYONE_DEFAULT & !perm::USE_SOUNDBOARD) as i64;
    sqlx::query("INSERT INTO spaces (id, name, owner_id, created_at, everyone_permissions) VALUES (7, 'old', 1, 0, ?)").bind(old).execute(&db).await.unwrap();
    apply(16, 17).await;
    let starters: Vec<String> = sqlx::query_scalar("SELECT starter FROM sounds WHERE space_id = 7 ORDER BY id").fetch_all(&db).await.unwrap();
    assert_eq!(starters, laklak_proto::STARTER_SOUNDS);
    let everyone: i64 = sqlx::query_scalar("SELECT everyone_permissions FROM spaces WHERE id = 7").fetch_one(&db).await.unwrap();
    assert_ne!(everyone as u64 & perm::USE_SOUNDBOARD, 0);
    assert_eq!(everyone as u64, perm::EVERYONE_DEFAULT, "nothing else changes");
}

#[tokio::test]
async fn soundboard_in_a_call() {
    let t = two_members().await;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn({
        let app = t.app.clone();
        async move { axum::serve(listener, app).await.unwrap() }
    });
    let (mut ws_bob, _) = tokio_tungstenite::connect_async(format!("ws://{addr}/gateway?token={}", t.bob)).await.unwrap();
    next_event(&mut ws_bob, |e| matches!(e, Event::Ready(_))).await;
    let play = |tok: String, id: Id| {
        let app = t.app.clone();
        async move { call(&app, "POST", "/api/voice/sound", Some(&tok), Some(json!({"sound_id": id}))).await }
    };
    let ids: Vec<Id> = sqlx::query_scalar("SELECT id FROM sounds WHERE space_id = ? ORDER BY id").bind(t.sid).fetch_all(&t.st.db).await.unwrap();
    let starter = |i: usize| ids[i];
    assert_eq!(play(t.owner.clone(), starter(0)).await.0, StatusCode::NOT_FOUND, "not in a call");
    assert_eq!(join_call(&t.app, &t.bob, t.voice).await, StatusCode::OK);
    assert_eq!(join_call(&t.app, &t.owner, t.voice).await, StatusCode::OK);
    assert_eq!(play(t.owner.clone(), starter(0)).await.0, StatusCode::NO_CONTENT);
    next_event(&mut ws_bob, |e| matches!(e, Event::SoundPlay { sound, .. } if sound.starter.as_deref() == Some("applause"))).await;
    let (s, e) = play(t.owner.clone(), starter(1)).await;
    assert_eq!((s, e["code"].as_str()), (StatusCode::TOO_MANY_REQUESTS, Some("sound_cooldown")));
    assert!(e["retry_after_ms"].as_u64().unwrap() > 0);
    assert_eq!(play(t.bob.clone(), 1).await.0, StatusCode::NOT_FOUND, "not a sound of this space");
    // A deny on this voice channel for @everyone.
    let ow = format!("/api/channels/{}/permissions/{}", t.voice, t.sid);
    let (s, e) = call(&t.app, "PUT", &ow, Some(&t.owner), Some(json!({"kind": "role", "allow": 0, "deny": perm::USE_SOUNDBOARD}))).await;
    assert!(s.is_success(), "{e}");
    let (s, e) = play(t.bob.clone(), starter(1)).await;
    assert_eq!((s, e["code"].as_str()), (StatusCode::FORBIDDEN, Some("soundboard_denied")));
    call(&t.app, "DELETE", &ow, Some(&t.owner), None).await;
    // Server-muted: no sounds either.
    let (s, e) = call(&t.app, "PUT", &format!("/api/spaces/{}/voice/{}/mute", t.sid, t.bob_id), Some(&t.owner), None).await;
    assert!(s.is_success(), "{e}");
    let (s, e) = play(t.bob.clone(), starter(1)).await;
    assert_eq!((s, e["code"].as_str()), (StatusCode::FORBIDDEN, Some("soundboard_muted")));
    let _ = std::fs::remove_dir_all(&t.data);
}

/// Someone who added sounds deletes their account: the sounds stay, play and count once.
#[tokio::test]
async fn sounds_outlive_their_uploader() {
    let t = two_members().await;
    let all = perm::EVERYONE_DEFAULT | perm::MANAGE_SOUNDS;
    let (s, e) = call(&t.app, "PATCH", &format!("/api/spaces/{}", t.sid), Some(&t.owner), Some(json!({"everyone_permissions": all}))).await;
    assert!(s.is_success(), "{e}");
    let path = format!("/api/spaces/{}/sounds", t.sid);
    let up = upload_bytes(&t.app, &t.bob, wav(1000), "audio/wav").await;
    let (s, snd) = call(&t.app, "POST", &path, Some(&t.bob), Some(json!({"upload_id": up, "name": "Bob's", "duration_ms": 1000}))).await;
    assert_eq!(s, StatusCode::OK, "{snd}");
    let (s, e) = call(&t.app, "DELETE", "/api/me", Some(&t.bob), Some(json!({"password": "hunter2hunter2"}))).await;
    assert!(s.is_success(), "{e}");
    let res = t.app.clone().oneshot(Request::get(snd["url"].as_str().unwrap()).body(Body::empty()).unwrap()).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK, "the clip is still there");
    // 6 starters + Bob's: 17 more fill the space, and the 25th is refused.
    for _ in 0..17 {
        let up = upload_bytes(&t.app, &t.owner, wav(500), "audio/wav").await;
        let (s, e) = call(&t.app, "POST", &path, Some(&t.owner), Some(json!({"upload_id": up, "name": "x", "duration_ms": 500}))).await;
        assert_eq!(s, StatusCode::OK, "{e}");
    }
    let up = upload_bytes(&t.app, &t.owner, wav(500), "audio/wav").await;
    let (s, e) = call(&t.app, "POST", &path, Some(&t.owner), Some(json!({"upload_id": up, "name": "x", "duration_ms": 500}))).await;
    assert_eq!((s, e["code"].as_str()), (StatusCode::CONFLICT, Some("sounds_full")));
    // A row whose file is gone anyway doesn't use up a place.
    sqlx::query("UPDATE sounds SET upload_id = NULL WHERE id = ?").bind(snd["id"].as_i64().unwrap()).execute(&t.st.db).await.unwrap();
    let (s, e) = call(&t.app, "POST", &path, Some(&t.owner), Some(json!({"upload_id": up, "name": "x", "duration_ms": 500}))).await;
    assert_eq!(s, StatusCode::OK, "{e}");
    let _ = std::fs::remove_dir_all(&t.data);
}

// ---------------------------------------------------------------- profiles

fn err_code(r: &(StatusCode, Value)) -> (StatusCode, &str) {
    (r.0, r.1["code"].as_str().unwrap_or_default())
}

fn profile_body(games: Value) -> Value {
    json!({
        "look": {"background": {"kind": "gradient", "id": "neon"}, "accent": "#F0609E", "frame": "splash",
                 "blocks": [{"id": "games", "on": true}, {"id": "word", "on": false}]},
        "facts": {"languages": ["Turkish", "English", "turkish"], "time_zone": "Europe/Istanbul", "country": "Turkey", "pronouns": "she/her"},
        "interests": ["FPS", "Ranked"],
        "text_title": "Looking for",
        "text": "A duo for ranked.\nMic on.",
        "games": games,
    })
}

#[tokio::test]
async fn profiles_edit_view_and_in_common() {
    let (app, st, data) = open_server().await;
    let (ta, alice) = signup(&app, "alice", "Alice").await;
    let (tb, bob) = signup(&app, "bob", "Bob").await;
    let (tc, _) = signup(&app, "carol", "Carol").await;
    let (_, space) = call(&app, "POST", "/api/spaces", Some(&ta), Some(json!({"name": "Home"}))).await;
    let sid = space["id"].as_i64().unwrap();
    let (_, inv) = call(&app, "POST", &format!("/api/spaces/{sid}/invites"), Some(&ta), Some(json!({}))).await;
    call(&app, "POST", &format!("/api/invites/{}", inv["code"].as_str().unwrap()), Some(&tb), None).await;
    let put = |token: String, body: Value| {
        let app = app.clone();
        async move { call(&app, "PUT", "/api/me/profile", Some(&token), Some(body)).await }
    };
    let get = |token: String, user: Id| {
        let app = app.clone();
        async move { call(&app, "GET", &format!("/api/users/{user}/profile"), Some(&token), None).await }
    };
    let used = |id: Id| {
        let db = st.db.clone();
        async move { sqlx::query_scalar::<_, i64>("SELECT used FROM uploads WHERE id = ?").bind(id).fetch_one(&db).await.unwrap() }
    };

    // Nobody has a profile yet: the defaults.
    let (s, p) = get(tb.clone(), alice).await;
    assert_eq!(s, StatusCode::OK, "{p}");
    assert_eq!(p["look"]["background"], json!({"kind": "gradient", "id": "splash"}));
    assert_eq!(p["look"]["blocks"].as_array().unwrap().len(), 7, "every block, on");
    assert_eq!(p["in_common"]["spaces"], json!([sid]));
    assert_eq!(p["online_hours"].as_array().unwrap().len(), 24);
    assert_eq!(get(tc.clone(), alice).await.0, StatusCode::NOT_FOUND, "carol shares nothing with alice");

    let cover = upload_png(&app, &ta).await;
    let games = json!([
        {"appid": 730, "name": "Counter-Strike 2", "rank": "Premier 18,450", "role": "Entry", "hours": 1240, "lfg": true},
        {"name": "Okey 101", "color": "#c04d7e", "cover": cover},
    ]);
    let (s, p) = put(ta.clone(), profile_body(games.clone())).await;
    assert_eq!(s, StatusCode::OK, "{p}");
    assert_eq!(p["look"]["accent"], "#f0609e");
    assert_eq!(p["look"]["blocks"][0], json!({"id": "games", "on": true}), "your order first");
    assert_eq!(p["look"]["blocks"][1], json!({"id": "word", "on": false}));
    assert_eq!(p["facts"]["languages"], json!(["Turkish", "English"]), "repeats dropped");
    assert_eq!(p["games"][1]["cover_url"].as_str().map(|u| u.starts_with("/files/")), Some(true));
    assert_eq!(used(cover).await, 1, "the cover is claimed");
    let until = p["games"][0]["lfg_until"].as_i64().unwrap();
    let now = laklak_server::now_ms();
    assert!(until > now + 3 * 3_600_000 - 60_000 && until <= now + 3 * 3_600_000, "LFG for three hours");
    assert_eq!(p["games"][1]["lfg"], false);
    // Saving again keeps a running LFG's end.
    let (_, p) = put(ta.clone(), profile_body(games.clone())).await;
    assert_eq!(p["games"][0]["lfg_until"].as_i64(), Some(until));

    // Bob sees it, with what they share.
    let (_, p) = get(tb.clone(), alice).await;
    assert_eq!(p["facts"]["country"], "Turkey");
    assert_eq!(p["in_common"]["games"], json!([]));
    assert!(p["badges"].as_array().unwrap().iter().all(|b| b["progress"].is_null()), "progress only for yourself");
    let bobs_games = json!({"look": {}, "facts": {}, "interests": [], "games": [{"appid": 730, "name": "CS2"}, {"name": "okey 101 "}]});
    assert_eq!(put(tb.clone(), bobs_games).await.0, StatusCode::OK);
    let (_, p) = get(tb.clone(), alice).await;
    assert_eq!(p["in_common"]["games"], json!(["Counter-Strike 2", "Okey 101"]));

    // Who plays…? in the space.
    let (s, g) = call(&app, "GET", &format!("/api/spaces/{sid}/games"), Some(&tb), None).await;
    assert_eq!(s, StatusCode::OK, "{g}");
    assert_eq!((g["games"][0]["players"].clone(), g["games"][0]["lfg"].clone()), (json!(2), json!(1)));
    assert_eq!(g["lfg"], json!([alice]));
    let (_, pl) = call(&app, "GET", &format!("/api/spaces/{sid}/players?appid=730"), Some(&tb), None).await;
    let order: Vec<i64> = pl.as_array().unwrap().iter().map(|p| p["user_id"].as_i64().unwrap()).collect();
    assert_eq!(order, [alice, bob], "looking for a group first");
    let (_, pl) = call(&app, "GET", &format!("/api/spaces/{sid}/players?name=OKEY%20101"), Some(&tb), None).await;
    assert_eq!(pl.as_array().unwrap().len(), 2, "games not on Steam match by name");
    assert_eq!(call(&app, "GET", &format!("/api/spaces/{sid}/players"), Some(&tb), None).await.0, StatusCode::BAD_REQUEST);
    assert_eq!(call(&app, "GET", &format!("/api/spaces/{sid}/games"), Some(&tc), None).await.0, StatusCode::NOT_FOUND);

    // Refused at the door; a refused save changes nothing.
    let bad = StatusCode::BAD_REQUEST;
    let with = |path: &[&str], v: Value| {
        let mut b = profile_body(games.clone());
        let mut at = &mut b;
        for k in path {
            at = &mut at[*k];
        }
        *at = v;
        b
    };
    assert_eq!(err_code(&put(ta.clone(), with(&["look", "accent"], json!("pink"))).await), (bad, "color_invalid"));
    let nope = json!({"kind": "gradient", "id": "nope"});
    assert_eq!(err_code(&put(ta.clone(), with(&["look", "background"], nope)).await), (bad, "profile_background_invalid"));
    assert_eq!(err_code(&put(ta.clone(), with(&["look", "frame"], json!("flame"))).await), (bad, "frame_locked"));
    assert_eq!(err_code(&put(ta.clone(), with(&["look", "featured"], json!("word_streak_7"))).await), (bad, "badge_not_earned"));
    assert_eq!(err_code(&put(ta.clone(), with(&["facts", "time_zone"], json!("Europe/Ist anbul"))).await), (bad, "time_zone_invalid"));
    assert_eq!(err_code(&put(ta.clone(), with(&["facts", "pronouns"], json!("x".repeat(25)))).await), (bad, "field_too_long"));
    let tags: Vec<String> = (0..13).map(|i| format!("tag{i}")).collect();
    assert_eq!(err_code(&put(ta.clone(), with(&["interests"], json!(tags))).await), (bad, "interests_too_many"));
    assert_eq!(err_code(&put(ta.clone(), with(&["text"], json!("x".repeat(501)))).await), (bad, "field_too_long"));
    let seven: Vec<Value> = (0..7).map(|i| json!({"appid": 100 + i, "name": format!("G{i}")})).collect();
    assert_eq!(err_code(&put(ta.clone(), profile_body(json!(seven))).await), (bad, "games_too_many"));
    let twice = json!([{"appid": 730, "name": "CS2"}, {"appid": 730, "name": "Counter-Strike 2"}]);
    assert_eq!(err_code(&put(ta.clone(), profile_body(twice)).await), (bad, "game_twice"));
    let steam_cover = json!([{"appid": 730, "name": "CS2", "cover": cover}]);
    assert_eq!(err_code(&put(ta.clone(), profile_body(steam_cover)).await), (bad, "game_invalid"));
    assert_eq!(err_code(&put(ta.clone(), profile_body(json!([{"name": "X", "hours": 100_001}]))).await), (bad, "hours_too_many"));
    assert_eq!(err_code(&put(ta.clone(), profile_body(json!([{"name": "X", "color": "red"}]))).await), (bad, "color_invalid"));
    let bobs = upload_png(&app, &tb).await;
    let theirs = profile_body(json!([{"name": "X", "cover": bobs}]));
    assert_eq!(err_code(&put(ta.clone(), theirs).await), (bad, "upload_unknown"), "someone else's picture");
    let (_, p) = get(ta.clone(), alice).await;
    assert_eq!(p["games"].as_array().unwrap().len(), 2, "nothing changed");

    // An uploaded background; dropping the cover releases it.
    let bg = upload_png(&app, &ta).await;
    let mut b = profile_body(json!([games[0].clone()]));
    b["look"]["background"] = json!({"kind": "upload", "id": bg});
    let (s, p) = put(ta.clone(), b).await;
    assert_eq!(s, StatusCode::OK, "{p}");
    assert!(p["background_url"].as_str().unwrap().starts_with("/files/"));
    assert_eq!((used(bg).await, used(cover).await), (1, 0));
    std::fs::remove_dir_all(data).ok();
}

#[tokio::test]
async fn automatic_badges() {
    let t = two_members().await;
    let (app, db) = (t.app.clone(), t.st.db.clone());
    let owner: Id = sqlx::query_scalar("SELECT owner_id FROM spaces WHERE id = ?").bind(t.sid).fetch_one(&db).await.unwrap();
    // Bob found every word on the seven days up to yesterday, and spent 1,000 hours in calls.
    let today = (laklak_server::now_ms() + 60 * 60_000).div_euclid(86_400_000);
    for day in today - 7..today {
        for word in 1..=3 {
            sqlx::query(
                "INSERT INTO word_plays (user_id, lang, day, word, guesses, solved, finished_at) VALUES (?, 'en', ?, ?, '[\"crane\"]', 1, 1)",
            )
            .bind(t.bob_id)
            .bind(day)
            .bind(word)
            .execute(&db)
            .await
            .unwrap();
        }
    }
    sqlx::query("INSERT INTO user_stats (user_id, voice_ms) VALUES (?, ?)").bind(t.bob_id).bind(1000 * 3_600_000i64).execute(&db).await.unwrap();
    let get = |token: String, user: Id| {
        let app = app.clone();
        async move { call(&app, "GET", &format!("/api/users/{user}/profile"), Some(&token), None).await.1 }
    };
    let put = |token: String, body: Value| {
        let app = app.clone();
        async move { call(&app, "PUT", "/api/me/profile", Some(&token), Some(body)).await }
    };
    let badge = |p: &Value, key: &str| p["badges"].as_array().unwrap().iter().find(|b| b["key"] == key).cloned();
    let p = get(t.bob.clone(), t.bob_id).await;
    let week = json!([true, true, true, true, true, true, false]);
    assert_eq!(p["word"], json!({"streak": 7, "best": 7, "wins": 7, "points": 126, "week": week}));
    assert_eq!(p["voice_hours"], 1000);
    for key in ["word_streak_7", "word_wins_1", "voice_10", "voice_100", "voice_1000", "since_2026"] {
        assert!(badge(&p, key).unwrap()["earned_at"].is_i64(), "{key} earned");
    }
    let streak30 = badge(&p, "word_streak_30").unwrap();
    assert_eq!((streak30["earned_at"].clone(), streak30["progress"].clone()), (Value::Null, json!([7, 30])));
    assert_eq!(badge(&p, "stream_1").unwrap()["progress"], json!([0, 1]));
    // Rarity: half the members have the streak, everyone joined this year.
    assert_eq!(badge(&p, "word_streak_7").unwrap()["share"], 50.0);
    assert_eq!(badge(&p, "since_2026").unwrap()["share"], 100.0);
    assert_eq!(p["frames"], json!(["none", "accent", "splash", "double", "neon"]), "1,000 hours unlock Neon");
    let p = get(t.owner.clone(), t.bob_id).await;
    assert!(badge(&p, "word_streak_30").unwrap()["progress"].is_null());

    // Bob wears Neon, features a badge and hides another.
    let body = json!({"look": {"frame": "neon", "featured": "word_wins_1"}, "facts": {}, "interests": [], "games": [], "hidden_badges": ["voice_10"]});
    let (s, p) = put(t.bob.clone(), body).await;
    assert_eq!(s, StatusCode::OK, "{p}");
    assert_eq!(badge(&p, "voice_10").unwrap()["hidden"], true, "you still see what you hid");
    let p = get(t.owner.clone(), t.bob_id).await;
    assert_eq!((p["look"]["frame"].as_str(), p["look"]["featured"].as_str()), (Some("neon"), Some("word_wins_1")));
    assert!(badge(&p, "voice_10").is_none(), "others don't");
    let body = json!({"look": {"featured": "voice_10"}, "facts": {}, "interests": [], "games": [], "hidden_badges": ["voice_10"]});
    assert_eq!(put(t.bob.clone(), body).await.0, StatusCode::OK);
    assert!(get(t.owner.clone(), t.bob_id).await["look"]["featured"].is_null(), "a hidden badge isn't featured");

    // Calls: joining one ends looking for a group, going live counts, time in calls adds up.
    let body = json!({"look": {}, "facts": {}, "interests": [], "games": [{"appid": 730, "name": "CS2", "lfg": true}]});
    assert_eq!(put(t.owner.clone(), body).await.0, StatusCode::OK);
    let (_, sp) = call(&app, "GET", &format!("/api/spaces/{}/games", t.sid), Some(&t.owner), None).await;
    assert_eq!(sp["lfg"], json!([owner]));
    assert_eq!(join_call(&app, &t.owner, t.voice).await, StatusCode::OK);
    let (_, sp) = call(&app, "GET", &format!("/api/spaces/{}/games", t.sid), Some(&t.owner), None).await;
    assert_eq!(sp["lfg"], json!([]), "LFG ends when you join a call");
    let (s, e) = call(&app, "PATCH", "/api/voice", Some(&t.owner), Some(json!({"screen": true}))).await;
    assert!(s.is_success(), "{e}");
    assert_eq!(call(&app, "DELETE", "/api/voice", Some(&t.owner), None).await.0, StatusCode::NO_CONTENT);
    let (streams, voice_ms): (i64, i64) =
        sqlx::query_as("SELECT streams, voice_ms FROM user_stats WHERE user_id = ?").bind(owner).fetch_one(&db).await.unwrap();
    assert_eq!(streams, 1);
    assert!(voice_ms >= 0, "a row for the time in the call");
    let p = get(t.owner.clone(), owner).await;
    assert!(badge(&p, "stream_1").unwrap()["earned_at"].is_i64());

    // Usually online: days seen, per hour of the day (UTC), over the last four weeks.
    let hour = laklak_server::now_ms() / 3_600_000;
    for back in [0, 24, 48, 24 * 40] {
        sqlx::query("INSERT INTO online_hours (user_id, hour) VALUES (?, ?)").bind(t.bob_id).bind(hour - back).execute(&db).await.unwrap();
    }
    let p = get(t.owner.clone(), t.bob_id).await;
    assert_eq!(p["online_hours"][(hour % 24) as usize], 3, "the last four weeks only");
    let _ = std::fs::remove_dir_all(&t.data);
}

#[tokio::test]
async fn space_badges() {
    let t = two_members().await;
    let app = t.app.clone();
    let path = format!("/api/spaces/{}/badges", t.sid);
    let pic = upload_png(&app, &t.owner).await;
    let body = json!({"name": "Clan champion", "description": "Spring cup winner", "color": "#C04D7E", "icon": "trophy",
                      "image": pic, "recipients": [t.bob_id, t.bob_id]});
    let post = |token: String, body: Value| {
        let (app, path) = (app.clone(), path.clone());
        async move { call(&app, "POST", &path, Some(&token), Some(body)).await }
    };
    assert_eq!(err_code(&post(t.bob.clone(), body.clone()).await), (StatusCode::FORBIDDEN, "permission_required"));
    let (s, b) = post(t.owner.clone(), body.clone()).await;
    assert_eq!(s, StatusCode::OK, "{b}");
    let id = b["id"].as_i64().unwrap();
    assert_eq!((b["color"].as_str(), b["recipients"].as_array().unwrap().len()), (Some("#c04d7e"), 1));
    assert!(b["image"].as_str().unwrap().starts_with("/files/"));
    // It shows on Bob's profile with the space's name, and it has no rarity.
    let (_, p) = call(&app, "GET", &format!("/api/users/{}/profile", t.bob_id), Some(&t.owner), None).await;
    let sb = p["badges"].as_array().unwrap().iter().find(|x| x["kind"] == "space").unwrap().clone();
    assert_eq!(sb["space"]["space_name"], "Circuit Biscuit");
    assert_eq!((sb["share"].clone(), sb["key"].clone()), (Value::Null, json!(format!("space_{id}"))));
    // Members can list them.
    let (s, list) = call(&app, "GET", &path, Some(&t.bob), None).await;
    assert_eq!((s, list.as_array().unwrap().len()), (StatusCode::OK, 1));
    // Checked: colour, picture, name, recipients.
    let bad = StatusCode::BAD_REQUEST;
    let with = |k: &str, v: Value| {
        let mut b = body.clone();
        b["image"] = Value::Null;
        b[k] = v;
        b
    };
    assert_eq!(err_code(&post(t.owner.clone(), with("color", json!("pink"))).await), (bad, "color_invalid"));
    assert_eq!(err_code(&post(t.owner.clone(), with("icon", json!("skull"))).await), (bad, "badge_icon_invalid"));
    assert_eq!(err_code(&post(t.owner.clone(), with("recipients", json!([1]))).await), (bad, "badge_recipient_not_member"));
    assert_eq!(err_code(&post(t.owner.clone(), with("name", json!("   "))).await), (bad, "field_empty"));
    assert_eq!(err_code(&post(t.owner.clone(), with("description", json!("x".repeat(101)))).await), (bad, "field_too_long"));
    // Bob may feature it; then the admin takes it back.
    let feat = json!({"look": {"featured": format!("space_{id}")}, "facts": {}, "interests": [], "games": []});
    assert_eq!(call(&app, "PUT", "/api/me/profile", Some(&t.bob), Some(feat)).await.0, StatusCode::OK);
    let mut back = body.clone();
    back["recipients"] = json!([]);
    let (s, b) = call(&app, "PATCH", &format!("{path}/{id}"), Some(&t.owner), Some(back)).await;
    assert_eq!((s, b["recipients"].clone()), (StatusCode::OK, json!([])));
    let (_, p) = call(&app, "GET", &format!("/api/users/{}/profile", t.bob_id), Some(&t.owner), None).await;
    assert!(p["badges"].as_array().unwrap().iter().all(|x| x["kind"] != "space"), "taken back");
    assert!(p["look"]["featured"].is_null());
    // Deleting it lets its picture go.
    assert_eq!(call(&app, "DELETE", &format!("{path}/{id}"), Some(&t.owner), None).await.0, StatusCode::NO_CONTENT);
    let used: i64 = sqlx::query_scalar("SELECT used FROM uploads WHERE id = ?").bind(pic).fetch_one(&t.st.db).await.unwrap();
    assert_eq!(used, 0);
    assert_eq!(call(&app, "DELETE", &format!("{path}/{id}"), Some(&t.owner), None).await.0, StatusCode::NOT_FOUND);
    let _ = std::fs::remove_dir_all(&t.data);
}

#[tokio::test]
async fn steam_search_proxy() {
    let (app, st, data) = open_server().await;
    let (ta, _) = signup(&app, "alice", "Alice").await;
    let search = |q: String| {
        let (app, ta) = (app.clone(), ta.clone());
        async move { call(&app, "GET", &format!("/api/games/search?q={q}"), Some(&ta), None).await }
    };
    assert_eq!(call(&app, "GET", "/api/games/search?q=hades", None, None).await.0, StatusCode::UNAUTHORIZED);
    assert_eq!(err_code(&search("%20".into()).await), (StatusCode::BAD_REQUEST, "search_query_invalid"));
    assert_eq!(err_code(&search("x".repeat(65)).await), (StatusCode::BAD_REQUEST, "search_query_invalid"));
    let hades = laklak_proto::profile::StoreGame { appid: 1145350, name: "Hades II".into() };
    laklak_server::seed_search(&st, "Hades", vec![hades]);
    let (s, v) = search("hades".into()).await;
    assert_eq!((s, v), (StatusCode::OK, json!([{"appid": 1145350, "name": "Hades II"}])));
    // 30 a minute per person (one used above; refused queries don't count).
    for _ in 0..29 {
        assert_eq!(search("hades".into()).await.0, StatusCode::OK);
    }
    let r = search("hades".into()).await;
    assert_eq!(err_code(&r), (StatusCode::TOO_MANY_REQUESTS, "searches_too_many"));
    assert!(r.1["retry_after_ms"].as_u64().unwrap() > 0);
    std::fs::remove_dir_all(data).ok();
}

/// What a profile gives away to others: space badges only from shared spaces, no hidden badge through its frame,
/// nothing behind a switched-off block, and no badges of a space someone left.
#[tokio::test]
async fn profile_privacy() {
    let (app, st, data) = open_server().await;
    let (ta, _alice) = signup(&app, "alice", "Alice").await;
    let (tb, bob) = signup(&app, "bob", "Bob").await;
    let (tc, _carol) = signup(&app, "carol", "Carol").await;
    let space_with_bob = |owner: String, name: &'static str| {
        let (app, tb) = (app.clone(), tb.clone());
        async move {
            let (_, sp) = call(&app, "POST", "/api/spaces", Some(&owner), Some(json!({"name": name}))).await;
            let sid = sp["id"].as_i64().unwrap();
            let (_, inv) = call(&app, "POST", &format!("/api/spaces/{sid}/invites"), Some(&owner), Some(json!({}))).await;
            let (s, _) = call(&app, "POST", &format!("/api/invites/{}", inv["code"].as_str().unwrap()), Some(&tb), None).await;
            assert_eq!(s, StatusCode::OK);
            sid
        }
    };
    let home = space_with_bob(ta.clone(), "Home").await;
    let _second = space_with_bob(ta.clone(), "Second").await;
    let secret = space_with_bob(tc.clone(), "Secret club").await;
    let give = |token: String, sid: Id, name: &'static str| {
        let app = app.clone();
        async move {
            let body = json!({"name": name, "color": "#c04d7e", "icon": "star", "recipients": [bob]});
            let (s, b) = call(&app, "POST", &format!("/api/spaces/{sid}/badges"), Some(&token), Some(body)).await;
            assert_eq!(s, StatusCode::OK, "{b}");
        }
    };
    let get = |token: String| {
        let app = app.clone();
        async move { call(&app, "GET", &format!("/api/users/{bob}/profile"), Some(&token), None).await.1 }
    };
    let space_badges = |p: &Value| -> Vec<String> {
        p["badges"].as_array().unwrap().iter().filter(|b| b["kind"] == "space").map(|b| b["space"]["name"].as_str().unwrap().to_string()).collect()
    };

    // 1. Space badges only from spaces the viewer is in.
    give(tc.clone(), secret, "Inner circle").await;
    give(ta.clone(), home, "Regular").await;
    assert_eq!(space_badges(&get(ta.clone()).await), ["Regular"], "alice isn't in the secret club");
    assert_eq!(space_badges(&get(tc.clone()).await), ["Inner circle"]);
    assert_eq!(space_badges(&get(tb.clone()).await), ["Inner circle", "Regular"], "your own: all of them");

    // 3. A hidden badge's frame: others see no frame and no list of frames.
    sqlx::query("INSERT INTO user_stats (user_id, voice_ms) VALUES (?, ?)").bind(bob).bind(1000 * 3_600_000i64).execute(&st.db).await.unwrap();
    let put = |body: Value| {
        let (app, tb) = (app.clone(), tb.clone());
        async move {
            let (s, p) = call(&app, "PUT", "/api/me/profile", Some(&tb), Some(body)).await;
            assert_eq!(s, StatusCode::OK, "{p}");
        }
    };
    put(json!({"look": {"frame": "neon"}, "facts": {}, "interests": [], "games": []})).await;
    let p = get(ta.clone()).await;
    assert_eq!((p["look"]["frame"].clone(), p["frames"].clone()), (json!("neon"), json!([])), "frames are for the owner");
    put(json!({"look": {"frame": "neon"}, "facts": {}, "interests": [], "games": [], "hidden_badges": ["voice_1000"]})).await;
    assert_eq!(get(ta.clone()).await["look"]["frame"], "none", "the frame would give the hidden badge away");
    let own = get(tb.clone()).await;
    assert_eq!(own["look"]["frame"], "neon");
    assert!(own["frames"].as_array().unwrap().contains(&json!("neon")));

    // 4. Blocks switched off: others get nothing behind them.
    let today = (laklak_server::now_ms() + 60 * 60_000).div_euclid(86_400_000);
    sqlx::query("INSERT INTO word_plays (user_id, lang, day, word, guesses, solved, finished_at) VALUES (?, 'en', ?, 0, '[\"crane\"]', 1, 1)")
        .bind(bob).bind(today - 1).execute(&st.db).await.unwrap();
    let photo = upload_png(&app, &tb).await;
    assert_eq!(call(&app, "PATCH", "/api/me", Some(&tb), Some(json!({"photos": [photo]}))).await.0, StatusCode::OK);
    let off: Vec<Value> = ["about", "common", "games", "badges", "word", "photos", "text"].iter().map(|b| json!({"id": b, "on": false})).collect();
    let full = |blocks: Value| {
        json!({"look": {"blocks": blocks}, "facts": {"country": "Turkey"}, "interests": ["FPS"], "text_title": "Hi", "text": "Duo?",
               "games": [{"appid": 730, "name": "CS2", "rank": "Gold", "lfg": true}]})
    };
    put(full(json!(off))).await;
    let p = get(ta.clone()).await;
    assert_eq!((p["games"].clone(), p["interests"].clone(), p["text"].clone(), p["text_title"].clone()), (json!([]), json!([]), json!(""), json!("")));
    assert_eq!((p["badges"].clone(), p["photos"].clone(), p["in_common"].clone(), p["voice_hours"].clone()), (json!([]), json!([]), Value::Null, json!(0)));
    assert_eq!((p["word"]["wins"].clone(), p["word"]["week"][6].clone(), p["word"]["week"][5].clone()), (json!(0), json!(false), json!(false)));
    assert_eq!(p["facts"]["country"], "Turkey", "the header's facts aren't a block");
    let (_, g) = call(&app, "GET", &format!("/api/spaces/{home}/games"), Some(&ta), None).await;
    assert_eq!((g["games"].clone(), g["lfg"].clone()), (json!([]), json!([])), "nor in Who plays…?");
    let own = get(tb.clone()).await;
    assert_eq!((own["games"].as_array().unwrap().len(), own["word"]["wins"].clone(), own["text"].clone()), (1, json!(1), json!("Duo?")));
    put(full(json!([]))).await;
    let p = get(ta.clone()).await;
    assert_eq!((p["games"].as_array().unwrap().len(), p["word"]["wins"].clone(), p["photos"].as_array().unwrap().len()), (1, json!(1), 1));

    // 8. Leaving a space leaves its badges behind.
    assert_eq!(call(&app, "DELETE", &format!("/api/spaces/{home}/members/{bob}"), Some(&tb), None).await.0, StatusCode::NO_CONTENT);
    assert!(space_badges(&get(ta.clone()).await).is_empty(), "alice still shares a space with bob, but not that one");
    let left: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM space_badge_grants WHERE user_id = ? AND badge_id IN (SELECT id FROM space_badges WHERE space_id = ?)")
        .bind(bob).bind(home).fetch_one(&st.db).await.unwrap();
    assert_eq!(left, 0);
    std::fs::remove_dir_all(data).ok();
}

#[tokio::test]
async fn profile_lists_are_capped_before_work() {
    let (app, _st, data) = open_server().await;
    let (ta, _) = signup(&app, "alice", "Alice").await;
    let many: Vec<String> = (0..10_000).map(|i| format!("t{i}")).collect();
    let body = json!({"look": {}, "facts": {"languages": many}, "interests": [], "games": []});
    let (s, e) = call(&app, "PUT", "/api/me/profile", Some(&ta), Some(body)).await;
    assert_eq!((s, e["code"].as_str()), (StatusCode::BAD_REQUEST, Some("languages_too_many")));
    let (_, sp) = call(&app, "POST", "/api/spaces", Some(&ta), Some(json!({"name": "Home"}))).await;
    let ids: Vec<i64> = (0..10_000).collect();
    let body = json!({"name": "X", "color": "#c04d7e", "recipients": ids});
    let (s, e) = call(&app, "POST", &format!("/api/spaces/{}/badges", sp["id"]), Some(&ta), Some(body)).await;
    assert_eq!((s, e["code"].as_str()), (StatusCode::BAD_REQUEST, Some("badge_recipients_too_many")));
    std::fs::remove_dir_all(data).ok();
}
