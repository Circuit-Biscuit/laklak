//! Profile photos (#31): the editor in Settings › Profile, the row in the profile card and the viewer.

use leptos::prelude::*;
use leptos::task::spawn_local;
use laklak_proto::{Id, MAX_PHOTO_BYTES, MAX_PHOTOS, Photo};

use wasm_bindgen::prelude::*;

use super::Avatar;
use super::embed::StillImage;
use super::icons::Icon;
use crate::i18n::text;
use crate::store::{Menu, MenuItem, Modal, store};
use crate::{api, util};

/// The server has profile photos (reactive).
pub fn photos_on() -> bool {
    store().info.with(|i| i.as_ref().is_some_and(|i| i.photos))
}

/// The most a photo may weigh here: 8 MB, or the server's upload limit if smaller.
pub fn photo_limit(max_upload: u64) -> u64 {
    MAX_PHOTO_BYTES.min(max_upload)
}

/// Refuse a file the server would refuse, with the server's error key and the limit in MB.
pub fn check_file(content_type: &str, size: u64, max_upload: u64) -> Result<(), (&'static str, u64)> {
    let mb = photo_limit(max_upload) / (1024 * 1024);
    if !matches!(content_type, "image/jpeg" | "image/png" | "image/webp" | "image/gif") {
        return Err(("error.photo_type", mb));
    }
    if size > photo_limit(max_upload) {
        return Err(("error.photo_too_large", mb));
    }
    Ok(())
}

/// Move `v[from]` to `to` (counted after taking it out; past the end = last).
pub fn move_item<T>(v: &mut Vec<T>, from: usize, to: usize) {
    if from < v.len() {
        let x = v.remove(from);
        v.insert(to.min(v.len()), x);
    }
}

/// The next (or previous) of `len` photos, wrapping around.
pub fn step(i: usize, len: usize, forward: bool) -> usize {
    if len == 0 {
        0
    } else if forward {
        (i + 1) % len
    } else {
        (i + len - 1) % len
    }
}

/// What Settings › Profile's Save sends as `UpdateMe::photos`: nothing unless the server has photos, your list
/// loaded (`loaded`; else `[]` would remove them all) and you changed it from `saved` (else an old list in a
/// Settings left open would overwrite photos changed since, or bring back one an admin removed).
pub fn save_ids(on: bool, loaded: Option<&[Photo]>, saved: &[Photo]) -> Option<Vec<Id>> {
    loaded.filter(|p| on && *p != saved).map(|p| p.iter().map(|p| p.id).collect())
}

/// Someone's photos; none on any error (callers check `photos_on()`).
pub async fn load(user: Id) -> Vec<Photo> {
    api::get(&format!("/api/users/{user}/photos")).await.unwrap_or_default()
}

/// Settings › Profile: your photos as numbered slots, drag to reorder, × to remove, and "Add photo".
#[component]
pub fn PhotoSlots(photos: RwSignal<Vec<Photo>>, uploading: RwSignal<u32>) -> impl IntoView {
    let max_upload = store().info.with_untracked(|i| i.as_ref().map_or(MAX_PHOTO_BYTES, |i| i.max_upload_bytes));
    let dragging = RwSignal::new(None::<usize>);
    let add = move |e: leptos::ev::Event| {
        let input: web_sys::HtmlInputElement = event_target(&e);
        let Some(list) = input.files() else { return };
        let free = MAX_PHOTOS.saturating_sub(photos.with_untracked(|p| p.len()) + uploading.get_untracked() as usize);
        for f in (0..list.length()).filter_map(|i| list.get(i)).take(free) {
            if let Err((key, mb)) = check_file(&f.type_(), f.size() as u64, max_upload) {
                store().toast(text(key, &[("max", &mb.to_string())]), true);
                continue;
            }
            uploading.update(|n| *n += 1);
            spawn_local(async move {
                match api::upload(&f, &f.name(), None).await {
                    Ok(a) => photos.update(|p| p.push(Photo { id: a.id, url: a.url })),
                    Err(e) => store().error(e),
                }
                uploading.update(|n| *n -= 1);
            });
        }
        // So the same file can be picked again.
        input.set_value("");
    };
    view! {
        <div class="profile-label photos-head">
            {move || text("settings.profile.photos", &[])}
            <span class="muted">{move || text("settings.profile.photos_count", &[("n", &photos.with(|p| p.len()).to_string()), ("max", &MAX_PHOTOS.to_string())])}</span>
        </div>
        <div class="photo-slots">
            {move || photos.get().into_iter().enumerate().map(|(i, p)| {
                let n = (i + 1).to_string();
                let label = n.clone();
                view! {
                    <div class="photo-slot" class:dragging=move || dragging.get() == Some(i) draggable="true"
                        on:dragstart=move |e| {
                            // Firefox drags nothing without data.
                            if let Some(dt) = e.data_transfer() { let _ = dt.set_data("text/plain", ""); }
                            dragging.set(Some(i));
                        }
                        on:dragend=move |_| dragging.set(None)
                        on:dragover=move |e| if dragging.get_untracked().is_some() { e.prevent_default() }
                        on:drop=move |e| {
                            e.prevent_default();
                            if let Some(from) = dragging.get_untracked() { photos.update(|v| move_item(v, from, i)); }
                            dragging.set(None);
                        }>
                        <StillImage src=api::url(&p.url) class="photo-slot-img" on_open=Callback::new(|_| ())/>
                        <button type="button" class="photo-x" aria-label=move || text("settings.profile.remove_photo", &[("n", &label)])
                            on:click=move |_| photos.update(|v| { v.remove(i); })><Icon name="x" size=14/></button>
                        <span class="photo-n">{n}</span>
                    </div>
                }
            }).collect_view()}
            <Show when=move || { photos.with(|p| p.len()) + (uploading.get() as usize) < MAX_PHOTOS }>
                <label class="photo-slot photo-add">
                    <Icon name="image" size=22/>
                    {move || text("settings.profile.add_photo", &[])}
                    <input type="file" class="hidden" accept="image/jpeg,image/png,image/webp,image/gif" multiple=true on:change=add/>
                </label>
            </Show>
        </div>
        <div class="muted small">{move || text("settings.profile.photos_hint", &[("size", &util::file_size(photo_limit(max_upload)))])}</div>
    }
}

#[wasm_bindgen(module = "/glue.js")]
extern "C" {
    #[wasm_bindgen(js_name = copyImage)]
    async fn copy_image(url: &str) -> JsValue;
}

/// The profile card's row of photos; a click opens the viewer there.
#[component]
pub fn PhotoRow(user: Id) -> impl IntoView {
    let s = store();
    let photos = RwSignal::new(Vec::<Photo>::new());
    // ponytail: fetched per open, no live updates
    spawn_local(async move {
        let p = load(user).await;
        photos.try_set(p);
    });
    move || {
        let list = photos.get();
        let count = list.len();
        (count > 0).then(|| view! {
            <div class="profile-section">
                <div class="profile-label photos-head">{move || text("members.photos", &[])}<span class="muted">{count}</span></div>
                <div class="photo-row">
                    {list.iter().enumerate().map(|(i, p)| {
                        let all = list.clone();
                        let alt = text("photos.of", &[("n", &(i + 1).to_string()), ("count", &count.to_string())]);
                        view! {
                            <StillImage src=api::url(&p.url) class="photo-thumb" alt=alt on_open=Callback::new(move |_| {
                                s.popout.set(None);
                                s.modal.set(Some(Modal::Photos { user, photos: all.clone(), index: i }));
                            })/>
                        }
                    }).collect_view()}
                </div>
            </div>
        })
    }
}

/// Someone's photos, big and whole, from photo `index`: arrows, ← →, the strip or a swipe move between them.
#[component]
pub fn PhotoViewer(user: Id, photos: Vec<Photo>, index: usize) -> impl IntoView {
    let s = store();
    let len = photos.len();
    let at = RwSignal::new(index.min(len.saturating_sub(1)));
    let photos = StoredValue::new(photos);
    let current = move || photos.with_value(|p| p.get(at.get()).cloned());
    let go = move |forward: bool| at.update(|i| *i = step(*i, len, forward));
    let of = move || text("photos.of", &[("n", &(at.get() + 1).to_string()), ("count", &len.to_string())]);
    let keys = window_event_listener(leptos::ev::keydown, move |e| {
        if e.ctrl_key() || e.alt_key() || e.meta_key() || e.shift_key() {
            return;
        }
        match e.key().as_str() {
            "ArrowLeft" => go(false),
            "ArrowRight" => go(true),
            _ => {}
        }
    });
    on_cleanup(move || keys.remove());
    let touch = StoredValue::new(None::<(i32, i32, laklak_proto::Millis)>);
    let open_menu = move |e: leptos::ev::MouseEvent| {
        use wasm_bindgen::JsCast;
        e.stop_propagation();
        let Some(p) = photos.with_value(|p| p.get(at.get_untracked()).cloned()) else { return };
        let Some(el) = e.current_target().and_then(|t| t.dyn_into::<web_sys::Element>().ok()) else { return };
        let r = el.get_bounding_client_rect();
        let url = api::url(&p.url);
        let copy_url = url.clone();
        let mut items = vec![
            Some(MenuItem::new(text("photos.save", &[]), move || util::save_url(&url))),
            Some(MenuItem::new(text("photos.copy", &[]), move || {
                let url = copy_url.clone();
                spawn_local(async move {
                    if copy_image(&url).await.as_bool() == Some(true) {
                        store().toast(text("photos.copied", &[]), false);
                    } else {
                        store().toast(text("photos.copy_failed", &[]), true);
                    }
                });
            })),
        ];
        let moderation = s.info.with_untracked(|i| i.as_ref().is_some_and(|i| i.moderation));
        if user != s.me_id() && moderation {
            let photo = p.id;
            items.push(None);
            items.push(Some(MenuItem::new(text("photos.report", &[]), move || store().modal.set(Some(Modal::ReportPhoto { user, photo }))).danger()));
        }
        s.menu.set(Some(Menu { x: r.left() as i32, y: r.bottom() as i32 + 4, items, head: None }));
    };
    view! {
        <div class="photo-viewer"
            on:touchstart=move |e| touch.set_value(e.touches().get(0).map(|t| (t.client_x(), t.client_y(), util::now())))
            on:touchend=move |e| {
                let (Some((x0, y0, t0)), Some(t)) = (touch.get_value(), e.changed_touches().get(0)) else { return };
                touch.set_value(None);
                let dx = t.client_x() - x0;
                if len > 1 && util::is_swipe(dx, t.client_y() - y0, util::now() - t0) {
                    // Finger moving left = the next photo.
                    go(dx < 0);
                }
            }>
            <div class="pv-who">
                <Avatar user=user size=32/>
                <div><b>{move || s.user(user).map(|u| u.display_name).unwrap_or_default()}</b><div class="pv-of">{of}</div></div>
            </div>
            <div class="pv-tools">
                <button aria-label=move || text("photos.more", &[]) on:click=open_menu><Icon name="more" size=18/></button>
                <button aria-label=move || text("photos.close", &[]) on:click=move |_| s.modal.set(None)><Icon name="x" size=18/></button>
            </div>
            {move || current().map(|p| view! { <img class="pv-photo" src=api::url(&p.url) alt=of()/> })}
            {(len > 1).then(|| view! {
                <button class="pv-prev" aria-label=move || text("photos.prev", &[]) on:click=move |_| go(false)><Icon name="chevron-left" size=20/></button>
                <button class="pv-next" aria-label=move || text("photos.next", &[]) on:click=move |_| go(true)><Icon name="chevron-right" size=20/></button>
                <div class="pv-strip">
                    {photos.with_value(|ps| ps.iter().enumerate().map(|(i, p)| {
                        let alt = text("photos.of", &[("n", &(i + 1).to_string()), ("count", &len.to_string())]);
                        view! {
                            <span class:sel=move || at.get() == i>
                                <StillImage src=api::url(&p.url) class="pv-thumb" alt=alt on_open=Callback::new(move |_| at.set(i))/>
                            </span>
                        }
                    }).collect_view())}
                </div>
            })}
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn photo_helpers() {
        let mut v = vec![1, 2, 3, 4];
        move_item(&mut v, 1, 3);
        assert_eq!(v, [1, 3, 4, 2]);
        move_item(&mut v, 3, 0);
        assert_eq!(v, [2, 1, 3, 4]);
        move_item(&mut v, 2, 9);
        assert_eq!(v, [2, 1, 4, 3], "past the end = last");
        assert_eq!((step(0, 4, false), step(3, 4, true), step(0, 1, true), step(0, 0, true)), (3, 0, 0, 0));
        const MB: u64 = 1024 * 1024;
        assert_eq!(check_file("image/png", 3 * MB, 100 * MB), Ok(()));
        assert_eq!(check_file("image/bmp", MB, 100 * MB), Err(("error.photo_type", 8)));
        assert_eq!(check_file("image/jpeg", 8 * MB + 1, 100 * MB), Err(("error.photo_too_large", 8)));
        assert_eq!(check_file("image/gif", 6 * MB, 5 * MB), Err(("error.photo_too_large", 5)), "the server's smaller limit wins");
    }

    #[test]
    fn photos_sent_only_once_loaded() {
        let p = vec![Photo { id: 7, url: "/files/t/a.png".into() }];
        assert_eq!(save_ids(true, Some(&p), &[]), Some(vec![7]));
        assert_eq!(save_ids(true, Some(&[]), &p), Some(vec![]), "all removed");
        assert_eq!(save_ids(true, Some(&p), &p), None, "unchanged: a stale list never overwrites newer photos");
        assert_eq!(save_ids(true, None, &[]), None, "the list never loaded: saving [] would wipe them");
        assert_eq!(save_ids(false, Some(&p), &[]), None, "a server without photos");
    }
}
