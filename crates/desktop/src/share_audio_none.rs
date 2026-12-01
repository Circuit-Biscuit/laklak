//! Native screen-share sound is Windows only (share_audio.rs); elsewhere the page keeps the browser's own.

use tauri::AppHandle;
use tauri::ipc::{Channel, InvokeResponseBody};

#[derive(Default)]
pub struct ShareAudio;

#[tauri::command]
pub async fn share_audio_start(
    _app: AppHandle,
    _hwnd: Option<i64>,
    _title: Option<String>,
    _on_data: Channel<InvokeResponseBody>,
) -> Result<(), String> {
    Err("not supported here".into())
}

#[tauri::command]
pub async fn share_audio_stop(_app: AppHandle) {}

#[tauri::command]
pub async fn hide_share_bar() {}
