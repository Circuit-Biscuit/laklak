//! Laklak app: the whole UI, in Rust, compiled to WebAssembly. Runs in the desktop shell or a browser.

mod api;
mod changelog;
mod desktop;
mod gateway;
#[allow(deprecated)] // load_locales! is the documented way without a build script
mod i18n;
mod markdown;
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
    leptos::mount::mount_to_body(ui::App);
}
