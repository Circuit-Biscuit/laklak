//! The call stage: a grid of tiles (streams, cameras, avatars), focus mode with the people row under it, Video only,
//! the stream controls on a video, and the call bar.

use std::time::Duration;

use leptos::html;
use leptos::prelude::*;
use leptos::task::spawn_local;
use laklak_proto::{Id, VoiceState};
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;

use super::Avatar;
use super::icons::Icon;
use crate::store::{StreamPrefs, store};
use crate::i18n::text as tt;
use crate::{util, voice};

#[derive(Clone, PartialEq)]
struct Tile {
    key: String,
    user: Id,
    /// "cam", "screen" or "" (avatar only).
    kind: &'static str,
}

/// One tile per person, plus one per stream: streams, then cameras, then avatars; in each, you first, then by who
/// joined. Talking never reorders. Someone streaming without a camera has only the stream tile.
fn tiles(people: &[VoiceState], me: Id) -> Vec<Tile> {
    let mut v = vec![];
    for p in people {
        let user = p.user_id;
        if p.screen {
            v.push((0, p, Tile { key: format!("{user}:screen"), user, kind: "screen" }));
        }
        if p.video {
            v.push((1, p, Tile { key: format!("{user}:cam"), user, kind: "cam" }));
        } else if !p.screen {
            v.push((2, p, Tile { key: format!("{user}:avatar"), user, kind: "" }));
        }
    }
    v.sort_by_key(|(rank, p, _)| (*rank, p.user_id != me, p.joined_at, p.user_id));
    v.into_iter().map(|(_, _, t)| t).collect()
}

/// Gap between tiles in px (`.call-grid` in style.css).
const GAP: f64 = 8.0;
/// Avatar cells stop shrinking here; past it the grid scrolls.
const MIN_CELL: f64 = 96.0;
/// Narrower than this: two columns, each video full width at 16:9.
const NARROW: f64 = 480.0;

/// Columns, rows and cell size for `videos` 2×2 tiles and `avatars` 1×1 tiles in a `w`×`h` area: every column count
/// is tried and the one with the biggest cells (the smaller side; with only videos, the biggest 16:9 picture) wins.
/// Videos go first, `floor(cols / 2)` to a row pair; avatars fill the cells beside them (`grid-auto-flow: dense`),
/// then the rows below.
fn layout(w: f64, h: f64, videos: usize, avatars: usize) -> (usize, usize, f64) {
    let min_cols = if videos > 0 { 2 } else { 1 };
    let max_cols = (((w + GAP) / (MIN_CELL + GAP)).floor() as usize).max(min_cols);
    let mut best = (f64::MIN, min_cols, 1);
    for c in min_cols..=max_cols {
        let video_rows = if videos > 0 { 2 * videos.div_ceil(c / 2) } else { 0 };
        let beside = video_rows * c - 4 * videos;
        let rows = (video_rows + avatars.saturating_sub(beside).div_ceil(c)).max(1);
        let cell_w = (w - GAP * (c - 1) as f64) / c as f64;
        let cell_h = (h - GAP * (rows - 1) as f64) / rows as f64;
        // Only videos: what counts is how big a 16:9 picture shows in its 2×2 cells.
        let size = if avatars == 0 { (2.0 * cell_w + GAP).min((2.0 * cell_h + GAP) * 16.0 / 9.0) } else { cell_w.min(cell_h) };
        if size > best.0 + 0.5 {
            best = (size, c, rows);
        }
    }
    (best.1, best.2, best.0)
}

/// The grid's `style` (with `--cell`, the cell size avatars scale with), and whether it's the narrow layout.
fn grid_style(w: f64, h: f64, videos: usize, avatars: usize) -> (String, bool) {
    if w < NARROW {
        let cols = if videos + avatars <= 1 { 1 } else { 2 };
        let rows: Vec<&str> = std::iter::repeat_n("auto", videos).chain(std::iter::repeat_n("minmax(96px, 1fr)", avatars.div_ceil(cols))).collect();
        let cell = ((w - GAP * (cols - 1) as f64) / cols as f64).clamp(MIN_CELL, 160.0);
        return (format!("grid-template-columns:repeat({cols},minmax(0,1fr));grid-template-rows:{};--cell:{cell:.0}px", rows.join(" ")), true);
    }
    let (c, r, cell) = layout(w, h, videos, avatars);
    (format!("grid-template-columns:repeat({c},minmax(0,1fr));grid-template-rows:repeat({r},minmax({MIN_CELL}px,1fr));--cell:{:.0}px", cell.max(MIN_CELL)), false)
}

#[component]
pub fn CallView(channel: Id) -> impl IntoView {
    let s = store();
    let stage = NodeRef::<html::Div>::new();
    let people = Memo::new(move |_| {
        let me = s.me_id();
        let mut people = s.voice_in(channel);
        let c = s.call.get();
        // Show yourself right away, before the server's voice state arrives.
        if let Some(p) = people.iter_mut().find(|p| p.user_id == me) {
            p.video = c.video;
            p.screen = c.screen;
            p.muted = c.muted;
            p.deafened = c.deafened;
        } else {
            people.insert(0, VoiceState { user_id: me, channel_id: channel, muted: c.muted, deafened: c.deafened, video: c.video, screen: c.screen, ..Default::default() });
        }
        people
    });
    let list = Memo::new(move |_| tiles(&people.get(), s.me_id()));
    // Video only: avatar tiles fold into one strip. Per device, for every call.
    let video_only = Memo::new(move |_| s.prefs.with(|p| p.video_only));
    let set_video_only = move |on: bool| {
        s.prefs.update(|p| p.video_only = on);
        s.save_prefs();
        // A focused avatar is hidden now: unfocus it rather than bring it back big when Video only goes off.
        if on && s.call.with_untracked(|c| c.focus.as_deref().is_some_and(|k| k.ends_with(":avatar"))) {
            s.call.update(|c| c.focus = None);
        }
    };
    let shown = Memo::new(move |_| {
        let all = list.get();
        if video_only.get() { all.into_iter().filter(|t| !t.kind.is_empty()).collect() } else { all }
    });
    let hidden = Memo::new(move |_| if video_only.get() { list.with(|l| l.iter().filter(|t| t.kind.is_empty()).map(|t| t.user).collect()) } else { vec![] });
    let focus = Memo::new(move |_| {
        let f = s.call.with(|c| c.focus.clone());
        f.filter(|k| shown.with(|l| l.iter().any(|t| &t.key == k)))
    });
    // The focused tile itself: a memo, so other people's changes don't remount it (full screen, an open menu).
    let focused_tile = Memo::new(move |_| focus.get().and_then(|k| shown.with(|l| l.iter().find(|t| t.key == k).cloned())));
    // Android shows the focused watched stream in the system's small window when you leave the app.
    Effect::new(move |_| {
        let on = focus.get().and_then(|k| k.strip_suffix(":screen").and_then(|u| u.parse::<Id>().ok())).is_some_and(|u| s.call.with(|c| c.watched.contains(&u)));
        voice::android_set_watching(on);
    });
    on_cleanup(|| voice::android_set_watching(false));
    let others = move || -> Vec<Tile> {
        let f = focus.get();
        shown.get().into_iter().filter(|t| Some(&t.key) != f.as_ref()).collect()
    };
    // The grid's size, for its column count.
    let grid = NodeRef::<html::Div>::new();
    let size = RwSignal::new((0.0, 0.0));
    let observer = StoredValue::new_local(None::<(web_sys::ResizeObserver, Closure<dyn FnMut()>)>);
    grid.on_load(move |el| {
        let target = el.clone();
        let measure = move || {
            // Less the 3 px padding on each side.
            size.try_set((f64::from(target.client_width()) - 6.0, f64::from(target.client_height()) - 6.0));
        };
        measure();
        let cb = Closure::<dyn FnMut()>::new(measure);
        if let Ok(ro) = web_sys::ResizeObserver::new(cb.as_ref().unchecked_ref()) {
            ro.observe(&el);
            observer.set_value(Some((ro, cb)));
        }
    });
    on_cleanup(move || {
        observer.try_with_value(|o| if let Some((ro, _)) = o { ro.disconnect() });
    });
    let layout_now = Memo::new(move |_| {
        let (w, h) = size.get();
        let videos = shown.with(|l| l.iter().filter(|t| !t.kind.is_empty()).count());
        let avatars = shown.with(|l| l.len()) - videos;
        grid_style(w, h, videos, avatars)
    });
    // The people row under a focused video can fold away; the video grows by its height.
    let row_folded = RwSignal::new(false);
    // Its height: dragged at its top edge, remembered on this device.
    let (row_default, row_min, row_max) = crate::store::CALL_ROW_HEIGHT;
    let row_h = RwSignal::new(s.prefs.with_untracked(|p| p.call_row_height).clamp(row_min, row_max));
    let set_row_h = move |h: i32| row_h.set(h.clamp(i32::from(row_min), i32::from(row_max)) as u16);
    let save_row_h = move || {
        let h = row_h.get_untracked();
        s.prefs.update(|p| p.call_row_height = h);
        s.save_prefs();
    };
    // (pointer y, height) when the drag started
    let row_drag = RwSignal::new(None::<(i32, i32)>);
    let row_mv = window_event_listener(leptos::ev::mousemove, move |e| {
        if let Some((y0, h0)) = row_drag.get_untracked() {
            set_row_h(h0 + y0 - e.client_y());
        }
    });
    let row_up = window_event_listener(leptos::ev::mouseup, move |_| {
        if row_drag.get_untracked().is_some() {
            row_drag.set(None);
            save_row_h();
        }
    });
    on_cleanup(move || {
        row_mv.remove();
        row_up.remove();
    });
    // Stop watching in the call bar: the stream you're looking at, else the first one you watch.
    let watching = Memo::new(move |_| {
        let focused = focus.get().and_then(|k| k.strip_suffix(":screen").and_then(|u| u.parse::<Id>().ok()));
        s.call.with(|c| {
            focused.filter(|u| c.watched.contains(u)).or_else(|| list.with(|l| l.iter().find(|t| t.kind == "screen" && c.watched.contains(&t.user)).map(|t| t.user)))
        })
    });
    let stop_watching = move |_| {
        let Some(u) = watching.get_untracked() else { return };
        voice::set_watch(u, false);
        let key = format!("{u}:screen");
        s.call.update(|c| if c.focus.as_deref() == Some(&key) { c.focus = None });
    };
    let title = move || s.channel(channel).map(|c| if c.kind.is_dm() { s.channel_title(&c) } else { c.name }).unwrap_or_default();
    // Full screen follows the browser's own state, so leaving it with Esc (or the OS) flips the button back too.
    let full = RwSignal::new(document().fullscreen_element().is_some());
    let fs_listener = window_event_listener_untyped("fullscreenchange", move |_| full.set(document().fullscreen_element().is_some()));
    on_cleanup(move || fs_listener.remove());
    let fullscreen = move |_| {
        if document().fullscreen_element().is_some() {
            document().exit_fullscreen();
        } else if let Some(el) = stage.get_untracked() {
            let _ = el.request_fullscreen();
        }
    };
    // Fill window: the call covers the whole window (sidebars and all) without going full screen. Esc goes back.
    let theater = RwSignal::new(false);
    let esc = window_event_listener(leptos::ev::keydown, move |e| {
        if e.key() == "Escape" && theater.get_untracked() {
            theater.set(false);
        }
    });
    on_cleanup(move || esc.remove());
    view! {
        <div class="call" class:theater=move || theater.get() node_ref=stage>
            <div class="call-head">
                <Icon name="speaker" size=18/>
                <span class="ellipsis call-title">{title}</span>
                <span class="call-count">{move || util::plural(crate::i18n::current(), "call.people", people.with(|p| p.len()), &[])}</span>
                <button class="vo-chip" class:on=move || video_only.get() aria-pressed=move || video_only.get().to_string()
                    title=move || tt("call.vo.tip", &[]) aria-label=move || tt("call.vo.label", &[])
                    on:click=move |_| set_video_only(!video_only.get_untracked())>
                    <Icon name="video" size=16/><span class="vo-label">{move || tt("call.vo.label", &[])}</span><span class="vo-switch"><i></i></span>
                </button>
            </div>
            <div class="call-stage" class:focused=move || focus.get().is_some()>
                {move || focused_tile.get().map(|t| view! {
                    <div class="call-focus"><TileView t=t big=true/></div>
                })}
                <Show when=move || video_only.get() && shown.with(|l| l.is_empty())>
                    <VideoEmpty people=people set_video_only=set_video_only/>
                </Show>
                <div class="call-row" class:folded=move || focus.get().is_some() && row_folded.get()
                    class:dragging=move || row_drag.get().is_some() style:--row-h=move || format!("{}px", row_h.get())
                    class:hidden={move || shown.with(|l| l.len()) <= usize::from(focus.get().is_some())}>
                    <Show when=move || focus.get().is_some() && !row_folded.get() && shown.with(|l| l.len() > 1)>
                        <div class="row-resize" class:active=move || row_drag.get().is_some() tabindex="0" role="separator"
                            aria-orientation="horizontal" aria-label=move || tt("call.row_resize", &[]) title=move || tt("sidebar.resize_tip", &[])
                            aria-valuenow=move || row_h.get().to_string() aria-valuemin=row_min.to_string() aria-valuemax=row_max.to_string()
                            on:mousedown=move |e| {
                                e.prevent_default();
                                row_drag.set(Some((e.client_y(), i32::from(row_h.get_untracked()))));
                            }
                            on:dblclick=move |_| { row_h.set(row_default); save_row_h(); }
                            on:keydown=move |e| {
                                let step = match e.key().as_str() { "ArrowUp" => 16, "ArrowDown" => -16, _ => return };
                                e.prevent_default();
                                set_row_h(i32::from(row_h.get_untracked()) + step);
                                save_row_h();
                            }></div>
                    </Show>
                    <Show when=move || row_drag.get().is_some()>
                        <div class="resize-cover rows"></div>
                    </Show>
                    <Show when=move || focus.get().is_some() && shown.with(|l| l.len() > 1)>
                        <button class="row-handle" aria-expanded=move || (!row_folded.get()).to_string()
                            title=move || tt(if row_folded.get() { "call.row_show" } else { "call.row_hide" }, &[])
                            aria-label=move || tt(if row_folded.get() { "call.row_show" } else { "call.row_hide" }, &[])
                            on:click=move |_| row_folded.update(|f| *f = !*f)>
                            {move || view! { <Icon name=if row_folded.get() { "chevron-up" } else { "chevron" } size=16/> }}
                        </button>
                    </Show>
                    <div class="call-grid" class:strip=move || focus.get().is_some() class:narrow=move || focus.get().is_none() && layout_now.with(|l| l.1)
                        style=move || if focus.get().is_some() { String::new() } else { layout_now.with(|l| l.0.clone()) } node_ref=grid>
                        <For each=others key=|t| t.key.clone() let:t>
                            <TileView t=t big=false/>
                        </For>
                    </div>
                </div>
                <Show when=move || !hidden.with(|h| h.is_empty()) && !shown.with(|l| l.is_empty())>
                    <HiddenStrip hidden=hidden set_video_only=set_video_only/>
                </Show>
            </div>
            <div class="call-controls">
                <Show when=move || watching.get().is_some()>
                    <button class="round stop-pill" title=move || tt("call.stop_watching", &[]) on:click=stop_watching>
                        <Icon name="eye-off"/><span>{move || tt("call.stop_watching", &[])}</span>
                    </button>
                    <span class="bar-sep"></span>
                </Show>
                <button class="round" class:off=move || s.call.with(|c| c.muted) title=move || tt("call.mute", &[]) on:click=|_| voice::toggle_mute()>
                    {move || view! { <Icon name=if s.call.with(|c| c.muted) { "mic-off" } else { "mic" }/> }}
                </button>
                <button class="round" class:off=move || s.call.with(|c| c.deafened) title=move || tt("call.deafen", &[]) on:click=|_| voice::toggle_deafen()>
                    {move || view! { <Icon name=if s.call.with(|c| c.deafened) { "headphones-off" } else { "headphones" }/> }}
                </button>
                <button class="round" class:on=move || s.call.with(|c| c.video) title=move || tt("call.camera", &[]) on:click=|_| voice::toggle_camera()><Icon name="video"/></button>
                <super::share::ShareButton class="round" size=20/>
                <button class="round danger" title=move || tt("call.leave", &[]) on:click=|_| voice::leave()><Icon name="hangup"/></button>
                <button class="round ghost" title=move || tt(if theater.get() { "call.theater_exit" } else { "call.theater" }, &[])
                    on:click=move |_| theater.update(|t| *t = !*t)>
                    {move || view! { <Icon name=if theater.get() { "shrink" } else { "expand" }/> }}
                </button>
                <button class="round ghost" title=move || tt(if full.get() { "call.full_exit" } else { "call.full" }, &[]) on:click=fullscreen>
                    {move || view! { <Icon name=if full.get() { "minimize" } else { "maximize" }/> }}
                </button>
            </div>
            <Show when=move || s.call.with(|c| c.connecting)>
                <div class="call-connecting"><div class="spinner"></div>{move || tt("call.connecting", &[])}</div>
            </Show>
            <Show when=move || store().prefs.with(|p| p.push_to_talk)>
                <div class="ptt-hint" class:live=move || s.call.with(|c| c.ptt_down)>
                    {move || if s.call.with(|c| c.ptt_down) { tt("call.ptt_talking", &[]) } else { tt("call.ptt_hint", &[("key", &store().prefs.with(|p| p.ptt_key.clone()))]) }}
                </div>
            </Show>
        </div>
    }
}

/// Video only: the people without video in one strip (who, how many, who's talking), and Show all.
#[component]
fn HiddenStrip(hidden: Memo<Vec<Id>>, set_video_only: impl Fn(bool) + Copy + Send + Sync + 'static) -> impl IntoView {
    let s = store();
    let me = s.me_id();
    let talking = move || {
        let who = hidden.with(|h| s.call.with(|c| h.iter().find(|&&u| c.speaking.contains(&u)).copied()))?;
        Some(tt("call.vo.talking", &[("name", &s.name(who, s.nav.get().space))]))
    };
    view! {
        <div class="vo-strip">
            <span class="vo-stack">
                <For each=move || hidden.get() key=|u| *u let:u>
                    <button class="vo-av" title=move || s.name(u, s.nav.get().space) disabled=u == me
                        on:click=move |e| super::volume::open_user_menu(&e, u, s.nav.get_untracked().space)>
                        <Avatar user=u size=26 ring=true space=s.nav.get_untracked().space/>
                    </button>
                </For>
            </span>
            <span class="vo-count ellipsis">
                <b>{move || util::plural(crate::i18n::current(), "call.vo.hidden", hidden.with(|h| h.len()), &[])}</b>
                {move || talking().map(|t| view! { <span class="muted">" · "{t}</span> })}
            </span>
            <button class="vo-show" on:click=move |_| set_video_only(false)><Icon name="eye" size=16/>{move || tt("call.vo.show_all", &[])}</button>
        </div>
    }
}

/// Video only, and nobody has video: one way out instead of a blank call.
#[component]
fn VideoEmpty(people: Memo<Vec<VoiceState>>, set_video_only: impl Fn(bool) + Copy + Send + Sync + 'static) -> impl IntoView {
    let s = store();
    const SHOWN: usize = 6;
    view! {
        <div class="vo-empty">
            <span class="vo-empty-icon"><Icon name="video-off" size=26/></span>
            <b class="vo-empty-title">{move || tt("call.vo.empty_title", &[])}</b>
            <span class="muted small">{move || util::plural(crate::i18n::current(), "call.vo.empty_text", people.with(|p| p.len()), &[])}</span>
            <span class="vo-stack">
                {move || people.with(|p| p.iter().take(SHOWN).map(|v| v.user_id).collect::<Vec<_>>()).into_iter().map(|u| view! {
                    <Avatar user=u size=30 space=s.nav.get_untracked().space/>
                }).collect_view()}
                {move || {
                    let more = people.with(|p| p.len()).saturating_sub(SHOWN);
                    (more > 0).then(|| view! { <span class="vo-more">{format!("+{more}")}</span> })
                }}
            </span>
            <button class="btn primary" on:click=move |_| set_video_only(false)><Icon name="eye" size=18/>" "{move || tt("call.vo.show_everyone", &[])}</button>
        </div>
    }
}

#[component]
fn TileView(t: Tile, big: bool) -> impl IntoView {
    let s = store();
    let me = s.me_id();
    let el = NodeRef::<html::Div>::new();
    let video = NodeRef::<html::Video>::new();
    let user = t.user;
    let kind = t.kind;
    let key = t.key.clone();
    let src_key = if user == me && !kind.is_empty() { format!("local:{kind}") } else { format!("{user}:{kind}") };
    let has_video = !kind.is_empty();
    // Muted, and whether they have a camera (a stream without one is their only tile: muted and the talking ring
    // show on it). Read live, so a change doesn't remount the tile.
    let state = Memo::new(move |_| {
        if user == me {
            s.call.with(|c| (c.muted || c.deafened, c.video))
        } else {
            s.voice.with(|v| v.get(&user).map_or((false, false), |p| (p.muted || p.deafened, p.video)))
        }
    });
    let solo = move || kind == "screen" && !state.get().1;
    let muted = move || state.get().0 && (kind != "screen" || solo());
    let live = RwSignal::new(false);
    let k2 = src_key.clone();
    Effect::new(move |_| {
        voice::tracks_version().track();
        if let Some(el) = video.get() {
            voice::attach(&el, &k2);
            live.set(voice::has(&k2));
        }
    });
    let speaking = move || s.call.with(|c| c.speaking.contains(&user));
    // A remote screen share is a card until you press Watch: no frames exist before that.
    let remote_screen = user != me && kind == "screen";
    let carded = move || remote_screen && !s.call.with(|c| c.watched.contains(&user));
    let (kf, kp) = (key.clone(), key.clone());
    let popped = move || s.call.with(|c| c.popped.as_deref() == Some(&kp));
    // Hovering a camera or screen: your own shows what it sends; on someone else's the controls show, with what
    // you receive in the quality menu.
    let hovered = RwSignal::new(false);
    let menu = RwSignal::new(None::<String>);
    let info = RwSignal::new(None::<voice::Stats>);
    if has_video {
        let k3 = src_key.clone();
        if let Ok(h) = set_interval_with_handle(move || {
            if hovered.get_untracked() || menu.with_untracked(|m| m.is_some()) {
                let k = k3.clone();
                spawn_local(async move {
                    let st = voice::stats(&k).await;
                    info.try_set(st);
                });
            }
        }, Duration::from_millis(1000)) {
            on_cleanup(move || h.clear());
        }
    }
    // The controls fade out after 2 s without the mouse moving (moving, or Tab into them, brings them back).
    let awake = RwSignal::new(false);
    let nap = StoredValue::new(None::<TimeoutHandle>);
    let stop_nap = move || {
        if let Some(h) = nap.try_update_value(Option::take).flatten() {
            h.clear();
        }
    };
    let wake = move || {
        awake.set(true);
        stop_nap();
        nap.set_value(set_timeout_with_handle(move || { awake.try_set(false); }, Duration::from_secs(2)).ok());
    };
    on_cleanup(stop_nap);
    let controls = user != me && has_video;
    let toggle_focus = move |_| {
        let k = key.clone();
        s.call.update(|c| c.focus = if c.focus.as_deref() == Some(&k) { None } else { Some(k) });
    };
    view! {
        <div class="tile" class:big=big class:vid=has_video class:speaking=move || speaking() && kind != "screen" class:screen=kind == "screen"
            class:sounding=move || kind != "screen" && crate::soundboard::playing().with(|m| m.contains_key(&user)) class:mirror=user == me && kind == "cam"
            class:awake=move || awake.get() || menu.with(|m| m.is_some())
            node_ref=el on:click=toggle_focus title=move || tt("call.click_focus", &[])
            on:contextmenu=move |e| if user != me { super::volume::open_user_menu(&e, user, s.nav.get_untracked().space) }
            on:mouseenter=move |_| hovered.set(true) on:mousemove=move |_| wake()
            on:mouseleave=move |_| { hovered.set(false); awake.set(false); stop_nap(); }>
            {(user == me && has_video).then(|| view! {
                <Show when=move || hovered.get() && info.with(|i| i.as_ref().is_some_and(|i| i.height > 0))>
                    <div class="tile-stats">{move || info.get().map(|st| stats_line(&st))}</div>
                </Show>
            })}
            {has_video.then(|| view! {
                <video node_ref=video autoplay=true playsinline=true prop:muted=true class:hidden=move || carded() || !live.get()></video>
            })}
            {controls.then(|| view! { <TileControls user=user kind=kind src_key=src_key.clone() tile=el video=video info=info menu=menu carded=Signal::derive(carded)/> })}
            <Show when=move || popped()>
                <div class="watch-card popped">
                    <div class="watch-bg"><Avatar user=user size=240 space=s.nav.get_untracked().space/></div>
                    <div class="watch-body">
                        <div class="watch-name">{move || tt("call.floating", &[])}</div>
                        <button class="btn primary" on:click=|e| { e.stop_propagation(); voice::pop_in(); }>{move || tt("call.bring_back", &[])}</button>
                        <button class="btn" on:click=move |e| { e.stop_propagation(); voice::set_watch(user, false); s.call.update(|c| c.focus = None); }>{move || tt("call.stop_watching", &[])}</button>
                    </div>
                </div>
            </Show>
            <Show when=carded>
                <div class="watch-card">
                    <div class="watch-bg"><Avatar user=user size=240 space=s.nav.get_untracked().space/></div>
                    <div class="watch-body">
                        <div class="watch-name">{move || s.name(user, s.nav.get().space)}" "<span class="live">{move || live_tag()}</span></div>
                        <button class="btn primary" on:click={
                            let kf = kf.clone();
                            move |e| { e.stop_propagation(); voice::set_watch(user, true); s.call.update(|c| c.focus = Some(kf.clone())); }
                        }>{move || tt("call.watch_stream", &[])}</button>
                        {move || {
                            let n = s.call.with(|c| c.channel).map_or(0, |ch| voice::watchers(ch, user));
                            (n > 0).then(|| view! { <div class="muted small">{move || tt("call.watching", &[("n", &n.to_string())])}</div> })
                        }}
                    </div>
                </div>
            </Show>
            <Show when=move || !carded() && (!has_video || !live.get())>
                <div class="tile-avatar"><Avatar user=user size=if big { 120 } else { 72 } space=s.nav.get_untracked().space/></div>
            </Show>
            // A stream's chip is top left with a small picture; everyone else's is bottom left.
            <div class="tile-name" class:speaking=move || solo() && speaking() class:hidden=move || kind == "screen" && carded()>
                {(kind == "screen").then(|| view! { <Avatar user=user size=20 space=s.nav.get_untracked().space/> })}
                {move || muted().then(|| view! { <Icon name="mic-off" size=14/> })}
                <span class="ellipsis">{move || s.name(user, s.nav.get().space)}</span>
                {(kind != "screen").then(|| view! { <super::soundboard::SoundChip user=user/> })}
                {(user != me).then(|| view! { <super::quality::TileBadge user=user/> })}
                {(kind == "screen").then(|| view! { <span class="live">{move || live_tag()}</span> })}
                {(kind == "screen" && big).then(|| view! {
                    {move || {
                        let n = s.call.with(|c| c.channel).map_or(0, |ch| voice::watchers(ch, user));
                        (n > 0).then(|| view! { <span class="tile-watchers"><Icon name="eye" size=14/>{move || tt("call.watching", &[("n", &n.to_string())])}</span> })
                    }}
                })}
            </div>
        </div>
    }
}

/// On someone else's camera or stream, shown while the mouse moves over it: pop out (streams, top right); volume
/// (streams), quality and this video's full screen along the bottom.
#[component]
fn TileControls(
    user: Id,
    kind: &'static str,
    src_key: String,
    tile: NodeRef<html::Div>,
    video: NodeRef<html::Video>,
    info: RwSignal<Option<voice::Stats>>,
    menu: RwSignal<Option<String>>,
    carded: Signal<bool>,
) -> impl IntoView {
    let s = store();
    let stream = kind == "screen";
    let key = format!("{user}:{kind}");
    let (k1, k2) = (src_key.clone(), src_key);
    let picked = Memo::new(move |_| s.call.with(|c| c.layers.get(&k1).cloned().unwrap_or_else(|| "auto".into())));
    // "1080p 60": what arrives now.
    let now = move || info.get().filter(|st| st.height > 0).map(|st| format!("{}p {}", st.height, st.fps));
    let qbtn = NodeRef::<html::Button>::new();
    let open_menu = move |e: leptos::ev::MouseEvent| {
        e.stop_propagation();
        if menu.get_untracked().is_some() {
            return menu.set(None);
        }
        if let Some(b) = qbtn.get_untracked() {
            menu.set(Some(util::pop_at(&b, 300.0)));
        }
    };
    // This video alone, full screen.
    let full = RwSignal::new(false);
    let is_full = move || document().fullscreen_element().is_some_and(|f| tile.get_untracked().is_some_and(|t| js_sys::Object::is(&f, &t)));
    let fs_listener = window_event_listener_untyped("fullscreenchange", move |_| { full.try_set(is_full()); });
    on_cleanup(move || fs_listener.remove());
    let toggle_full = move |e: leptos::ev::MouseEvent| {
        e.stop_propagation();
        if is_full() {
            document().exit_fullscreen();
        } else if let Some(t) = tile.get_untracked() {
            let _ = t.request_fullscreen();
        }
    };
    let volume = move || s.settings.with(|st| st.stream_volumes.get(&user).copied().unwrap_or(100));
    let before_mute = StoredValue::new(100u16);
    let set_volume = move |v: u16| s.settings.update(|st| { st.stream_volumes.insert(user, v); });
    let pop_out = move |e: leptos::ev::MouseEvent| {
        e.stop_propagation();
        let Some(el) = video.get_untracked() else { return };
        let key = key.clone();
        spawn_local(async move {
            if voice::pop_out(&el).await.as_bool() == Some(true) {
                s.call.update(|c| c.popped = Some(key));
            }
        });
    };
    view! {
        <Show when=move || !carded.get()>
            <div class="tile-ctl" on:click=|e| e.stop_propagation()>
                <div class="tile-scrim top"></div>
                <div class="tile-scrim"></div>
                {(stream && voice::can_pop_out()).then(|| view! {
                    <button class="glass tile-popout" title=move || tt("call.pop_out_tip", &[]) aria-label=move || tt("call.pop_out", &[]) on:click=pop_out.clone()>
                        <Icon name="pop-out" size=18/>
                    </button>
                })}
                <div class="tile-dock">
                    {stream.then(|| view! {
                        <span class="glass tile-vol">
                            <button title=move || tt(if volume() == 0 { "call.stream_unmute" } else { "call.stream_mute" }, &[])
                                aria-label=move || tt(if volume() == 0 { "call.stream_unmute" } else { "call.stream_mute" }, &[])
                                on:click=move |_| {
                                    let v = volume();
                                    if v > 0 { before_mute.set_value(v); set_volume(0); } else { set_volume(before_mute.get_value().max(5)); }
                                    s.save_settings();
                                }>
                                {move || view! { <Icon name=if volume() == 0 { "speaker-off" } else { "speaker" } size=18/> }}
                            </button>
                            <input type="range" min="0" max="200" step="5" aria-label=move || tt("call.stream_volume", &[]) title=move || format!("{}%", volume())
                                prop:value=move || volume().to_string()
                                on:input=move |e| set_volume(event_target_value(&e).parse().unwrap_or(100))
                                on:change=move |_| s.save_settings()/>
                        </span>
                    })}
                    <span class="grow"></span>
                    <button class="glass tile-q" node_ref=qbtn aria-haspopup="menu" aria-expanded=move || menu.with(|m| m.is_some()).to_string()
                        title=move || tt("call.quality_title", &[]) on:click=open_menu>
                        {move || if picked.get() == "auto" {
                            view! { <span class="q-tag">{tt("call.quality.auto", &[])}</span>{now()} }.into_any()
                        } else {
                            quality_label(&picked.get()).into_any()
                        }}
                        <Icon name="chevron-up" size=14/>
                    </button>
                    <button class="glass" title=move || tt(if full.get() { "call.full_exit" } else { "call.full_video" }, &[])
                        aria-label=move || tt(if full.get() { "call.full_exit" } else { "call.full_video" }, &[]) on:click=toggle_full>
                        {move || view! { <Icon name=if full.get() { "minimize" } else { "maximize" } size=18/> }}
                    </button>
                </div>
            </div>
        </Show>
        {move || menu.get().map(|style| view! {
            <div class="pm-backdrop" on:click=move |e| { e.stop_propagation(); menu.set(None); }></div>
            <div class="preset-menu q-menu" style=style role="menu" on:click=|e| e.stop_propagation()>
                <div class="pm-head">{move || tt("call.quality_title", &[])}</div>
                {QUALITIES.iter().map(|&v| {
                    let k = k2.clone();
                    let sub = move || match v {
                        "auto" => match now() {
                            Some(n) => tt("call.quality.auto_now", &[("now", &n)]),
                            None => tt("call.quality.auto_sub", &[]),
                        },
                        "h" => tt("call.quality.source_sub", &[("name", &s.name(user, s.nav.get().space))]),
                        "m" => tt("call.quality.m_sub", &[]),
                        _ => tt("call.quality.l_sub", &[]),
                    };
                    view! {
                        <button class="pm-item" role="menuitemradio" aria-checked=move || (picked.get() == v).to_string() class:active=move || picked.get() == v
                            on:click=move |e| { e.stop_propagation(); voice::set_layer(&k, v); menu.set(None); }>
                            <span class="pm-check q-check">{move || (picked.get() == v).then(|| view! { <Icon name="check" size=16/> })}</span>
                            <span class="pm-text"><b>{move || quality_label(v)}</b><span>{sub}</span></span>
                        </button>
                    }
                }).collect_view()}
                {move || info.get().filter(|st| st.height > 0).map(|st| view! {
                    <div class="pm-sep"></div>
                    <div class="q-receiving">{tt("call.quality.receiving", &[("stats", &stats_line(&st))])}</div>
                })}
            </div>
        })}
    }
}

/// What you can pick to receive of someone's camera or screen: simulcast layers (glue.js `LAYERS`). Auto goes by
/// what your connection carries.
const QUALITIES: [&str; 4] = ["auto", "h", "m", "l"];

fn quality_label(v: &str) -> String {
    match v {
        "auto" => tt("call.quality.auto", &[]),
        "h" => tt("call.quality.source", &[]),
        "m" => "720p".into(),
        _ => "360p".into(),
    }
}

/// The "LIVE" badge.
fn live_tag() -> String {
    crate::i18n::upper(&tt("call.live", &[]), crate::i18n::current())
}

fn rate(kbps: u32) -> String {
    if kbps >= 1000 { format!("{:.1} Mbit/s", f64::from(kbps) / 1000.0) } else { format!("{kbps} kbit/s") }
}

/// "1920×1080 · 30 fps · 3.1 Mbit/s · VP8"
fn stats_line(st: &voice::Stats) -> String {
    let mut v = vec![format!("{}×{}", st.width, st.height), format!("{} fps", st.fps)];
    if st.kbps > 0 {
        v.push(rate(st.kbps));
    }
    if !st.codec.is_empty() {
        v.push(st.codec.clone());
    }
    v.join(" · ")
}

/// Your screen's height in real pixels ("Source").
fn screen_height() -> u32 {
    let w = util::window();
    let h = w.screen().ok().and_then(|s| s.height().ok()).unwrap_or(1080);
    (f64::from(h) * w.device_pixel_ratio()).round() as u32
}

/// What "Auto" sends for this height and frame rate (16:9; the same rule as `autoKbps` in glue.js).
fn auto_kbps(height: u32, fps: u32) -> u32 {
    let h = f64::from(if height == 0 { screen_height() } else { height.min(screen_height()) });
    (h * h * 16.0 / 9.0 * f64::from(fps) * 0.1 / 1000.0).clamp(1000.0, 15000.0) as u32
}

/// (height, fps, keep motion smooth); names and descriptions are `call.preset.<key>.*`, in `PRESET_KEYS` order.
pub(super) const PRESETS: [(u32, u32, bool); 3] = [(1080, 15, false), (720, 60, true), (720, 30, false)];
pub(super) const PRESET_KEYS: [&str; 3] = ["text", "gaming", "low"];
const HEIGHTS: [u32; 5] = [480, 720, 1080, 1440, 0];
const RATES: [u32; 4] = [5, 15, 30, 60];

/// Screen share quality, like Discord's Go Live window, but every setting can change while you're live (no
/// picking the window again) and it shows what actually goes out and what holds it back.
#[component]
pub fn GoLive() -> impl IntoView {
    let s = store();
    let live = move || s.call.with(|c| c.screen);
    let p = move || s.prefs.with(|p| p.stream.clone());
    let update = move |f: Box<dyn FnOnce(&mut StreamPrefs)>| {
        s.prefs.update(|p| f(&mut p.stream));
        s.save_prefs();
        // Also before going live: the capture itself asks for this frame rate.
        voice::apply_stream();
    };
    let screen_h = screen_height();
    let stats = RwSignal::new(None::<voice::Stats>);
    if let Ok(h) = set_interval_with_handle(move || {
        if s.call.with_untracked(|c| c.screen) {
            spawn_local(async move {
                let st = voice::stats("local:screen").await;
                stats.try_set(st);
            });
        }
    }, Duration::from_millis(1000)) {
        on_cleanup(move || h.clear());
    }
    let close = move || s.modal.set(None);
    let held_back = move || stats.get().and_then(|st| match st.limit.as_str() {
        "bandwidth" => Some(tt("call.held.bandwidth", &[])),
        "cpu" => Some(tt("call.held.cpu", &[])),
        "other" => Some(tt("call.held.other", &[])),
        _ => None,
    });
    view! {
        <h2>{move || tt(if live() { "call.golive.stream_settings" } else { "call.golive.share_screen" }, &[])}</h2>
        <p class="modal-text">{move || tt(if live() { "call.golive.note_live" } else { "call.golive.note" }, &[])}</p>
        <div class="choice-row golive-presets">
            {PRESETS.iter().zip(PRESET_KEYS).map(|(&(h, fps, motion), key)| view! {
                <button class="choice" class:active=move || { let x = p(); x.height == h && x.fps == fps && x.motion == motion && x.kbps == 0 }
                    on:click=move |_| update(Box::new(move |x| { x.height = h; x.fps = fps; x.motion = motion; x.kbps = 0; }))>
                    <b>{move || tt(&format!("call.preset.{key}.name"), &[])}</b><span class="muted small">{move || tt(&format!("call.preset.{key}.what"), &[])}</span>
                </button>
            }).collect_view()}
        </div>
        <div class="golive-grid">
            <span class="golive-label">{move || tt("call.golive.resolution", &[])}</span>
            <div class="seg">
                {HEIGHTS.iter().map(|&h| {
                    let too_big = h != 0 && h > screen_h;
                    view! {
                        <button class:active=move || p().height == h prop:disabled=too_big
                            title=move || if too_big { tt("call.golive.too_big", &[]) } else { String::new() }
                            on:click=move |_| update(Box::new(move |x| x.height = h))>{move || if h == 0 { tt("call.quality.source", &[]) } else { format!("{h}p") }}</button>
                    }
                }).collect_view()}
            </div>
            <span class="golive-label">{move || tt("call.golive.frame_rate", &[])}</span>
            <div class="seg">
                {RATES.iter().map(|&f| view! {
                    <button class:active=move || p().fps == f on:click=move |_| update(Box::new(move |x| x.fps = f))>{format!("{f} fps")}</button>
                }).collect_view()}
            </div>
            <span class="golive-label">{move || tt("call.golive.bitrate", &[])}</span>
            <div class="slider-row">
                <input type="range" min="0" max="20000" step="500" prop:value=move || p().kbps.to_string()
                    on:input=move |e| { let v = event_target_value(&e).parse().unwrap_or(0); update(Box::new(move |x| x.kbps = v)) }/>
                <span class="slider-value wide">{move || {
                    let x = p();
                    if x.kbps == 0 { tt("call.golive.auto_rate", &[("rate", &rate(auto_kbps(x.height, x.fps)))]) } else { rate(x.kbps) }
                }}</span>
            </div>
            <span class="golive-label">{move || tt("call.golive.cant_keep_up", &[])}</span>
            <div class="seg">
                <button class:active=move || !p().motion on:click=move |_| update(Box::new(|x| x.motion = false))
                    title=move || tt("call.golive.sharp_tip", &[])>{move || tt("call.golive.sharp", &[])}</button>
                <button class:active=move || p().motion on:click=move |_| update(Box::new(|x| x.motion = true))
                    title=move || tt("call.golive.smooth_tip", &[])>{move || tt("call.golive.smooth", &[])}</button>
            </div>
        </div>
        <label class="check"><input type="checkbox" prop:checked=move || p().audio
            on:change=move |e| { let v = event_target_checked(&e); update(Box::new(move |x| x.audio = v)) }/>
            {move || tt(if live() { "call.golive.audio_live" } else { "call.golive.audio" }, &[])}</label>
        {move || {
            voice::tracks_version().get();
            (live() && p().audio && !voice::has("local:screen_audio")).then(|| view! {
                <p class="muted small">{move || tt("call.golive.no_sound", &[])}" "
                    <button class="btn link" on:click=|_| voice::share_screen(true)>{move || tt("call.golive.share_again", &[])}</button></p>
            })
        }}
        <Show when=live>
            <div class="golive-stats">
                <b>{move || tt("call.golive.live_now", &[])}</b>
                <span>{move || stats.get().filter(|st| st.height > 0).map(|st| tt("call.golive.sending", &[("stats", &stats_line(&st))])).unwrap_or_else(|| tt("call.golive.measuring", &[]))}</span>
                {move || held_back().map(|t| view! { <span class="warn">{t}</span> })}
            </div>
        </Show>
        <div class="modal-foot">
            {move || if live() {
                view! {
                    <button class="btn danger-link" on:click=move |_| { close(); voice::toggle_screen(); }>{move || tt("call.golive.stop", &[])}</button>
                    <button class="btn primary" on:click=move |_| close()>{move || tt("call.golive.done", &[])}</button>
                }.into_any()
            } else {
                view! {
                    <button class="btn" on:click=move |_| close()>{move || tt("call.golive.cancel", &[])}</button>
                    <button class="btn primary" on:click=move |_| { close(); voice::toggle_screen(); }><Icon name="screen" size=18/>" "{move || tt("call.golive.go_live", &[])}</button>
                }.into_any()
            }}
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_picks_the_biggest_cells() {
        // The board's 572 × 296 call area.
        let cr = |videos, avatars| {
            let (c, r, _) = layout(572.0, 296.0, videos, avatars);
            (c, r)
        };
        assert_eq!(cr(0, 2), (2, 1));
        assert_eq!(cr(1, 4), (4, 2));
        assert_eq!(cr(2, 7), (5, 3));
        // Only videos: side by side when wide, stacked when tall.
        assert_eq!(cr(2, 0), (4, 2));
        let (c, r, _) = layout(530.0, 480.0, 2, 0);
        assert_eq!((c, r), (2, 4));
        // Just you: one cell, the whole area.
        assert_eq!(cr(0, 1), (1, 1));
        // A crowd scrolls instead of shrinking cells below 96 px wide.
        let (c, _) = cr(0, 60);
        assert!((572.0 - GAP * (c - 1) as f64) / c as f64 >= MIN_CELL);
        // Narrow: two columns, videos full width.
        let (style, narrow) = grid_style(300.0, 500.0, 1, 4);
        assert!(narrow);
        assert!(style.starts_with("grid-template-columns:repeat(2,minmax(0,1fr));grid-template-rows:auto minmax(96px, 1fr) minmax(96px, 1fr);"));
    }

    #[test]
    fn tile_order() {
        let p = |user_id, joined_at, video, screen| VoiceState { user_id, joined_at, video, screen, ..Default::default() };
        // 1 is you; 2 streams without a camera (one tile); 3 has a camera; 4 and 5 are avatars in join order.
        let people = [p(5, 50, false, false), p(4, 40, false, false), p(3, 30, true, false), p(2, 20, false, true), p(1, 60, false, false)];
        let keys: Vec<String> = tiles(&people, 1).into_iter().map(|t| t.key).collect();
        assert_eq!(keys, ["2:screen", "3:cam", "1:avatar", "4:avatar", "5:avatar"]);
    }
}
