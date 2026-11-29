//! Connection quality in the voice card: the popover behind the signal icon, and the badge on others' tiles.
//! The numbers come from `voice::conn()` (polled every 2 s); the bands from `voice::quality`.

use std::time::Duration;

use leptos::prelude::*;
use leptos::task::spawn_local;
use laklak_proto::Id;

use super::icons::Icon;
use crate::i18n::{t, text, use_i18n};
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
                <span class=format!("tile-bad {}", class(Some(q))) title=move || text("quality.unstable", &[("name", &s.name(user, s.nav.get().space))])>
                    <Icon name="signal" size=14/>
                </span>
            }
        })
    }
}

#[component]
pub fn QualityPopover(style: String, open: RwSignal<Option<String>>) -> impl IntoView {
    let s = store();
    let i18n = use_i18n();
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
        let mut parts = vec![text("quality.voice_rate", &[("kbps", &c.voice_kbps.to_string())])];
        if let Some((what, st)) = screen.map(|s| ("quality.screen", s)).or(cam.map(|s| ("quality.camera", s))) {
            parts.push(text("quality.video_rate", &[("what", &text(what, &[])), ("height", &st.height.to_string()), ("fps", &st.fps.to_string())]));
        }
        parts.push(rate(c.send_kbps));
        parts.join(" · ")
    };
    let recv = move || {
        let c = voice::conn().get().unwrap_or_default();
        crate::util::plural(crate::i18n::current(), "quality.streams", c.recv_streams as usize, &[("rate", &rate(c.recv_kbps))])
    };
    let ping = move || format!("{:.0} ms", voice::conn().get().unwrap_or_default().rtt_ms);
    let loss = move || format!("{:.1}%", voice::conn().get().unwrap_or_default().loss_pct);
    let jitter = move || format!("{:.0} ms", voice::conn().get().unwrap_or_default().jitter_ms);
    let cls = move |loss: bool| {
        let c = voice::conn().get().unwrap_or_default();
        class(Some(if loss { voice::quality(0.0, c.loss_pct) } else { voice::quality(c.rtt_ms, 0.0) }))
    };
    let state_key = move || match own() {
        Some(Quality::Poor) => "quality.poor",
        Some(Quality::Fair) => "quality.fair",
        _ => "quality.good",
    };
    let state = move || text(state_key(), &[]);
    let limit = move || stats.with(|(_, sc)| sc.as_ref().map(|s| s.limit.clone())).unwrap_or_default();
    let copy = move |_| {
        let ua = util::window().navigator().user_agent().unwrap_or_default();
        // The copied report is for bug reports, so it stays English whatever the interface language is.
        let en = laklak_proto::i18n::text("en", state_key(), &[]).unwrap_or_default();
        util::copy_text(&format!(
            "Connection: {en}\nPing {}\nPacket loss {}\nJitter {}\nServer {}\nYou send: {}\nYou receive: {}\nLaklak {}\n{ua}",
            ping(), loss(), jitter(), host(), send(), recv(), env!("CARGO_PKG_VERSION"),
        ));
        s.toast(text("quality.copied", &[]), false);
    };
    view! {
        <div class="pm-backdrop" on:click=move |_| close() on:contextmenu=move |e| { e.prevent_default(); close(); }></div>
        <div class="preset-menu q-pop" style=style>
            <div class="pm-head">{t!(i18n, quality.connection)}</div>
            <div class=move || format!("q-state {}", class(own()))><Icon name="signal" size=14/>{state}</div>
            <div class="q-row"><span>{t!(i18n, quality.ping)}</span><b class=move || cls(false)>{ping}</b></div>
            <div class="q-row"><span>{t!(i18n, quality.loss)}</span><b class=move || cls(true)>{loss}</b></div>
            <div class="q-row"><span>{t!(i18n, quality.jitter)}</span><b>{jitter}</b></div>
            <div class="q-row"><span>{t!(i18n, quality.server)}</span><b class="ellipsis">{host}</b></div>
            <div class="q-row"><span>{t!(i18n, quality.you_send)}</span><b>{send}</b></div>
            <div class="q-row"><span>{t!(i18n, quality.you_receive)}</span><b>{recv}</b></div>
            {move || match limit().as_str() {
                "bandwidth" => Some(view! {
                    <div class="q-limit">{t!(i18n, quality.limit_bandwidth)}<br/>{t!(i18n, quality.limit_bandwidth_tip)}</div>
                }.into_any()),
                "cpu" => Some(view! { <div class="q-limit">{t!(i18n, quality.limit_cpu)}</div> }.into_any()),
                _ => None,
            }}
            <div class="pm-sep"></div>
            <button class="pm-link" on:click=copy>{t!(i18n, quality.copy)}</button>
        </div>
    }
}
