//! Native WinRT SMTC media watcher, album thumbnail reader, and window focus helper.

use crate::math::app_accent_fallback;
use crate::state::{MediaCmd, MediaSessionInfo, MediaState, WorkerEvent};
use std::collections::HashSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender};
use std::time::{Duration, Instant};
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession, GlobalSystemMediaTransportControlsSessionManager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus,
};
use windows::Storage::Streams::DataReader;
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM};
use windows::core::BOOL;
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetWindowTextLengthW, GetWindowThreadProcessId, IsIconic, IsWindowVisible,
    SW_RESTORE, SetForegroundWindow, ShowWindow,
};

fn clean_app_name(app_id: &str) -> String {
    let trimmed = app_id.trim();
    if trimmed.is_empty() {
        return "Media".into();
    }
    let mut s = trimmed.split('!').next().unwrap_or(trimmed);
    if s.len() > 4 && s[s.len() - 4..].eq_ignore_ascii_case(".exe") {
        s = &s[..s.len() - 4];
    }
    if let Some((_, tail)) = s.rsplit_once('.')
        && !tail.is_empty()
    {
        s = tail;
    }
    if let Some((head, tail)) = s.split_once('_')
        && (10..=15).contains(&tail.len())
    {
        s = head;
    }
    let low = s.to_ascii_lowercase();
    if low == "msedge" {
        return "Edge".into();
    }
    if low == "chrome" {
        return "Chrome".into();
    }
    if low == "brave" {
        return "Brave".into();
    }
    if low == "firefox" {
        return "Firefox".into();
    }
    if low.contains("spotify") {
        return "Spotify".into();
    }
    if low.contains("applemusic") {
        return "Apple Music".into();
    }
    if low == "music" || low == "zunemusic" {
        return "Media Player".into();
    }
    if low == "zunevideo" {
        return "Movies & TV".into();
    }
    if low == "telegramdesktop" {
        return "Telegram".into();
    }
    if low == "vlc" {
        return "VLC".into();
    }
    s.to_string()
}

fn status_name(st: GlobalSystemMediaTransportControlsSessionPlaybackStatus) -> &'static str {
    match st {
        GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing => "Playing",
        GlobalSystemMediaTransportControlsSessionPlaybackStatus::Paused => "Paused",
        GlobalSystemMediaTransportControlsSessionPlaybackStatus::Stopped => "Stopped",
        GlobalSystemMediaTransportControlsSessionPlaybackStatus::Changing => "Changing",
        GlobalSystemMediaTransportControlsSessionPlaybackStatus::Opened => "Opened",
        _ => "Closed",
    }
}

fn pick_best_session(
    mgr: &GlobalSystemMediaTransportControlsSessionManager,
    preferred_app_id: &mut String,
) -> Option<(
    GlobalSystemMediaTransportControlsSession,
    Vec<GlobalSystemMediaTransportControlsSession>,
)> {
    let mut list = Vec::new();
    if let Ok(sessions) = mgr.GetSessions() {
        for s in sessions {
            list.push(s);
        }
    }
    if !preferred_app_id.is_empty() {
        for s in &list {
            if let Ok(id) = s.SourceAppUserModelId()
                && id.to_string_lossy().eq_ignore_ascii_case(preferred_app_id)
            {
                return Some((s.clone(), list));
            }
        }
        preferred_app_id.clear();
    }

    if let Ok(cur) = mgr.GetCurrentSession()
        && let Ok(pb) = cur.GetPlaybackInfo()
        && pb.PlaybackStatus().ok()
            == Some(GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing)
    {
        return Some((cur, list));
    }

    for s in &list {
        if let Ok(pb) = s.GetPlaybackInfo()
            && pb.PlaybackStatus().ok()
                == Some(GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing)
        {
            return Some((s.clone(), list));
        }
    }

    if let Ok(cur) = mgr.GetCurrentSession()
        && let Ok(pb) = cur.GetPlaybackInfo()
        && pb.PlaybackStatus().ok()
            != Some(GlobalSystemMediaTransportControlsSessionPlaybackStatus::Closed)
    {
        return Some((cur, list));
    }

    for s in &list {
        if let Ok(pb) = s.GetPlaybackInfo()
            && pb.PlaybackStatus().ok()
                != Some(GlobalSystemMediaTransportControlsSessionPlaybackStatus::Closed)
        {
            return Some((s.clone(), list));
        }
    }
    None
}

fn read_thumb_bytes(
    props: &windows::Media::Control::GlobalSystemMediaTransportControlsSessionMediaProperties,
) -> Option<Vec<u8>> {
    let thumb_ref = props.Thumbnail().ok()?;
    let stream = thumb_ref.OpenReadAsync().ok()?.join().ok()?;
    let sz = stream.Size().ok()?.min(4 * 1024 * 1024) as u32;
    if sz == 0 {
        return None;
    }
    let input = stream.GetInputStreamAt(0).ok()?;
    let reader = DataReader::CreateDataReader(&input).ok()?;
    let loaded = reader.LoadAsync(sz).ok()?.join().ok()?;
    if loaded == 0 {
        return None;
    }
    let mut buf = vec![0u8; loaded as usize];
    reader.ReadBytes(&mut buf).ok()?;
    Some(buf)
}

fn snapshot_media(
    mgr: &GlobalSystemMediaTransportControlsSessionManager,
    preferred_app_id: &mut String,
    last_thumb_key: &mut String,
    last_thumb_bytes: &mut Option<Vec<u8>>,
) -> MediaState {
    let Some((session, all)) = pick_best_session(mgr, preferred_app_id) else {
        *last_thumb_key = String::new();
        *last_thumb_bytes = None;
        return MediaState::default();
    };

    let props = session
        .TryGetMediaPropertiesAsync()
        .ok()
        .and_then(|op| op.join().ok());
    let pb = session.GetPlaybackInfo().ok();
    let tl = session.GetTimelineProperties().ok();

    let title = props
        .as_ref()
        .and_then(|p| p.Title().ok())
        .map(|h| h.to_string_lossy())
        .unwrap_or_default();
    let artist = props
        .as_ref()
        .and_then(|p| p.Artist().ok())
        .map(|h| h.to_string_lossy())
        .unwrap_or_default();
    let album = props
        .as_ref()
        .and_then(|p| p.AlbumTitle().ok())
        .map(|h| h.to_string_lossy())
        .unwrap_or_default();
    let app_raw = session
        .SourceAppUserModelId()
        .map(|h| h.to_string_lossy())
        .unwrap_or_default();
    let app = clean_app_name(&app_raw);
    let status = pb
        .as_ref()
        .and_then(|p| p.PlaybackStatus().ok())
        .map(status_name)
        .unwrap_or("Closed");

    if status == "Closed" || (status == "Stopped" && title.trim().is_empty()) {
        *last_thumb_key = String::new();
        *last_thumb_bytes = None;
        return MediaState::default();
    }

    let (_start_sec, end_sec, pos_sec) = if let Some(ref t) = tl {
        let s = t.StartTime().map(|d| d.duration as f64 / 10_000_000.0).unwrap_or(0.0);
        let e = t.EndTime().map(|d| d.duration as f64 / 10_000_000.0).unwrap_or(0.0);
        let p = t.Position().map(|d| d.duration as f64 / 10_000_000.0).unwrap_or(0.0);
        (s, e, p)
    } else {
        (0.0, 0.0, 0.0)
    };

    let (mut can_next, mut can_prev, mut can_seek) = (false, false, false);
    if let Some(ref p) = pb
        && let Ok(c) = p.Controls()
    {
        can_next = c.IsNextEnabled().unwrap_or(false);
        can_prev = c.IsPreviousEnabled().unwrap_or(false);
        can_seek = c.IsPlaybackPositionEnabled().unwrap_or(false);
    }

    let thumb_key = format!("{app_raw}|{title}|{artist}|{album}");
    if thumb_key != *last_thumb_key {
        *last_thumb_key = thumb_key.clone();
        *last_thumb_bytes = props.as_ref().and_then(read_thumb_bytes);
    }

    let mut sessions = Vec::with_capacity(all.len());
    for s in all {
        let sid = s
            .SourceAppUserModelId()
            .map(|h| h.to_string_lossy())
            .unwrap_or_default();
        let sapp = clean_app_name(&sid);
        sessions.push(MediaSessionInfo {
            app: sapp,
            app_id: sid,
        });
    }

    let fallback = app_accent_fallback(&app);
    MediaState {
        active: true,
        app,
        app_id: app_raw,
        title,
        artist,
        status: status.into(),
        end_sec,
        pos_sec,
        updated_at: Instant::now(),
        can_next,
        can_prev,
        can_seek,
        thumb_key,
        thumb_bytes: last_thumb_bytes.clone(),
        accent: fallback,
        sessions,
    }
}

pub fn spawn_media_worker(
    running: Arc<AtomicBool>,
    cmd_rx: Receiver<MediaCmd>,
    tx: Sender<WorkerEvent>,
    on_wake: impl Fn() + Send + Sync + 'static,
) {
    std::thread::Builder::new()
        .name("winisland-media".into())
        .spawn(move || {
            unsafe {
                let _ = RoInitialize(RO_INIT_MULTITHREADED);
            }
            let mut mgr: Option<GlobalSystemMediaTransportControlsSessionManager> =
                GlobalSystemMediaTransportControlsSessionManager::RequestAsync()
                    .ok()
                    .and_then(|op| op.join().ok());
            let mut preferred_app_id = String::new();
            let mut last_thumb_key = String::new();
            let mut last_thumb_bytes: Option<Vec<u8>> = None;
            let mut last_sig = String::new();
            let mut last_poll = Instant::now() - Duration::from_secs(5);

            while running.load(Ordering::Relaxed) {
                let mut acted = false;
                while let Ok(cmd) = cmd_rx.try_recv() {
                    if mgr.is_none() {
                        mgr = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()
                            .ok()
                            .and_then(|op| op.join().ok());
                    }
                    match cmd {
                        MediaCmd::SelectSession(id) => {
                            preferred_app_id = id;
                            acted = true;
                        }
                        other => {
                            if let Some(ref m) = mgr
                                && let Some((sess, _)) = pick_best_session(m, &mut preferred_app_id)
                            {
                                match other {
                                    MediaCmd::Toggle => {
                                        if let Ok(op) = sess.TryTogglePlayPauseAsync() {
                                            let _ = op.join();
                                        }
                                    }
                                    MediaCmd::Next => {
                                        if let Ok(op) = sess.TrySkipNextAsync() {
                                            let _ = op.join();
                                        }
                                    }
                                    MediaCmd::Prev => {
                                        if let Ok(op) = sess.TrySkipPreviousAsync() {
                                            let _ = op.join();
                                        }
                                    }
                                    MediaCmd::Seek(sec) => {
                                        let ticks = (sec.max(0.0) * 10_000_000.0) as i64;
                                        if let Ok(op) = sess.TryChangePlaybackPositionAsync(ticks) {
                                            let _ = op.join();
                                        }
                                    }
                                    MediaCmd::SelectSession(_) => {}
                                }
                                acted = true;
                            }
                        }
                    }
                }

                let now = Instant::now();
                if acted || now.duration_since(last_poll) >= Duration::from_millis(320) {
                    last_poll = now;
                    if mgr.is_none() {
                        mgr = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()
                            .ok()
                            .and_then(|op| op.join().ok());
                    }
                    if let Some(ref m) = mgr {
                        let snap = snapshot_media(
                            m,
                            &mut preferred_app_id,
                            &mut last_thumb_key,
                            &mut last_thumb_bytes,
                        );
                        let sig = format!(
                            "{}|{}|{}|{}|{}|{}|{}|{}",
                            snap.active,
                            snap.app_id,
                            snap.title,
                            snap.artist,
                            snap.status,
                            snap.pos_sec.round() as i64,
                            snap.sessions.len(),
                            snap.thumb_key
                        );
                        if acted || sig != last_sig {
                            last_sig = sig;
                            let _ = tx.send(WorkerEvent::MediaUpdated(snap));
                            on_wake();
                        }
                    }
                }

                std::thread::sleep(Duration::from_millis(40));
            }
            unsafe {
                RoUninitialize();
            }
        })
        .ok();
}

pub fn focus_media_app_window(app_name: &str, app_id: &str) -> bool {
    let low_app = app_name.to_ascii_lowercase();
    let low_id = app_id.to_ascii_lowercase();
    let mut keywords: Vec<&str> = Vec::new();
    if !low_app.is_empty() {
        keywords.push(&low_app);
    }
    if low_id.contains("chrome") || low_app == "chrome" {
        keywords.push("chrome");
    } else if low_id.contains("edge") || low_app == "edge" {
        keywords.push("msedge");
    } else if low_id.contains("telegram") || low_app == "telegram" {
        keywords.push("telegram");
    } else if low_id.contains("spotify") || low_app == "spotify" {
        keywords.push("spotify");
    } else if low_id.contains("brave") || low_app == "brave" {
        keywords.push("brave");
    } else if low_id.contains("firefox") || low_app == "firefox" {
        keywords.push("firefox");
    } else if low_id.contains("zunemusic") || low_app == "media player" {
        keywords.push("microsoft.media.player");
    }

    let mut pids = HashSet::new();
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return false;
        };
        let mut pe = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        if Process32FirstW(snap, &mut pe).is_ok() {
            loop {
                let end = pe
                    .szExeFile
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(pe.szExeFile.len());
                let pname = String::from_utf16_lossy(&pe.szExeFile[..end]).to_ascii_lowercase();
                if keywords.iter().any(|k| !k.is_empty() && pname.contains(k)) {
                    pids.insert(pe.th32ProcessID);
                }
                if Process32NextW(snap, &mut pe).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snap);

        if pids.is_empty() {
            return false;
        }
        struct FindCtx<'a> {
            pids: &'a HashSet<u32>,
            found: HWND,
        }
        extern "system" fn cb(hwnd: HWND, lp: LPARAM) -> BOOL {
            let ctx = unsafe { &mut *(lp.0 as *mut FindCtx<'_>) };
            if !unsafe { IsWindowVisible(hwnd).as_bool() } {
                return BOOL(1);
            }
            let mut pid = 0u32;
            unsafe {
                GetWindowThreadProcessId(hwnd, Some(&mut pid));
            }
            if ctx.pids.contains(&pid) && unsafe { GetWindowTextLengthW(hwnd) } > 0 {
                ctx.found = hwnd;
                return BOOL(0);
            }
            BOOL(1)
        }
        let mut ctx = FindCtx {
            pids: &pids,
            found: HWND::default(),
        };
        let _ = EnumWindows(Some(cb), LPARAM((&raw mut ctx) as isize));
        if !ctx.found.is_invalid() {
            if IsIconic(ctx.found).as_bool() {
                let _ = ShowWindow(ctx.found, SW_RESTORE);
            }
            return SetForegroundWindow(ctx.found).as_bool();
        }
    }
    false
}
