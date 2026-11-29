//! Link previews under messages: YouTube (thumbnail, then the player in place), page cards, pictures, videos.

use leptos::prelude::*;
use laklak_proto::{ChannelKind, Embed, EmbedKind, Id};

use super::Avatar;
use super::icons::Icon;
use crate::store::{Modal, open_channel, store};
use crate::i18n::text as tt;
use crate::{desktop, voice};

/// Links in previews open in the browser, never inside Laklak.
fn open(url: String) -> impl Fn(leptos::ev::MouseEvent) + Clone {
    move |e: leptos::ev::MouseEvent| {
        e.prevent_default();
        desktop::open_url(&url);
    }
}

/// GIFs, and WebPs from KLIPY (its GIF picker serves animated WebP; other .webp files are usually photos).
pub fn is_animated(url: &str) -> bool {
    // Upload URLs carry the file name percent-encoded, dot included ("anim%2Egif").
    let path = url.split(['?', '#']).next().unwrap_or("").to_ascii_lowercase().replace("%2e", ".");
    let host = path.split("://").nth(1).and_then(|r| r.split('/').next()).unwrap_or("");
    path.ends_with(".gif") || (path.ends_with(".webp") && (host == "klipy.com" || host.ends_with(".klipy.com")))
}

/// An image that, if animated and autoplay is off, shows its first frame until hovered. Click opens the viewer,
/// or runs `on_open` instead.
#[component]
pub fn StillImage(
    src: String,
    class: &'static str,
    #[prop(optional)] width: Option<u32>,
    #[prop(optional)] height: Option<u32>,
    #[prop(optional, into)] alt: String,
    #[prop(optional)] on_open: Option<Callback<()>>,
) -> impl IntoView {
    use wasm_bindgen::{JsCast, closure::Closure};
    let s = store();
    let open_full = {
        let full = src.clone();
        move |_| match on_open {
            Some(f) => f.run(()),
            None => s.modal.set(Some(Modal::Image(full.clone()))),
        }
    };
    let img = {
        let src = src.clone();
        let open_full = open_full.clone();
        move || view! {
            <img class=class src=src.clone() alt=alt.clone() loading="lazy" referrerpolicy="no-referrer" width=width height=height
                on:click=open_full.clone()/>
        }
    };
    if !is_animated(&src) {
        return img().into_any();
    }
    let autoplay = move || s.settings.with(|x| x.gif_autoplay);
    let playing = RwSignal::new(false);
    let still_img = img.clone();
    let still = move || {
        let canvas = NodeRef::<leptos::html::Canvas>::new();
        let still_src = src.clone();
        // ponytail: stills load every GIF on the page eagerly; lazy-load them if long histories get slow.
        canvas.on_load(move |c| {
            let Ok(image) = web_sys::HtmlImageElement::new() else { return };
            image.set_referrer_policy("no-referrer");
            let (im, cv) = (image.clone(), c);
            let onload = Closure::<dyn FnMut()>::new(move || {
                cv.set_width(im.natural_width());
                cv.set_height(im.natural_height());
                if let Some(ctx) = cv.get_context("2d").ok().flatten().and_then(|c| c.dyn_into::<web_sys::CanvasRenderingContext2d>().ok()) {
                    let _ = ctx.draw_image_with_html_image_element(&im, 0.0, 0.0);
                }
            });
            image.set_onload(Some(onload.as_ref().unchecked_ref()));
            onload.forget();
            image.set_src(&still_src);
        });
        let open_full = open_full.clone();
        let img = still_img.clone();
        view! {
            <span class="gif-still" class:playing=move || playing.get()
                on:mouseenter=move |_| playing.set(true) on:mouseleave=move |_| playing.set(false)>
                <canvas class=class node_ref=canvas
                    style:width=width.map(|w| format!("{w}px")) style:height=height.map(|h| format!("{h}px"))
                    on:click=open_full></canvas>
                <span class="gif-badge">"GIF"</span>
                {move || playing.get().then(|| img())}
            </span>
        }
    };
    // The canvas stays in layout while the <img> plays over it, so the box never collapses under the pointer.
    (move || if autoplay() { img().into_any() } else { still().into_any() }).into_any()
}

#[component]
pub fn EmbedView(e: Embed) -> impl IntoView {
    let s = store();
    match e.kind {
        EmbedKind::Image => {
            let src = e.image.clone().unwrap_or_else(|| e.url.clone());
            view! { <StillImage src class="embed-image"/> }.into_any()
        }
        EmbedKind::Video => {
            let src = e.video.clone().unwrap_or_else(|| e.url.clone());
            view! { <video class="embed-video" src=src controls=true preload="metadata"></video> }.into_any()
        }
        EmbedKind::Youtube => {
            let playing = RwSignal::new(false);
            let player = e.video.clone().unwrap_or_default();
            let thumb = e.image.clone().unwrap_or_default();
            view! {
                <div class="embed youtube" style:border-left-color=e.color.clone().unwrap_or_default()>
                    <div class="embed-site">{e.site.clone()}{(!e.author.is_empty()).then(|| format!(" · {}", e.author))}</div>
                    {(!e.title.is_empty()).then(|| view! {
                        <a class="embed-title" href=e.url.clone() on:click=open(e.url.clone())>{e.title.clone()}</a>
                    })}
                    <div class="embed-player">
                        {move || if playing.get() {
                            view! {
                                <iframe src=player.clone() title=move || tt("embed.youtube", &[]) referrerpolicy="strict-origin-when-cross-origin"
                                    allow="autoplay; encrypted-media; picture-in-picture; fullscreen" allowfullscreen=true></iframe>
                            }.into_any()
                        } else {
                            view! {
                                <button class="embed-thumb" title=move || tt("embed.play", &[]) on:click=move |_| playing.set(true)>
                                    <img src=thumb.clone() alt="" loading="lazy" referrerpolicy="no-referrer"/>
                                    <span class="embed-play" aria-hidden="true"></span>
                                </button>
                            }.into_any()
                        }}
                    </div>
                </div>
            }
            .into_any()
        }
        EmbedKind::Link => {
            let image = e.image.clone();
            view! {
                <div class="embed" style:border-left-color=e.color.clone().unwrap_or_default()>
                    {(!e.site.is_empty()).then(|| view! { <div class="embed-site">{e.site.clone()}</div> })}
                    {(!e.title.is_empty()).then(|| view! {
                        <a class="embed-title" href=e.url.clone() on:click=open(e.url.clone())>{e.title.clone()}</a>
                    })}
                    {(!e.description.is_empty()).then(|| view! { <div class="embed-text">{e.description.clone()}</div> })}
                    {image.map(|src| {
                        let full = src.clone();
                        view! {
                            <img class="embed-picture" src=src alt="" loading="lazy" referrerpolicy="no-referrer"
                                on:click=move |_| s.modal.set(Some(Modal::Image(full.clone())))/>
                        }
                    })}
                </div>
            }
            .into_any()
        }
    }
}

/// Card under a message that links to one of our channels ("Copy Channel Link"), like Discord's invite cards:
/// Join Voice for a voice channel, Go to Channel otherwise.
#[component]
pub fn ChannelCard(channel: Id) -> impl IntoView {
    let s = store();
    move || {
        let Some(c) = s.channel(channel) else {
            return view! {
                <div class="embed channel-card">
                    <div class="cc-label">{tt("embed.channel_link", &[])}</div>
                    <div class="cc-row">
                        <span class="cc-icon"><Icon name="lock" size=22/></span>
                        <div class="cc-text"><b>{tt("embed.no_access", &[])}</b><span>{tt("embed.no_access_text", &[])}</span></div>
                    </div>
                </div>
            }
            .into_any();
        };
        let icon = super::icons::channel_icon(&c);
        let label = match (c.kind, c.channel_type) {
            (ChannelKind::Voice, _) => tt("embed.kind.voice", &[]),
            (ChannelKind::Thread, _) => tt("embed.kind.thread", &[]),
            (_, laklak_proto::ChannelType::Rules) => tt("embed.kind.rules", &[]),
            (_, laklak_proto::ChannelType::Announcement) => tt("embed.kind.announcement", &[]),
            _ if c.read_only => tt("embed.kind.announcement", &[]),
            _ => tt("embed.kind.text", &[]),
        };
        let icon = if c.kind == ChannelKind::Thread { "thread" } else { icon };
        let voice = c.kind == ChannelKind::Voice;
        let in_call = move || s.call.with(|call| call.channel == Some(channel));
        let sp = c.space_id;
        let space = sp.and_then(|sp| s.space(sp)).map(|sp| sp.name).unwrap_or_default();
        view! {
            <div class="embed channel-card">
                <div class="cc-label">{label}</div>
                <div class="cc-row">
                    <span class="cc-icon"><Icon name=icon size=22/></span>
                    <div class="cc-text">
                        <b class="ellipsis">{c.name.clone()}</b>
                        <span class="ellipsis">{space}</span>
                    </div>
                    {voice.then(|| view! {
                        <div class="cc-people">
                            {move || s.voice_in(channel).into_iter().take(5).map(|v| view! { <Avatar user=v.user_id size=24 space=sp/> }).collect_view()}
                        </div>
                    })}
                    <button class="btn primary small" class:on=move || voice && in_call() on:click=move |_| {
                        if voice && !in_call() {
                            voice::join(channel);
                        }
                        open_channel(channel);
                    }>{move || match c.kind {
                        ChannelKind::Voice if in_call() => tt("embed.joined", &[]),
                        ChannelKind::Voice => tt("embed.join_voice", &[]),
                        ChannelKind::Thread => tt("embed.open_thread", &[]),
                        _ => tt("embed.go_channel", &[]),
                    }}</button>
                </div>
            </div>
        }
        .into_any()
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn animated() {
        assert!(super::is_animated("https://static.klipy.com/ii/a/cat.webp"));
        assert!(super::is_animated("/files/tok/Party.GIF?x=1"));
        assert!(super::is_animated("http://h/files/tok/anim%2Egif"), "uploads: the server encodes the dot");
        assert!(!super::is_animated("https://x.org/photo.webp"));
        assert!(!super::is_animated("https://x.org/a.png"));
        assert!(!super::is_animated("https://x.org/gif"));
    }
}
