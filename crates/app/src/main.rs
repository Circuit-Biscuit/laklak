//! Laklak app: the whole UI, in Rust, compiled to WebAssembly. Runs in the desktop shell or a browser.

mod api;
mod changelog;
mod desktop;
mod gateway;
#[allow(deprecated)] // load_locales! is the documented way without a build script
mod i18n;
mod markdown;
mod overlay;
mod presets;
mod search;
mod soundboard;
mod sound;
mod store;
mod ui;
mod util;
mod voice;

fn main() {
    console_error_panic_hook::set_once();
    // The in-game overlay window loads this same bundle (see `ui::overlay`).
    if desktop::is_overlay() {
        leptos::mount::mount_to_body(ui::overlay::OverlayApp);
    } else {
        leptos::mount::mount_to_body(ui::App);
    }
}
