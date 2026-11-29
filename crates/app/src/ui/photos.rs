//! Profile photos (#31): the editor in Settings › Profile, the row in the profile card and the viewer.

use leptos::prelude::*;
use leptos::task::spawn_local;
use laklak_proto::{Id, MAX_PHOTO_BYTES, MAX_PHOTOS, Photo};

use super::embed::StillImage;
use super::icons::Icon;
use crate::i18n::text;
use crate::store::store;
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
            <Show when=move || photos.with(|p| p.len()) + (uploading.get() as usize) < MAX_PHOTOS>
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
}
