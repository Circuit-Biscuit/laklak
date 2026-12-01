//! Screen-share sound on Windows, captured natively (WebView2's own share sound often fails or carries the call).
//!
//! WASAPI process loopback (Windows 10 2004+): sharing a window captures only that program's sound (and its child
//! processes'); sharing a screen captures everything but Laklak itself, so the call never echoes back into the
//! stream. 48 kHz stereo 16-bit PCM goes to the page over a channel in ~10 ms chunks; the page turns it into the
//! share's sound track. Any failure here only means the share goes out without sound (the page falls back).
//!
//! Also hides WebView2's own "sharing your screen" bar (`hide_share_bar`).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};

use tauri::ipc::{Channel, InvokeResponseBody};
use tauri::{AppHandle, Manager};
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, TRUE, WAIT_OBJECT_0};
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::System::Com::{BLOB, COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
use windows::Win32::System::Variant::VT_BLOB;
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, FindWindowW, GetWindowThreadProcessId, IsWindowVisible, SW_HIDE, ShowWindow,
};
use windows::core::{BOOL, HSTRING, Interface, PCWSTR, Ref, implement, w};

const RATE: u32 = 48_000;
const CHANNELS: u16 = 2;

/// The running capture's stop flag.
#[derive(Default)]
pub struct ShareAudio(Mutex<Option<Arc<AtomicBool>>>);

/// Start capturing for a share: `hwnd` is the shared window's handle (from the share's track) or, failing that,
/// `title` its title; neither means a whole screen. Replaces a running capture. Errors are for the page's log.
#[tauri::command]
pub async fn share_audio_start(
    app: AppHandle,
    hwnd: Option<i64>,
    title: Option<String>,
    on_data: Channel<InvokeResponseBody>,
) -> Result<(), String> {
    share_audio_stop(app.clone()).await;
    // A window: its program's sound. A whole screen: everything but Laklak's own.
    let (pid, include) = match (hwnd, title) {
        (Some(h), _) => (pid_of(HWND(h as isize as _))?, true),
        (None, Some(t)) if !t.is_empty() => {
            let h = unsafe { FindWindowW(PCWSTR::null(), &HSTRING::from(t)) }
                .map_err(|e| format!("window not found: {e}"))?;
            (pid_of(h)?, true)
        }
        _ => (laklak_sound_pid(), false),
    };
    let stop = Arc::new(AtomicBool::new(false));
    let (ready_tx, ready_rx) = mpsc::channel();
    let flag = stop.clone();
    std::thread::spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        // Report the start (ok or not) once; afterwards the loop runs until stopped or the source goes away.
        let r = capture(pid, include, &flag, |b| on_data.send(InvokeResponseBody::Raw(b)).is_ok(), &ready_tx);
        if let Err(e) = r {
            let _ = ready_tx.send(Err(e));
        }
        unsafe { CoUninitialize() };
    });
    match ready_rx.recv() {
        Ok(Ok(())) => {
            if let Ok(mut s) = app.state::<ShareAudio>().0.lock() {
                *s = Some(stop);
            }
            Ok(())
        }
        Ok(Err(e)) => Err(e),
        Err(_) => Err("capture thread ended".into()),
    }
}

#[tauri::command]
pub async fn share_audio_stop(app: AppHandle) {
    if let Ok(mut s) = app.state::<ShareAudio>().0.lock()
        && let Some(stop) = s.take()
    {
        stop.store(true, Ordering::Relaxed);
    }
}

/// WebView2 puts up its own "… is sharing your screen" bar, a window of its browser process (which Laklak starts),
/// with a Stop button beside the call's own. Hide it: for 3 s after a share starts, any visible top-level window of a
/// process Laklak started is that bar (Laklak's own windows belong to Laklak itself).
#[tauri::command]
pub async fn hide_share_bar() {
    std::thread::spawn(|| {
        for _ in 0..30 {
            let kids: Vec<u32> = children(std::process::id()).into_iter().map(|c| c.0).collect();
            unsafe {
                let _ = EnumWindows(Some(hide_if_child), LPARAM(&kids as *const Vec<u32> as isize));
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    });
}

unsafe extern "system" fn hide_if_child(h: HWND, kids: LPARAM) -> BOOL {
    let kids = unsafe { &*(kids.0 as *const Vec<u32>) };
    let mut pid = 0u32;
    unsafe {
        if IsWindowVisible(h).as_bool() && GetWindowThreadProcessId(h, Some(&mut pid)) != 0 && kids.contains(&pid) {
            let _ = ShowWindow(h, SW_HIDE);
        }
    }
    TRUE
}

/// What a whole-screen share leaves out. Windows' process loopback "tree" is a process and its direct children only,
/// and Laklak's sound (the call's voices, its sounds) plays in WebView2's audio process: a child of WebView2's browser
/// process, which is Laklak's child. So leave out the browser process (failing that, Laklak itself), or everyone
/// watching a whole-screen share hears the call again, themselves included.
fn laklak_sound_pid() -> u32 {
    let own = std::process::id();
    children(own).into_iter().find(|(_, name)| name.eq_ignore_ascii_case("msedgewebview2.exe")).map_or(own, |c| c.0)
}

/// A process's children: (pid, exe name).
fn children(parent: u32) -> Vec<(u32, String)> {
    let mut out = vec![];
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return out };
        let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut ok = Process32FirstW(snap, &mut e).is_ok();
        while ok {
            if e.th32ParentProcessID == parent {
                let len = e.szExeFile.iter().position(|&c| c == 0).unwrap_or(e.szExeFile.len());
                out.push((e.th32ProcessID, String::from_utf16_lossy(&e.szExeFile[..len])));
            }
            ok = Process32NextW(snap, &mut e).is_ok();
        }
        let _ = CloseHandle(snap);
    }
    out
}

fn pid_of(h: HWND) -> Result<u32, String> {
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
    if pid == 0 { Err("no process for the shared window".into()) } else { Ok(pid) }
}

/// Signals that the asynchronous activation finished (`implement` makes it agile, as the call requires).
#[implement(IActivateAudioInterfaceCompletionHandler)]
struct Activated(mpsc::SyncSender<()>);

impl IActivateAudioInterfaceCompletionHandler_Impl for Activated_Impl {
    fn ActivateCompleted(&self, _: Ref<IActivateAudioInterfaceAsyncOperation>) -> windows::core::Result<()> {
        let _ = self.0.send(());
        Ok(())
    }
}

/// Runs until `stop`, handing ~10 ms chunks to `out` (false: nobody listens any more). The sound of `pid` and its
/// direct children (`include`), or of everything else.
fn capture(
    pid: u32,
    include: bool,
    stop: &AtomicBool,
    mut out: impl FnMut(Vec<u8>) -> bool,
    ready: &mpsc::Sender<Result<(), String>>,
) -> Result<(), String> {
    let e = |what: &str| {
        let what = what.to_string();
        move |err: windows::core::Error| format!("{what}: {err}")
    };
    let mode = if include {
        PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE
    } else {
        PROCESS_LOOPBACK_MODE_EXCLUDE_TARGET_PROCESS_TREE
    };
    let mut params = AUDIOCLIENT_ACTIVATION_PARAMS {
        ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
        Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 {
            ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS {
                TargetProcessId: pid,
                ProcessLoopbackMode: mode,
            },
        },
    };
    // Never dropped: PROPVARIANT's Drop would free the blob, which points at `params` on the stack.
    let mut prop = std::mem::ManuallyDrop::new(PROPVARIANT::default());
    unsafe {
        let v = &mut *prop.Anonymous.Anonymous;
        v.vt = VT_BLOB;
        v.Anonymous.blob = BLOB {
            cbSize: size_of::<AUDIOCLIENT_ACTIVATION_PARAMS>() as u32,
            pBlobData: &mut params as *mut _ as *mut u8,
        };
    }
    let (done_tx, done_rx) = mpsc::sync_channel(1);
    let handler: IActivateAudioInterfaceCompletionHandler = Activated(done_tx).into();
    let client: IAudioClient = unsafe {
        let op = ActivateAudioInterfaceAsync(w!("VAD\\Process_Loopback"), &IAudioClient::IID, Some(&*prop), &handler)
            .map_err(e("activate"))?;
        done_rx.recv_timeout(std::time::Duration::from_secs(5)).map_err(|_| "activation timed out".to_string())?;
        let mut hr = windows::core::HRESULT(0);
        let mut unk = None;
        op.GetActivateResult(&mut hr, &mut unk).map_err(e("activate result"))?;
        hr.ok().map_err(e("activate (needs Windows 10 2004 or newer)"))?;
        unk.ok_or("no audio client")?.cast().map_err(e("audio client"))?
    };
    let block = CHANNELS * 2;
    let format = WAVEFORMATEX {
        wFormatTag: WAVE_FORMAT_PCM as u16,
        nChannels: CHANNELS,
        nSamplesPerSec: RATE,
        nAvgBytesPerSec: RATE * block as u32,
        nBlockAlign: block,
        wBitsPerSample: 16,
        cbSize: 0,
    };
    let event = unsafe { CreateEventW(None, false, false, None) }.map_err(e("event"))?;
    let reader: IAudioCaptureClient = unsafe {
        client
            .Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                AUDCLNT_STREAMFLAGS_LOOPBACK | AUDCLNT_STREAMFLAGS_EVENTCALLBACK | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM,
                200_000, // 20 ms, in 100 ns units
                0,
                &format,
                None,
            )
            .map_err(e("initialize"))?;
        client.SetEventHandle(event).map_err(e("event handle"))?;
        let r = client.GetService().map_err(e("capture client"))?;
        client.Start().map_err(e("start"))?;
        r
    };
    let _ = ready.send(Ok(()));
    // ~10 ms per message: 480 frames.
    let chunk = (RATE / 100) as usize * block as usize;
    let mut buf: Vec<u8> = Vec::with_capacity(chunk * 2);
    // Frames captured so far against the clock: process loopback sends no packets while the program is quiet, so
    // those gaps are filled with silence and the stream keeps time.
    let start = std::time::Instant::now();
    let mut frames_total = 0u64;
    while !stop.load(Ordering::Relaxed) {
        if unsafe { WaitForSingleObject(event, 20) } != WAIT_OBJECT_0 {
            let due = start.elapsed().as_micros() as u64 * RATE as u64 / 1_000_000;
            // More than 40 ms behind: pad up to now.
            if due > frames_total + RATE as u64 / 25 {
                buf.resize(buf.len() + (due - frames_total) as usize * block as usize, 0);
                frames_total = due;
            }
        }
        loop {
            let n = unsafe { reader.GetNextPacketSize() }.map_err(e("packet"))?;
            if n == 0 {
                break;
            }
            let mut data = std::ptr::null_mut();
            let mut frames = 0u32;
            let mut flags = 0u32;
            unsafe { reader.GetBuffer(&mut data, &mut frames, &mut flags, None, None) }.map_err(e("buffer"))?;
            let bytes = frames as usize * block as usize;
            frames_total += frames as u64;
            if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || data.is_null() {
                buf.resize(buf.len() + bytes, 0);
            } else {
                buf.extend_from_slice(unsafe { std::slice::from_raw_parts(data, bytes) });
            }
            unsafe { reader.ReleaseBuffer(frames) }.map_err(e("release"))?;
        }
        while buf.len() >= chunk {
            let rest = buf.split_off(chunk);
            if !out(std::mem::replace(&mut buf, rest)) {
                // The page went away.
                stop.store(true, Ordering::Relaxed);
                break;
            }
        }
    }
    unsafe {
        let _ = client.Stop();
        let _ = CloseHandle(event);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Needs a Windows 10 2004+ audio device: `cargo test -p laklak-desktop -- --ignored share_audio`.
    #[test]
    #[ignore]
    fn share_audio_captures_whole_screen() {
        let stop = Arc::new(AtomicBool::new(false));
        let (ready_tx, ready_rx) = mpsc::channel();
        let (flag, got) = (stop.clone(), Arc::new(Mutex::new(Vec::new())));
        let sink = got.clone();
        let t = std::thread::spawn(move || {
            unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            }
            let r = capture(
                std::process::id(),
                false,
                &flag,
                |b| {
                    sink.lock().unwrap().push((b.len(), b.iter().any(|&x| x != 0)));
                    true
                },
                &ready_tx,
            );
            unsafe { CoUninitialize() };
            r
        });
        assert_eq!(ready_rx.recv().unwrap(), Ok(()));
        std::thread::sleep(std::time::Duration::from_secs(1));
        stop.store(true, Ordering::Relaxed);
        t.join().unwrap().unwrap();
        let sizes = got.lock().unwrap();
        assert!(sizes.iter().all(|&(n, _)| n == 1920), "10 ms chunks");
        // Play something meanwhile to see sound arrive.
        eprintln!("{} of {} chunks had sound", sizes.iter().filter(|c| c.1).count(), sizes.len());
        // A second of audio (or silence keeping time), give or take the 40 ms padding slack.
        assert!((90..=101).contains(&sizes.len()), "{} chunks", sizes.len());
    }

    /// Two seconds of sound (see `capture`), left channel.
    fn record(pid: u32, include: bool) -> Vec<f32> {
        let stop = Arc::new(AtomicBool::new(false));
        let (ready_tx, ready_rx) = mpsc::channel();
        let (flag, got) = (stop.clone(), Arc::new(Mutex::new(Vec::new())));
        let sink = got.clone();
        let t = std::thread::spawn(move || {
            unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            }
            let r = capture(
                pid,
                include,
                &flag,
                |b| {
                    let mut g = sink.lock().unwrap();
                    g.extend(b.chunks_exact(4).map(|f| f32::from(i16::from_le_bytes([f[0], f[1]])) / 32768.0));
                    true
                },
                &ready_tx,
            );
            unsafe { CoUninitialize() };
            r
        });
        assert_eq!(ready_rx.recv().unwrap(), Ok(()));
        std::thread::sleep(std::time::Duration::from_secs(2));
        stop.store(true, Ordering::Relaxed);
        t.join().unwrap().unwrap();
        std::mem::take(&mut *got.lock().unwrap())
    }

    /// Strength of one frequency in 48 kHz samples (Goertzel), as an amplitude.
    fn tone_level(x: &[f32], hz: f32) -> f32 {
        let w = 2.0 * std::f32::consts::PI * hz / 48_000.0;
        let (mut s1, mut s2) = (0.0f32, 0.0f32);
        for &v in x {
            let s = v + 2.0 * w.cos() * s1 - s2;
            s2 = s1;
            s1 = s;
        }
        (s1 * s1 + s2 * s2 - 2.0 * w.cos() * s1 * s2).sqrt() * 2.0 / x.len().max(1) as f32
    }

    /// A quiet 1234 Hz tone, 3 s, as a WAV file.
    fn tone_wav() -> std::path::PathBuf {
        let n = 48_000 * 3;
        let mut b = Vec::with_capacity(44 + n * 2);
        for (k, v) in [(b"RIFF", 36 + n as u32 * 2), (b"WAVE", 0), (b"fmt ", 16)] {
            b.extend_from_slice(k);
            if k != b"WAVE" {
                b.extend_from_slice(&v.to_le_bytes());
            }
        }
        for v in [1u16, 1] {
            b.extend_from_slice(&v.to_le_bytes());
        }
        b.extend_from_slice(&48_000u32.to_le_bytes());
        b.extend_from_slice(&96_000u32.to_le_bytes());
        b.extend_from_slice(&2u16.to_le_bytes());
        b.extend_from_slice(&16u16.to_le_bytes());
        b.extend_from_slice(b"data");
        b.extend_from_slice(&(n as u32 * 2).to_le_bytes());
        for i in 0..n {
            let v = (0.05 * (2.0 * std::f32::consts::PI * 1234.0 * i as f32 / 48_000.0).sin() * 32767.0) as i16;
            b.extend_from_slice(&v.to_le_bytes());
        }
        let p = std::env::temp_dir().join("laklak-share-audio-tone.wav");
        std::fs::write(&p, b).unwrap();
        p
    }

    /// Plays a quiet tone from outside our process tree (must be heard), then from a grandchild, the way WebView2's
    /// audio process sits under its browser process, leaving out that middle process (must be silent).
    /// `cargo test -p laklak-desktop -- --ignored share_audio_leaves_out --nocapture` (plays a quiet beep)
    #[test]
    #[ignore]
    fn share_audio_leaves_out_laklak() {
        let wav = tone_wav();
        let play = format!("(New-Object Media.SoundPlayer '{}').PlaySync()", wav.display());
        // Started by WMI: not in our process tree.
        let outside = format!("powershell -NoProfile -Command \"{play}\"").replace('\'', "''");
        std::process::Command::new("powershell")
            .args([
                "-NoProfile",
                "-Command",
                &format!(
                    "Invoke-CimMethod -ClassName Win32_Process -MethodName Create \
                     -Arguments @{{CommandLine='{outside}'}} | Out-Null"
                ),
            ])
            .status()
            .unwrap();
        std::thread::sleep(std::time::Duration::from_millis(900));
        let other = tone_level(&record(std::process::id(), false), 1234.0);
        std::thread::sleep(std::time::Duration::from_secs(1));
        let mut middle = std::process::Command::new("cmd");
        let mut middle = middle.args(["/c", "powershell", "-NoProfile", "-Command", &play]).spawn().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(900));
        let own = tone_level(&record(middle.id(), false), 1234.0);
        let _ = middle.wait();
        eprintln!("tone from another process: {other:.4}, from a grandchild: {own:.4}");
        assert!(other > 0.01, "the tone from outside should be captured");
        assert!(own < other / 10.0, "the grandchild's sound should be left out");
    }
}
