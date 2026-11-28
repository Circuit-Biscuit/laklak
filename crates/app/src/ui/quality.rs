//! Connection quality in the voice card: the popover behind the signal icon, and the badge on others' tiles.
//! The numbers come from `voice::conn()` (polled every 2 s); the bands from `voice::quality`.

use std::time::Duration;

use leptos::prelude::*;
use leptos::task::spawn_local;
use laklak_proto::Id;

use super::icons::Icon;
use crate::store::store;
use crate::voice::{self, Quality};
use crate::{api, util};

/// The colour class for a quality; Good is the default green.
pub fn class(q: Option<Quality>) -> &'static str {
    match q {
        Some(Quality::Fair) => "q-fair",
        Some(Quality::Poor) => "q-poor",
        _ => "q-good",
    }
}

/// Your own line right now (`None` before the first measurement).
pub fn own() -> Option<Quality> {
    voice::conn().with(|c| c.as_ref().map(|c| voice::quality(c.rtt_ms, c.loss_pct)))
}

fn rate(kbps: u32) -> String {
    if kbps >= 1000 { format!("{:.1} Mbps", kbps as f64 / 1000.0) } else { format!("{kbps} kbps") }
}

fn host() -> String {
    let b = api::server();
    let h = b.trim_start_matches("https://").trim_start_matches("http://").trim_end_matches('/');
    if h.is_empty() { util::window().location().host().unwrap_or_default() } else { h.to_string() }
}

/// Badge on someone's tile: their mic reaches you badly while your own line is fine (else it's your line).
#[component]
pub fn TileBadge(user: Id) -> impl IntoView {
    let s = store();
    let bad = move || {
        (own() == Some(Quality::Good))
            .then(|| voice::conn().with(|c| c.as_ref().and_then(|c| c.mic_loss.get(&user).copied())))
            .flatten()
            .map(|l| voice::quality(0.0, l))
            .filter(|q| *q != Quality::Good)
    };
    move || {
        bad().map(|q| {
            view! {
                <span class=format!("tile-bad {}", class(Some(q))) title=move || format!("{}'s connection is unstable", s.name(user, s.nav.get().space))>
                    <Icon name="signal" size=14/>
                </span>
            }
        })
    }
}

#[component]
pub fn QualityPopover(x: f64, bottom: f64, open: RwSignal<Option<(f64, f64)>>) -> impl IntoView {
    let s = store();
    let close = move || open.set(None);
    // What you send: refreshed with the connection while the popover is open.
    let stats = RwSignal::new((None::<voice::Stats>, None::<voice::Stats>));
    let refresh = move || {
        spawn_local(async move {
            let (cam, screen) = s.call.with_untracked(|c| (c.video, c.screen));
            let cam = if cam { voice::stats("local:cam").await } else { None };
            let screen = if screen { voice::stats("local:screen").await } else { None };
            stats.try_set((cam, screen));
        });
    };
    refresh();
    if let Ok(h) = set_interval_with_handle(refresh, Duration::from_secs(2)) {
        on_cleanup(move || h.clear());
    }
    let send = move || {
        let c = voice::conn().get().unwrap_or_default();
        let (cam, screen) = stats.get();
        let mut parts = vec![format!("voice {} kbps", c.voice_kbps)];
        if let Some((what, st)) = screen.map(|s| ("screen", s)).or(cam.map(|s| ("camera", s))) {
            parts.push(format!("{what} {}p {} fps", st.height, st.fps));
        }
        parts.push(rate(c.send_kbps));
        parts.join(" · ")
    };
    let recv = move || {
        let c = voice::conn().get().unwrap_or_default();
        format!("{} streams · {}", c.recv_streams, rate(c.recv_kbps))
    };
    let ping = move || format!("{:.0} ms", voice::conn().get().unwrap_or_default().rtt_ms);
    let loss = move || format!("{:.1}%", voice::conn().get().unwrap_or_default().loss_pct);
    let jitter = move || format!("{:.0} ms", voice::conn().get().unwrap_or_default().jitter_ms);
    let cls = move |loss: bool| {
        let c = voice::conn().get().unwrap_or_default();
        class(Some(if loss { voice::quality(0.0, c.loss_pct) } else { voice::quality(c.rtt_ms, 0.0) }))
    };
    let state = move || match own() {
        Some(Quality::Poor) => "Poor",
        Some(Quality::Fair) => "Fair",
        _ => "Good",
    };
    let limit = move || stats.with(|(_, sc)| sc.as_ref().map(|s| s.limit.clone())).unwrap_or_default();
    let copy = move |_| {
        let ua = util::window().navigator().user_agent().unwrap_or_default();
        util::copy_text(&format!(
            "Connection: {}\nPing {}\nPacket loss {}\nJitter {}\nServer {}\nYou send: {}\nYou receive: {}\nLaklak {}\n{ua}",
            state(), ping(), loss(), jitter(), host(), send(), recv(), env!("CARGO_PKG_VERSION"),
        ));
        s.toast("Copied", false);
    };
    view! {
        <div class="pm-backdrop" on:click=move |_| close() on:contextmenu=move |e| { e.prevent_default(); close(); }></div>
        <div class="preset-menu q-pop" style=format!("left:{x}px;bottom:{bottom}px;width:272px")>
            <div class="pm-head">"Connection"</div>
            <div class=move || format!("q-state {}", class(own()))><Icon name="signal" size=14/>{state}</div>
            <div class="q-row"><span>"Ping"</span><b class=move || cls(false)>{ping}</b></div>
            <div class="q-row"><span>"Packet loss"</span><b class=move || cls(true)>{loss}</b></div>
            <div class="q-row"><span>"Jitter"</span><b>{jitter}</b></div>
            <div class="q-row"><span>"Server"</span><b class="ellipsis">{host}</b></div>
            <div class="q-row"><span>"You send"</span><b>{send}</b></div>
            <div class="q-row"><span>"You receive"</span><b>{recv}</b></div>
            {move || match limit().as_str() {
                "bandwidth" => Some(view! {
                    <div class="q-limit">"Your screen share is limited by your upload"<br/>"Try closing other downloads."</div>
                }.into_any()),
                "cpu" => Some(view! { <div class="q-limit">"Your computer is busy"</div> }.into_any()),
                _ => None,
            }}
            <div class="pm-sep"></div>
            <button class="pm-link" on:click=copy>"Copy details for bug reports"</button>
        </div>
    }
}
