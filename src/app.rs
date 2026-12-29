//! Win32 application host: DirectComposition frameless window, tray menu, hotkeys,
//! click-through hit sync, keyboard scratchpad input, and headless smoke rendering.

use crate::config::{set_autostart_enabled, tr};
use crate::math::{Color, eval_math};
use crate::renderer::d2d::GpuEngine;
use crate::renderer::ui::{CANVAS_H, CANVAS_W, SliderKind, UiAction, UiState};
use crate::services::audio::{SpectrumSynthesizer, spawn_audio_worker};
use crate::services::clipboard::{ClipboardStore, read_clipboard_text, write_clipboard_text};
use crate::services::fullscreen::is_fullscreen_active_on_rect;
use crate::services::ipc::spawn_ipc_server;
use crate::services::media::{focus_media_app_window, spawn_media_worker};
use crate::services::notifications::{open_notification_settings, spawn_notification_worker};
use crate::services::shelf::{
    DropMessage, IslandDropTarget, add_paths_to_shelf, browse_add_files, start_file_drag,
    zip_shelf_files,
};
use crate::services::system::spawn_system_worker;
use crate::services::timer::TimerController;
use crate::state::{
    AppAudioSession, AppModel, AudioCmd, AudioDeviceInfo, MediaCmd, MediaSessionInfo, OsdKind,
    OsdState, SystemStats, TabId, ToastItem, WorkerEvent,
};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CombineRgn, CreateRectRgn, CreateRoundRectRgn, DeleteObject, EnumDisplayMonitors, HDC,
    HMONITOR, HRGN, RGN_OR, ScreenToClient, SetWindowRgn,
};
use windows::Win32::Graphics::Dwm::{DWMWA_TRANSITIONS_FORCEDISABLED, DwmSetWindowAttribute};
use windows::Win32::System::DataExchange::AddClipboardFormatListener;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Ole::{OleInitialize, OleUninitialize, RegisterDragDrop, RevokeDragDrop};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, RegisterHotKey, ReleaseCapture,
    SetCapture, SetFocus, UnregisterHotKey, VK_BACK, VK_CONTROL, VK_DELETE, VK_END, VK_ESCAPE,
    VK_HOME, VK_LBUTTON, VK_LEFT, VK_RBUTTON, VK_RIGHT, VK_SPACE,
};
use windows::Win32::UI::Shell::{
    NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW, Shell_NotifyIconW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CW_USEDEFAULT, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu,
    DestroyWindow, DispatchMessageW, GWLP_USERDATA, GetCursorPos, GetMessageW, GetWindowLongPtrW,
    GetWindowLongW, HTCLIENT, HMENU, HTTRANSPARENT, IDC_ARROW, IDC_HAND, IDC_IBEAM, LoadCursorW,
    LoadIconW, MA_NOACTIVATE, MF_SEPARATOR, MF_STRING, MSG, PM_REMOVE, PeekMessageW,
    PostMessageW, PostQuitMessage, RegisterClassExW, SW_HIDE, SW_SHOWNOACTIVATE,
    SetForegroundWindow, SetTimer, SetWindowLongPtrW, SetWindowLongW, SetWindowPos, ShowWindow,
    HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, TPM_BOTTOMALIGN,
    TPM_LEFTALIGN, TrackPopupMenu, TranslateMessage, WM_ACTIVATE, WM_APP, WM_CHAR,
    WM_CLIPBOARDUPDATE, WM_DESTROY, WM_DISPLAYCHANGE, WM_DPICHANGED, WM_HOTKEY, WM_KEYDOWN,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NCHITTEST,
    WM_RBUTTONUP, WM_SETCURSOR, WM_TIMER, WNDCLASSEXW, WS_EX_NOACTIVATE,
    WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
    GWL_EXSTYLE,
};
use windows::core::{PCWSTR, w};

const TIMER_ANIM: usize = 1;
const TIMER_HIT: usize = 2;
const TIMER_HOUSEKEEP: usize = 3;
const WM_APP_WAKE: u32 = WM_APP + 1;
const WM_APP_TRAY: u32 = WM_APP + 2;
const WM_APP_DROP_MSG: u32 = WM_APP + 3;
const HOTKEY_ID: i32 = 0x4953;
const TRAY_UID: u32 = 1;

const IDM_TOGGLE: usize = 1001;
const IDM_HIDE: usize = 1002;
const IDM_STYLE: usize = 1003;
const IDM_QUIT: usize = 1099;
const IDM_TAB_BASE: usize = 1100;

struct AppRuntime {
    hwnd: HWND,
    gpu: GpuEngine,
    ui: UiState,
    model: AppModel,

    running: Arc<AtomicBool>,
    evt_rx: Receiver<WorkerEvent>,
    media_tx: Sender<MediaCmd>,
    audio_tx: Sender<AudioCmd>,
    notif_dismiss_tx: Sender<u32>,
    drop_rx: Receiver<DropMessage>,

    timer_ctl: TimerController,
    clip_store: ClipboardStore,
    spectrum: SpectrumSynthesizer,

    monitors: Vec<RECT>,
    last_rgn_key: Option<[i32; 9]>,
    pressed_inside: bool,
    prev_lbtn: bool,
    prev_rbtn: bool,
    modal_open: bool,

    fs_active_raw: bool,
    fs_override: bool,
    fs_hide_pending_at: Option<Instant>,
    auto_expand_done: bool,

    last_anim_t: Instant,
    last_spec_t: Instant,
    anim_timer_active: bool,
    dirty: bool,

    nid: NOTIFYICONDATAW,
}

fn enumerate_monitors() -> Vec<RECT> {
    let mut rects: Vec<RECT> = Vec::new();
    unsafe extern "system" fn cb(
        _hmon: HMONITOR,
        _hdc: HDC,
        rc: *mut RECT,
        data: LPARAM,
    ) -> windows::core::BOOL {
        let vec = unsafe { &mut *(data.0 as *mut Vec<RECT>) };
        if !rc.is_null() {
            vec.push(unsafe { *rc });
        }
        windows::core::BOOL(1)
    }
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(cb), LPARAM((&raw mut rects) as isize));
    }
    if rects.is_empty() {
        rects.push(RECT {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
        });
    }
    rects
}

impl AppRuntime {
    fn target_monitor_rect(&self) -> RECT {
        let idx = self
            .model
            .settings
            .monitor_index
            .min(self.monitors.len().saturating_sub(1));
        self.monitors[idx]
    }

    fn reposition_window(&mut self) {
        self.monitors = enumerate_monitors();
        self.model.monitor_count = self.monitors.len();
        let mr = self.target_monitor_rect();
        let win_w = (CANVAS_W * self.gpu.dpi_scale).round() as i32;
        let win_h = (CANVAS_H * self.gpu.dpi_scale).round() as i32;
        let mon_w = mr.right - mr.left;
        let off = (self.model.settings.horizontal_offset as f32 * self.gpu.dpi_scale).round() as i32;
        let x = mr.left + (mon_w - win_w) / 2 + off;
        let y = mr.top;
        self.last_rgn_key = None;
        unsafe {
            let _ = SetWindowPos(
                self.hwnd,
                Some(HWND_TOPMOST),
                x,
                y,
                win_w,
                win_h,
                SWP_NOACTIVATE,
            );
        }
    }

    fn sync_window_region(&mut self) {
        let dpi = self.gpu.dpi_scale.max(1.0);
        if self.model.manual_hidden
            || (self.model.fullscreen_hidden && self.ui.pill_y.value < -self.ui.pill_h.value * 0.75)
        {
            let key = [0, 0, 0, 0, 0, 0, 0, 0, 0];
            if self.last_rgn_key == Some(key) {
                return;
            }
            self.last_rgn_key = Some(key);
            unsafe {
                let rgn = CreateRectRgn(0, 0, 0, 0);
                let _ = SetWindowRgn(self.hwnd, Some(rgn), false);
            }
            return;
        }

        let mr = self.ui.main_rect;
        let is_notch = self.model.settings.style_mode == "notch";
        let sc = self.model.settings.ui_scale;
        let ear = if is_notch {
            if self.model.expanded {
                14.0 * sc
            } else {
                10.0 * sc
            }
        } else {
            0.0
        };
        let l = ((mr.x - 3.0) * dpi).floor() as i32;
        let t = if is_notch {
            0
        } else {
            ((mr.y - 2.0) * dpi).floor().max(0.0) as i32
        };
        let r = ((mr.x + mr.w + 3.0) * dpi).ceil() as i32;
        let b = ((mr.y + mr.h + 6.0) * dpi).ceil() as i32;
        let diam = ((self.ui.pill_r.value * 2.0 + 4.0) * dpi).round().max(2.0) as i32;

        let sr = self.ui.split_rect.unwrap_or_default();
        let (sl, st, srig, sbot) = if self.ui.split_rect.is_some() {
            (
                ((sr.x - 3.0) * dpi).floor() as i32,
                if is_notch {
                    0
                } else {
                    ((sr.y - 2.0) * dpi).floor().max(0.0) as i32
                },
                ((sr.x + sr.w + 3.0) * dpi).ceil() as i32,
                ((sr.y + sr.h + 6.0) * dpi).ceil() as i32,
            )
        } else {
            (0, 0, 0, 0)
        };
        let ear_px = (ear * dpi).ceil() as i32;
        let key = [l, t, r, b, diam, sl, srig, sbot, ear_px + if is_notch { 1 } else { 0 }];
        if self.last_rgn_key == Some(key) {
            return;
        }
        self.last_rgn_key = Some(key);

        unsafe {
            let main_rgn: HRGN = if is_notch {
                let top_extend = (diam / 2 + 2).max(4);
                let rr = CreateRoundRectRgn(l, -top_extend, r, b, diam, diam);
                let ear_l = ((mr.x - ear - 2.0) * dpi).floor() as i32;
                let ear_r = ((mr.x + mr.w + ear + 2.0) * dpi).ceil() as i32;
                let ear_b = ((ear + 4.0) * dpi).ceil().max(8.0) as i32;
                let top_rgn = CreateRectRgn(ear_l, 0, ear_r, ear_b.min(b));
                let _ = CombineRgn(Some(rr), Some(rr), Some(top_rgn), RGN_OR);
                let _ = DeleteObject(top_rgn.into());
                rr
            } else {
                CreateRoundRectRgn(l, t, r, b, diam, diam)
            };

            if self.ui.split_rect.is_some() {
                let sd = (sr.h * dpi).round().max(4.0) as i32;
                let sb = CreateRoundRectRgn(sl, st, srig, sbot, sd, sd);
                let _ = CombineRgn(Some(main_rgn), Some(main_rgn), Some(sb), RGN_OR);
                let _ = DeleteObject(sb.into());
                // Include neck bridge when close to capsule
                if sl > r - 20 && sl < r + 20 {
                    let br = CreateRectRgn((r - 12).min(sl), st + 2, sl + 10, sbot - 4);
                    let _ = CombineRgn(Some(main_rgn), Some(main_rgn), Some(br), RGN_OR);
                    let _ = DeleteObject(br.into());
                }
            }
            let _ = SetWindowRgn(self.hwnd, Some(main_rgn), false);
        }
    }

    fn sync_hit_and_hover(&mut self) {
        if self.model.manual_hidden || self.model.fullscreen_hidden {
            self.pressed_inside = false;
            self.ui.hovered_capsule = false;
            self.ui.hover_enter_time = None;
            self.auto_expand_done = false;
            self.sync_window_region();
            return;
        }
        let mut pt = POINT::default();
        unsafe {
            let _ = GetCursorPos(&mut pt);
            let _ = ScreenToClient(self.hwnd, &mut pt);
        }
        let cx = pt.x as f32 / self.gpu.dpi_scale;
        let cy = pt.y as f32 / self.gpu.dpi_scale;
        let prev_x = self.ui.cursor_x;
        let prev_y = self.ui.cursor_y;
        self.ui.cursor_x = cx;
        self.ui.cursor_y = cy;

        let inside = self.ui.hit_test_capsule(cx, cy);
        let lbtn = unsafe { (GetAsyncKeyState(VK_LBUTTON.0 as i32) as u16 & 0x8000) != 0 };
        let rbtn = unsafe { (GetAsyncKeyState(VK_RBUTTON.0 as i32) as u16 & 0x8000) != 0 };
        let l_just_pressed = lbtn && !self.prev_lbtn;
        let r_just_pressed = rbtn && !self.prev_rbtn;
        self.prev_lbtn = lbtn;
        self.prev_rbtn = rbtn;

        if !lbtn {
            self.pressed_inside = false;
        } else if l_just_pressed && inside {
            self.pressed_inside = true;
        }

        // Click anywhere outside expanded island collapses cleanly (unless modal dialog open)
        if self.model.expanded
            && !self.modal_open
            && (l_just_pressed || r_just_pressed)
            && !inside
            && self.ui.active_slider.is_none()
        {
            self.collapse();
        }

        let prev_hov = self.ui.hovered_capsule;
        self.ui.hovered_capsule = inside;
        if inside && !prev_hov {
            self.ui.hover_enter_time = Some(Instant::now());
            self.auto_expand_done = false;
            self.dirty = true;
        } else if !inside && prev_hov {
            self.ui.hover_enter_time = None;
            self.auto_expand_done = false;
            self.dirty = true;
        } else if inside && ((cx - prev_x).abs() > 0.5 || (cy - prev_y).abs() > 0.5) {
            self.dirty = true;
        }

        if inside
            && !self.model.expanded
            && self.model.settings.hover_auto_expand
            && !self.auto_expand_done
            && let Some(t0) = self.ui.hover_enter_time
            && t0.elapsed() >= Duration::from_millis(380)
        {
            self.auto_expand_done = true;
            self.expand(None);
        }
    }

    fn expand(&mut self, tab: Option<TabId>) {
        if let Some(t) = tab {
            self.model.active_tab = t;
        } else if !self.model.media.active && self.model.timer.active {
            self.model.active_tab = TabId::Focus;
        } else if !self.model.media.active && !self.model.shelf.is_empty() {
            self.model.active_tab = TabId::Shelf;
        }
        if !self.model.expanded {
            self.ui.tab_ind_snap = true;
        }
        self.model.osd = OsdState::default();
        self.model.expanded = true;
        self.model.manual_hidden = false;
        if self.model.fullscreen_hidden {
            self.fs_override = true;
            self.reveal_from_fullscreen();
        }
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
            let _ = SetWindowPos(
                self.hwnd,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
        self.ensure_anim_running();
    }

    fn collapse(&mut self) {
        if self.model.expanded {
            self.model.expanded = false;
            self.model.note_focused = false;
            self.fs_override = false;
            self.ensure_noactivate_style();
            self.ensure_anim_running();
        }
    }

    fn toggle_expand(&mut self) {
        if self.model.expanded {
            self.collapse();
        } else {
            self.expand(None);
        }
    }

    fn toggle_manual_hide(&mut self) {
        self.model.manual_hidden = !self.model.manual_hidden;
        unsafe {
            if self.model.manual_hidden {
                self.model.expanded = false;
                let _ = ShowWindow(self.hwnd, SW_HIDE);
            } else {
                let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
                self.dirty = true;
            }
        }
    }

    fn ensure_noactivate_style(&self) {
        unsafe {
            let ex = GetWindowLongW(self.hwnd, GWL_EXSTYLE) as u32;
            if (ex & WS_EX_NOACTIVATE.0) == 0 {
                SetWindowLongW(self.hwnd, GWL_EXSTYLE, (ex | WS_EX_NOACTIVATE.0) as i32);
            }
        }
    }

    fn begin_fullscreen_hide(&mut self) {
        if self.model.fullscreen_hidden {
            return;
        }
        self.model.fullscreen_hidden = true;
        self.pressed_inside = false;
        self.ui.hovered_capsule = false;
        self.sync_window_region();
        if self.model.expanded {
            self.model.expanded = false;
            self.model.note_focused = false;
        }
        self.fs_hide_pending_at = Some(Instant::now() + Duration::from_millis(290));
        self.ensure_anim_running();
    }

    fn reveal_from_fullscreen(&mut self) {
        self.fs_hide_pending_at = None;
        if !self.model.fullscreen_hidden {
            return;
        }
        self.model.fullscreen_hidden = false;
        if !self.model.manual_hidden {
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
                let _ = SetWindowPos(
                    self.hwnd,
                    Some(HWND_TOPMOST),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                );
            }
        }
        self.ensure_anim_running();
    }

    fn show_osd(
        &mut self,
        kind: OsdKind,
        title: String,
        body: String,
        app: String,
        value: f32,
        flag: bool,
        dur_sec: f32,
    ) {
        if self.model.fullscreen_hidden || self.model.manual_hidden {
            return;
        }
        self.model.osd = OsdState {
            kind,
            title,
            body,
            app,
            value,
            flag,
            expires_at: Some(Instant::now() + Duration::from_secs_f32(dur_sec)),
        };
        self.ensure_anim_running();
    }

    fn drain_events(&mut self) {
        while let Ok(msg) = self.drop_rx.try_recv() {
            match msg {
                DropMessage::HoverChanged(hov) => {
                    self.ui.drag_over_files = hov;
                    if hov {
                        self.expand(Some(TabId::Shelf));
                    }
                    self.ensure_anim_running();
                }
                DropMessage::FilesDropped(paths) => {
                    if add_paths_to_shelf(&mut self.model.shelf, &paths) {
                        self.expand(Some(TabId::Shelf));
                    }
                    self.ensure_anim_running();
                }
            }
        }

        while let Ok(ev) = self.evt_rx.try_recv() {
            match ev {
                WorkerEvent::MediaUpdated(mut st) => {
                    let same_track = st.active
                        && self.model.media.active
                        && st.app_id == self.model.media.app_id
                        && st.title == self.model.media.title;
                    if same_track
                        && self
                            .model
                            .opt_seek_until
                            .is_some_and(|t| Instant::now() < t)
                    {
                        let est = self.model.media.estimated_position();
                        if (st.pos_sec - est).abs() > 1.25 {
                            st.pos_sec = est;
                            st.updated_at = Instant::now();
                        } else {
                            self.model.opt_seek_until = None;
                        }
                    }
                    if st.thumb_key != self.model.media.thumb_key {
                        self.model.art_revision += 1;
                        let accent = self.gpu.update_album_art(
                            self.model.art_revision,
                            st.thumb_bytes.as_deref(),
                            &st.app,
                        );
                        st.accent = accent;
                    } else if st.active {
                        st.accent = self.model.media.accent;
                    }
                    self.model.media = st;
                    self.ensure_anim_running();
                }
                WorkerEvent::AudioUpdated(mut snap) => {
                    let now = Instant::now();
                    if snap.available
                        && self.model.opt_vol_until.is_some_and(|t| now < t)
                    {
                        snap.volume = self.model.audio.volume;
                        snap.muted = self.model.audio.muted;
                    }
                    for sess in &mut snap.app_sessions {
                        if self
                            .model
                            .opt_app_vol_until
                            .get(&sess.pid)
                            .is_some_and(|&t| now < t)
                            && let Some(old) =
                                self.model.audio.app_sessions.iter().find(|x| x.pid == sess.pid)
                        {
                            sess.volume = old.volume;
                            sess.muted = old.muted;
                        }
                    }
                    let dt = now.duration_since(self.last_spec_t).as_secs_f32().clamp(0.01, 0.1);
                    self.last_spec_t = now;
                    self.model.spectrum = self
                        .spectrum
                        .step(snap.peak, self.model.media.is_playing(), dt);
                    self.model.audio = snap;
                    if self.model.media.is_playing()
                        || self.model.expanded && self.model.active_tab == TabId::Mixer
                    {
                        self.dirty = true;
                    }
                }
                WorkerEvent::VolumeChanged { volume, muted } => {
                    if !self.model.expanded && self.model.settings.show_volume_osd {
                        self.show_osd(OsdKind::Volume, String::new(), String::new(), String::new(), volume, muted, 1.85);
                    }
                }
                WorkerEvent::LockKeyToggled { which, is_on } => {
                    if !self.model.expanded && self.model.settings.show_lock_osd {
                        let key = format!("{which}_{}", if is_on { "on" } else { "off" });
                        let lbl = tr(&self.model.settings.language, &key).to_string();
                        self.show_osd(OsdKind::Lock, lbl, String::new(), String::new(), 0.0, is_on, 1.65);
                    }
                }
                WorkerEvent::PowerChanged { plugged, pct } => {
                    if !self.model.expanded && self.model.settings.show_power_osd {
                        let key = if plugged { "ac_plugged" } else { "ac_unplugged" };
                        let base = tr(&self.model.settings.language, key);
                        let lbl = match pct {
                            Some(p) => format!("{base} ({p}%)"),
                            None => base.to_string(),
                        };
                        self.show_osd(OsdKind::Power, lbl, String::new(), String::new(), 0.0, plugged, 2.2);
                    }
                }
                WorkerEvent::PrivacyUpdated(priv_st) => {
                    self.model.privacy = priv_st;
                    self.ensure_anim_running();
                }
                WorkerEvent::PrivacyAlert { kind, app } => {
                    if !self.model.expanded && self.model.settings.show_privacy_osd {
                        let lbl = tr(
                            &self.model.settings.language,
                            if kind == "cam" { "cam_active" } else { "mic_active" },
                        );
                        self.show_osd(
                            OsdKind::Privacy,
                            format!("{lbl} • {app}"),
                            String::new(),
                            kind.to_string(),
                            0.0,
                            false,
                            2.4,
                        );
                    }
                }
                WorkerEvent::SystemStatsUpdated(sys) => {
                    self.model.sys = sys;
                    if self.model.expanded && self.model.active_tab == TabId::System {
                        self.dirty = true;
                    }
                }
                WorkerEvent::NotificationsUpdated { items, access } => {
                    self.model.notifs = items;
                    self.model.notif_access = access;
                    if self.model.expanded && self.model.active_tab == TabId::Alerts {
                        self.dirty = true;
                    }
                }
                WorkerEvent::NewNotification(it) => {
                    if !self.model.expanded && self.model.settings.show_notifications {
                        self.show_osd(OsdKind::Notif, it.title, it.body, it.app, 0.0, false, 4.2);
                    }
                }
                WorkerEvent::IpcToggle => {
                    self.model.manual_hidden = false;
                    self.toggle_expand();
                }
                WorkerEvent::IpcExpand(tab_s) => {
                    self.model.manual_hidden = false;
                    self.expand(tab_s.as_deref().map(TabId::from_str));
                }
                WorkerEvent::IpcQuit => {
                    self.shutdown();
                }
            }
        }
    }

    fn housekeep(&mut self) {
        // 1. Timer tick
        let (changed, finished) = self.timer_ctl.tick(&mut self.model.timer);
        if finished && !self.model.expanded {
            let lbl = tr(&self.model.settings.language, "timer_done").to_string();
            self.show_osd(OsdKind::TimerDone, lbl, String::new(), String::new(), 0.0, false, 4.0);
        } else if changed {
            self.dirty = true;
        }

        // 2. OSD expiration
        if self.model.osd.kind != OsdKind::None
            && self
                .model
                .osd
                .expires_at
                .is_some_and(|exp| Instant::now() >= exp)
        {
            self.model.osd = OsdState::default();
            self.ensure_anim_running();
        }

        // 3. Fullscreen finalize hide after slide-up
        if let Some(t_hide) = self.fs_hide_pending_at
            && Instant::now() >= t_hide
        {
            self.fs_hide_pending_at = None;
            if self.model.fullscreen_hidden && !self.model.expanded && !self.model.manual_hidden {
                unsafe {
                    let _ = ShowWindow(self.hwnd, SW_HIDE);
                }
            }
        }

        // 4. Smart fullscreen / maximized polling
        if self.model.settings.auto_hide_fullscreen {
            let mr = self.target_monitor_rect();
            let raw_fs = is_fullscreen_active_on_rect(
                mr.left,
                mr.top,
                mr.right - mr.left,
                mr.bottom - mr.top,
            );
            if raw_fs {
                if !self.fs_active_raw {
                    self.fs_active_raw = true;
                    self.fs_override = false;
                }
                if !self.fs_override && !self.model.expanded && !self.model.fullscreen_hidden {
                    self.begin_fullscreen_hide();
                }
            } else {
                self.fs_active_raw = false;
                self.fs_override = false;
                if self.model.fullscreen_hidden {
                    self.reveal_from_fullscreen();
                }
            }
        } else if self.model.fullscreen_hidden {
            self.fs_active_raw = false;
            self.fs_override = false;
            self.reveal_from_fullscreen();
        }

        // Gentle clock minute refresh when completely idle
        if !self.anim_timer_active && !self.model.fullscreen_hidden && !self.model.manual_hidden {
            self.dirty = true;
        }
    }

    fn ensure_anim_running(&mut self) {
        self.dirty = true;
        if !self.anim_timer_active {
            self.anim_timer_active = true;
            self.last_anim_t = Instant::now();
            unsafe {
                let _ = SetTimer(Some(self.hwnd), TIMER_ANIM, 10, None);
            }
        }
    }

    fn tick_render(&mut self) {
        let now = Instant::now();
        let dt = now.duration_since(self.last_anim_t).as_secs_f32().clamp(0.001, 0.05);
        self.last_anim_t = now;
        let still_anim = self.ui.step(&self.model, dt);
        if still_anim || self.dirty {
            self.dirty = false;
            self.gpu.begin_draw();
            self.ui.render(&mut self.gpu, &self.model);
            self.gpu.end_draw();
            self.sync_window_region();
        }
        if !still_anim && self.anim_timer_active {
            self.anim_timer_active = false;
            unsafe {
                let _ = windows::Win32::UI::WindowsAndMessaging::KillTimer(Some(self.hwnd), TIMER_ANIM);
            }
        }
    }

    fn apply_slider(&mut self, kind: &SliderKind, val: f32, commit: bool) {
        let v = val.clamp(0.0, 1.0);
        self.ui.slider_preview.insert(kind.clone(), v);
        match kind {
            SliderKind::MediaSeek => {
                if commit && self.model.media.end_sec > 0.5 {
                    let sec = (v as f64) * self.model.media.end_sec;
                    self.model.opt_seek_until = Some(Instant::now() + Duration::from_millis(650));
                    self.model.media.pos_sec = sec;
                    self.model.media.updated_at = Instant::now();
                    let _ = self.media_tx.send(MediaCmd::Seek(sec));
                }
            }
            SliderKind::MasterVolume => {
                self.model.opt_vol_until = Some(Instant::now() + Duration::from_millis(240));
                self.model.audio.volume = v;
                if v > 0.005 {
                    self.model.audio.muted = false;
                }
                let _ = self.audio_tx.send(AudioCmd::SetMasterVolume(v));
            }
            SliderKind::AppVolume(pid) => {
                self.model
                    .opt_app_vol_until
                    .insert(*pid, Instant::now() + Duration::from_millis(240));
                if let Some(s) = self.model.audio.app_sessions.iter_mut().find(|x| x.pid == *pid) {
                    s.volume = v;
                    if v > 0.005 {
                        s.muted = false;
                    }
                }
                let _ = self.audio_tx.send(AudioCmd::SetAppVolume(*pid, v));
            }
            SliderKind::SettingScale => {
                if commit {
                    self.model.settings.ui_scale = (0.85 + v * 0.40).clamp(0.85, 1.25);
                    self.model.settings.save();
                }
            }
            SliderKind::SettingTopMargin => {
                if commit {
                    self.model.settings.top_margin = (2.0 + v * 26.0).round() as i32;
                    self.model.settings.save();
                }
            }
            SliderKind::SettingOffsetX => {
                if commit {
                    self.model.settings.horizontal_offset = (-320.0 + v * 640.0).round() as i32;
                    self.model.settings.save();
                    self.reposition_window();
                }
            }
        }
        if commit {
            self.ui.slider_preview.remove(kind);
        }
        self.ensure_anim_running();
    }

    fn execute_action(&mut self, action: UiAction) {
        match action {
            UiAction::Expand(tab) => self.expand(tab),
            UiAction::Collapse => self.collapse(),
            UiAction::SelectTab(tab) => {
                self.model.active_tab = tab;
                if tab != TabId::Focus {
                    self.model.note_focused = false;
                }
                self.ensure_anim_running();
            }
            UiAction::MediaToggle => {
                let _ = self.media_tx.send(MediaCmd::Toggle);
            }
            UiAction::MediaPrev => {
                let _ = self.media_tx.send(MediaCmd::Prev);
            }
            UiAction::MediaNext => {
                let _ = self.media_tx.send(MediaCmd::Next);
            }
            UiAction::MediaSession(app_id) => {
                let _ = self.media_tx.send(MediaCmd::SelectSession(app_id));
            }
            UiAction::FocusMediaApp => {
                if self.model.media.active {
                    focus_media_app_window(&self.model.media.app, &self.model.media.app_id);
                }
            }
            UiAction::ToggleMute => {
                self.model.opt_vol_until = Some(Instant::now() + Duration::from_millis(240));
                self.model.audio.muted = !self.model.audio.muted;
                let _ = self.audio_tx.send(AudioCmd::ToggleMasterMute);
            }
            UiAction::ToggleAppMute(pid) => {
                self.model
                    .opt_app_vol_until
                    .insert(pid, Instant::now() + Duration::from_millis(240));
                if let Some(s) = self.model.audio.app_sessions.iter_mut().find(|x| x.pid == pid) {
                    s.muted = !s.muted;
                }
                let _ = self.audio_tx.send(AudioCmd::ToggleAppMute(pid));
            }
            UiAction::SelectAudioDevice(id) => {
                let _ = self.audio_tx.send(AudioCmd::SetDefaultDevice(id));
            }
            UiAction::TimerToggle => {
                self.timer_ctl.start_or_toggle(&mut self.model.timer);
            }
            UiAction::TimerReset => {
                self.timer_ctl.reset(&mut self.model.timer);
            }
            UiAction::TimerPreset(m) => {
                self.timer_ctl.set_preset_minutes(&mut self.model.timer, m);
            }
            UiAction::TimerAdjust(d) => {
                self.timer_ctl.adjust_minutes(&mut self.model.timer, d);
            }
            UiAction::TimerMode(mode) => {
                self.timer_ctl.set_mode(&mut self.model.timer, mode);
            }
            UiAction::FocusScratchpad => {
                self.model.note_focused = true;
                unsafe {
                    let ex = GetWindowLongW(self.hwnd, GWL_EXSTYLE) as u32;
                    SetWindowLongW(self.hwnd, GWL_EXSTYLE, (ex & !WS_EX_NOACTIVATE.0) as i32);
                    let _ = SetForegroundWindow(self.hwnd);
                    let _ = SetFocus(Some(self.hwnd));
                }
            }
            UiAction::CopyCalc => {
                if let Some(val) = self.model.calc_result.strip_prefix("= ") {
                    let _ = write_clipboard_text(self.hwnd, val.trim());
                }
            }
            UiAction::ShelfAddBrowse => {
                self.modal_open = true;
                let files = browse_add_files(self.hwnd);
                self.modal_open = false;
                if !files.is_empty() {
                    add_paths_to_shelf(&mut self.model.shelf, &files);
                }
            }
            UiAction::ShelfDragAll => {
                let paths: Vec<_> = self.model.shelf.iter().map(|s| s.path.clone()).collect();
                start_file_drag(&paths);
            }
            UiAction::ShelfDragOne(p) => {
                start_file_drag(&[p]);
            }
            UiAction::ShelfZip => {
                if let Some(zp) = zip_shelf_files(&self.model.shelf) {
                    add_paths_to_shelf(&mut self.model.shelf, std::slice::from_ref(&zp));
                    let _ = write_clipboard_text(self.hwnd, &zp.display().to_string());
                }
            }
            UiAction::ShelfCopyPaths => {
                if !self.model.shelf.is_empty() {
                    let joined: Vec<String> =
                        self.model.shelf.iter().map(|s| s.path.display().to_string()).collect();
                    let _ = write_clipboard_text(self.hwnd, &joined.join("\n"));
                }
            }
            UiAction::ShelfClear => {
                self.model.shelf.clear();
            }
            UiAction::ShelfRemove(p) => {
                self.model.shelf.retain(|s| s.path != p);
            }
            UiAction::ClipCopy(id) => {
                if self.clip_store.copy_item(self.hwnd, &self.model.clips, id) {
                    self.model.just_copied_until = Some(Instant::now() + Duration::from_millis(1400));
                }
            }
            UiAction::ClipPin(id) => {
                self.clip_store.toggle_pin(&mut self.model.clips, id);
            }
            UiAction::ClipRemove(id) => {
                self.clip_store.remove_item(&mut self.model.clips, id);
            }
            UiAction::ClipClear => {
                self.clip_store.clear_unpinned(&mut self.model.clips);
            }
            UiAction::NotifDismiss(id) => {
                let _ = self.notif_dismiss_tx.send(id);
                self.model.notifs.retain(|x| x.id != id);
            }
            UiAction::OpenNotifSettings => open_notification_settings(),
            UiAction::SetStyle(mode) => {
                self.model.settings.style_mode = mode.to_string();
                self.model.settings.save();
            }
            UiAction::SetTheme(preset) => {
                self.model.settings.theme_preset = preset.to_string();
                self.model.settings.save();
            }
            UiAction::ToggleLang => {
                self.model.settings.language = if self.model.settings.language == "en" {
                    "fa".into()
                } else {
                    "en".into()
                };
                self.model.settings.save();
            }
            UiAction::CycleMonitor => {
                self.monitors = enumerate_monitors();
                self.model.monitor_count = self.monitors.len();
                if self.monitors.len() > 1 {
                    self.model.settings.monitor_index =
                        (self.model.settings.monitor_index + 1) % self.monitors.len();
                    self.model.settings.save();
                    self.reposition_window();
                }
            }
            UiAction::ToggleSetting(key) => {
                let s = &mut self.model.settings;
                match key {
                    "auto_hide_fullscreen" => s.auto_hide_fullscreen = !s.auto_hide_fullscreen,
                    "show_volume_osd" => {
                        s.show_volume_osd = !s.show_volume_osd;
                        s.show_lock_osd = s.show_volume_osd;
                    }
                    "show_notifications" => s.show_notifications = !s.show_notifications,
                    "ambient_glow" => s.ambient_glow = !s.ambient_glow,
                    "hover_controls" => s.hover_controls = !s.hover_controls,
                    "hover_auto_expand" => s.hover_auto_expand = !s.hover_auto_expand,
                    "show_privacy_osd" => s.show_privacy_osd = !s.show_privacy_osd,
                    "show_power_osd" => s.show_power_osd = !s.show_power_osd,
                    "scroll_volume" => s.scroll_volume = !s.scroll_volume,
                    "start_with_windows" => {
                        s.start_with_windows = !s.start_with_windows;
                        set_autostart_enabled(s.start_with_windows);
                    }
                    _ => {}
                }
                self.model.settings.save();
            }
        }
        self.ensure_anim_running();
    }

    fn show_tray_menu(&mut self) {
        self.modal_open = true;
        unsafe {
            let Ok(hmenu): windows::core::Result<HMENU> = CreatePopupMenu() else {
                self.modal_open = false;
                return;
            };
            let _ = AppendMenuW(
                hmenu,
                MF_STRING,
                IDM_TOGGLE,
                w!("Open / Collapse Island (Ctrl+Alt+Space)"),
            );
            let _ = AppendMenuW(hmenu, MF_STRING, IDM_HIDE, w!("Hide / Show Island"));
            let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, None);
            for (i, (lbl, _)) in [
                ("Media Controls", TabId::Media),
                ("Audio Output & Mixer", TabId::Mixer),
                ("Focus Timer & Scratchpad", TabId::Focus),
                ("Drop Shelf", TabId::Shelf),
                ("Clipboard History", TabId::Clip),
                ("System Telemetry", TabId::System),
                ("Notifications", TabId::Alerts),
                ("Settings", TabId::Settings),
            ]
            .into_iter()
            .enumerate()
            {
                let wide: Vec<u16> = lbl.encode_utf16().chain(std::iter::once(0)).collect();
                let _ = AppendMenuW(hmenu, MF_STRING, IDM_TAB_BASE + i, PCWSTR(wide.as_ptr()));
            }
            let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, None);
            let _ = AppendMenuW(hmenu, MF_STRING, IDM_STYLE, w!("Switch Pill / Top Notch Mode"));
            let _ = AppendMenuW(hmenu, MF_STRING, IDM_QUIT, w!("Quit WinIsland"));

            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            let _ = SetForegroundWindow(self.hwnd);
            let cmd = TrackPopupMenu(
                hmenu,
                TPM_LEFTALIGN | TPM_BOTTOMALIGN | windows::Win32::UI::WindowsAndMessaging::TPM_RETURNCMD,
                pt.x,
                pt.y,
                Some(0),
                self.hwnd,
                None,
            );
            let _ = DestroyMenu(hmenu);
            self.modal_open = false;
            self.ensure_noactivate_style();

            let id = cmd.0 as usize;
            match id {
                IDM_TOGGLE => self.toggle_expand(),
                IDM_HIDE => self.toggle_manual_hide(),
                IDM_STYLE => {
                    let next = if self.model.settings.style_mode == "pill" {
                        "notch"
                    } else {
                        "pill"
                    };
                    self.execute_action(UiAction::SetStyle(next));
                }
                IDM_QUIT => self.shutdown(),
                x if (IDM_TAB_BASE..IDM_TAB_BASE + 8).contains(&x) => {
                    let tab = TabId::ALL[x - IDM_TAB_BASE];
                    self.expand(Some(tab));
                }
                _ => {}
            }
        }
    }

    fn update_scratchpad(&mut self, mut text: String, cursor: usize) {
        self.model.note_text = std::mem::take(&mut text);
        self.model.note_cursor = cursor.min(self.model.note_text.chars().count());
        self.model.settings.quick_note = self.model.note_text.clone();
        self.model.settings.save();
        self.model.calc_result = eval_math(&self.model.note_text);
        self.dirty = true;
    }

    fn shutdown(&mut self) {
        self.running.store(false, Ordering::SeqCst);
        self.model.settings.save();
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &self.nid);
            let _ = UnregisterHotKey(Some(self.hwnd), HOTKEY_ID);
            let _ = RevokeDragDrop(self.hwnd);
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *mut AppRuntime;
    if ptr.is_null() {
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    }
    let rt = unsafe { &mut *ptr };

    match msg {
        WM_NCHITTEST => {
            let sx = (lparam.0 & 0xFFFF) as i16 as i32;
            let sy = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let mut pt = POINT { x: sx, y: sy };
            unsafe {
                let _ = ScreenToClient(hwnd, &mut pt);
            }
            let lx = pt.x as f32 / rt.gpu.dpi_scale;
            let ly = pt.y as f32 / rt.gpu.dpi_scale;
            if rt.ui.hit_test_capsule(lx, ly) || rt.ui.active_slider.is_some() {
                return LRESULT(HTCLIENT as isize);
            }
            return LRESULT(HTTRANSPARENT as isize);
        }
        WM_MOUSEACTIVATE => {
            if !rt.model.expanded {
                return LRESULT(MA_NOACTIVATE as isize);
            }
            if let Some(nr) = rt.ui.note_rect
                && nr.contains(rt.ui.cursor_x, rt.ui.cursor_y)
            {
                return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
            }
            return LRESULT(MA_NOACTIVATE as isize);
        }
        WM_SETCURSOR => {
            let mut pt = POINT::default();
            unsafe {
                let _ = GetCursorPos(&mut pt);
                let _ = ScreenToClient(hwnd, &mut pt);
            }
            let lx = pt.x as f32 / rt.gpu.dpi_scale;
            let ly = pt.y as f32 / rt.gpu.dpi_scale;
            if let Some(nr) = rt.ui.note_rect
                && nr.contains(lx, ly)
            {
                unsafe {
                    if let Ok(cur) = LoadCursorW(None, IDC_IBEAM) {
                        windows::Win32::UI::WindowsAndMessaging::SetCursor(Some(cur));
                        return LRESULT(1);
                    }
                }
            }
            let mut over_hand = rt.ui.sliders.iter().any(|s| s.enabled && s.rect.contains(lx, ly));
            if !over_hand {
                over_hand = rt.ui.hits.iter().rev().any(|h| h.pointer && h.rect.contains(lx, ly));
            }
            unsafe {
                if let Ok(cur) = LoadCursorW(None, if over_hand { IDC_HAND } else { IDC_ARROW }) {
                    windows::Win32::UI::WindowsAndMessaging::SetCursor(Some(cur));
                    return LRESULT(1);
                }
            }
            return LRESULT(1);
        }
        WM_MOUSEMOVE => {
            let lx = (lparam.0 & 0xFFFF) as i16 as f32 / rt.gpu.dpi_scale;
            let ly = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32 / rt.gpu.dpi_scale;
            rt.ui.cursor_x = lx;
            rt.ui.cursor_y = ly;
            if let Some(kind) = rt.ui.active_slider.clone()
                && let Some(sr) = rt.ui.sliders.iter().find(|s| s.id == kind).cloned()
            {
                let frac = ((lx - sr.rect.x) / sr.rect.w.max(1.0)).clamp(0.0, 1.0);
                rt.apply_slider(&kind, frac, false);
                return LRESULT(0);
            }
            if let Some((action, sx, sy, triggered)) = rt.ui.active_drag_file.clone()
                && !triggered
                && ((lx - sx).abs() + (ly - sy).abs()) > 7.0
            {
                rt.ui.active_drag_file = None;
                unsafe {
                    let _ = ReleaseCapture();
                }
                rt.execute_action(action);
                return LRESULT(0);
            }
            rt.dirty = true;
            return LRESULT(0);
        }
        WM_LBUTTONDOWN => {
            let lx = (lparam.0 & 0xFFFF) as i16 as f32 / rt.gpu.dpi_scale;
            let ly = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32 / rt.gpu.dpi_scale;
            rt.ui.cursor_x = lx;
            rt.ui.cursor_y = ly;
            rt.model.note_focused = false;

            if let Some(sr) = rt
                .ui
                .sliders
                .iter()
                .rev()
                .find(|s| s.enabled && s.rect.contains(lx, ly))
                .cloned()
            {
                let frac = ((lx - sr.rect.x) / sr.rect.w.max(1.0)).clamp(0.0, 1.0);
                rt.ui.active_slider = Some(sr.id.clone());
                unsafe {
                    SetCapture(hwnd);
                }
                rt.apply_slider(&sr.id, frac, false);
                return LRESULT(0);
            }

            if let Some(hit) = rt.ui.hits.iter().rev().find(|h| h.rect.contains(lx, ly)).cloned() {
                match hit.action {
                    UiAction::ShelfDragOne(_) | UiAction::ShelfDragAll => {
                        rt.ui.active_drag_file = Some((hit.action, lx, ly, false));
                        unsafe {
                            SetCapture(hwnd);
                        }
                    }
                    other => rt.execute_action(other),
                }
            }
            return LRESULT(0);
        }
        WM_LBUTTONUP => {
            let lx = (lparam.0 & 0xFFFF) as i16 as f32 / rt.gpu.dpi_scale;
            if let Some(kind) = rt.ui.active_slider.take() {
                unsafe {
                    let _ = ReleaseCapture();
                }
                if let Some(sr) = rt.ui.sliders.iter().find(|s| s.id == kind).cloned() {
                    let frac = ((lx - sr.rect.x) / sr.rect.w.max(1.0)).clamp(0.0, 1.0);
                    rt.apply_slider(&kind, frac, true);
                }
                return LRESULT(0);
            }
            if rt.ui.active_drag_file.take().is_some() {
                unsafe {
                    let _ = ReleaseCapture();
                }
            }
            return LRESULT(0);
        }
        WM_RBUTTONUP => {
            if !rt.model.expanded {
                let lx = (lparam.0 & 0xFFFF) as i16 as f32 / rt.gpu.dpi_scale;
                let ly = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32 / rt.gpu.dpi_scale;
                if rt.ui.hit_test_capsule(lx, ly) {
                    rt.expand(Some(TabId::Settings));
                }
            }
            return LRESULT(0);
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam.0 >> 16) & 0xFFFF) as i16 as f32;
            let mut pt = POINT {
                x: (lparam.0 & 0xFFFF) as i16 as i32,
                y: ((lparam.0 >> 16) & 0xFFFF) as i16 as i32,
            };
            unsafe {
                let _ = ScreenToClient(hwnd, &mut pt);
            }
            let lx = pt.x as f32 / rt.gpu.dpi_scale;
            let ly = pt.y as f32 / rt.gpu.dpi_scale;

            if rt.model.expanded && rt.ui.scroll(lx, ly, delta) {
                rt.dirty = true;
                return LRESULT(0);
            }
            if !rt.model.expanded && rt.model.settings.scroll_volume && delta.abs() > 0.1 {
                let step = if delta > 0.0 { 0.03 } else { -0.03 };
                let cur = if rt.model.audio.muted {
                    0.0
                } else {
                    rt.model.audio.volume
                };
                let next = (cur + step).clamp(0.0, 1.0);
                rt.apply_slider(&SliderKind::MasterVolume, next, true);
                if rt.model.settings.show_volume_osd {
                    rt.show_osd(OsdKind::Volume, String::new(), String::new(), String::new(), next, false, 1.45);
                }
            }
            return LRESULT(0);
        }
        WM_CHAR => {
            if rt.model.note_focused {
                let ch_u = wparam.0 as u32;
                if ch_u >= 0x20
                    && ch_u != 0x7F
                    && let Some(ch) = char::from_u32(ch_u)
                {
                    let mut chars: Vec<char> = rt.model.note_text.chars().collect();
                    let cur = rt.model.note_cursor.min(chars.len());
                    chars.insert(cur, ch);
                    let next: String = chars.into_iter().collect();
                    rt.update_scratchpad(next, cur + 1);
                }
            }
            return LRESULT(0);
        }
        WM_KEYDOWN => {
            let vk = wparam.0 as u16;
            if vk == VK_ESCAPE.0 && rt.model.expanded {
                rt.collapse();
                return LRESULT(0);
            }
            if rt.model.note_focused {
                let ctrl = unsafe { (GetAsyncKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0 };
                let mut chars: Vec<char> = rt.model.note_text.chars().collect();
                let mut cur = rt.model.note_cursor.min(chars.len());
                if vk == VK_BACK.0 {
                    if cur > 0 {
                        cur -= 1;
                        chars.remove(cur);
                        rt.update_scratchpad(chars.into_iter().collect(), cur);
                    }
                } else if vk == VK_DELETE.0 {
                    if cur < chars.len() {
                        chars.remove(cur);
                        rt.update_scratchpad(chars.into_iter().collect(), cur);
                    }
                } else if vk == VK_LEFT.0 {
                    rt.model.note_cursor = cur.saturating_sub(1);
                    rt.dirty = true;
                } else if vk == VK_RIGHT.0 {
                    rt.model.note_cursor = (cur + 1).min(chars.len());
                    rt.dirty = true;
                } else if vk == VK_HOME.0 {
                    rt.model.note_cursor = 0;
                    rt.dirty = true;
                } else if vk == VK_END.0 {
                    rt.model.note_cursor = chars.len();
                    rt.dirty = true;
                } else if ctrl && vk == b'V' as u16 {
                    if let Some(pasted) = read_clipboard_text(hwnd) {
                        let clean = pasted.replace(['\r', '\n'], " ");
                        let mut pchars: Vec<char> = clean.chars().collect();
                        let added = pchars.len();
                        let mut head = chars.split_off(cur);
                        chars.append(&mut pchars);
                        chars.append(&mut head);
                        rt.update_scratchpad(chars.into_iter().collect(), cur + added);
                    }
                } else if ctrl && vk == b'A' as u16 {
                    rt.update_scratchpad(String::new(), 0);
                }
            }
            return LRESULT(0);
        }
        WM_ACTIVATE => {
            if (wparam.0 & 0xFFFF) == 0 {
                rt.model.note_focused = false;
                rt.ensure_noactivate_style();
            }
            return LRESULT(0);
        }
        WM_CLIPBOARDUPDATE => {
            if rt.clip_store.capture_current(hwnd, &mut rt.model.clips) {
                if rt.model.expanded && rt.model.active_tab == TabId::Clip {
                    rt.dirty = true;
                }
            }
            return LRESULT(0);
        }
        WM_HOTKEY => {
            if wparam.0 as i32 == HOTKEY_ID {
                rt.toggle_expand();
            }
            return LRESULT(0);
        }
        WM_DPICHANGED | WM_DISPLAYCHANGE => {
            let _ = rt.gpu.resize_for_dpi(hwnd);
            rt.reposition_window();
            rt.ensure_anim_running();
            return LRESULT(0);
        }
        WM_APP_WAKE | WM_APP_DROP_MSG => {
            rt.drain_events();
            return LRESULT(0);
        }
        WM_APP_TRAY => {
            let evt = (lparam.0 & 0xFFFF) as u32;
            match evt {
                windows::Win32::UI::WindowsAndMessaging::WM_LBUTTONUP
                | windows::Win32::UI::WindowsAndMessaging::WM_LBUTTONDBLCLK => {
                    rt.model.manual_hidden = false;
                    rt.toggle_expand();
                }
                WM_RBUTTONUP => {
                    rt.show_tray_menu();
                }
                _ => {}
            }
            return LRESULT(0);
        }
        WM_TIMER => {
            let tid = wparam.0;
            if tid == TIMER_HIT {
                rt.sync_hit_and_hover();
                if rt.dirty && !rt.anim_timer_active {
                    rt.ensure_anim_running();
                }
            } else if tid == TIMER_HOUSEKEEP {
                rt.housekeep();
                if rt.dirty && !rt.anim_timer_active {
                    rt.ensure_anim_running();
                }
            } else if tid == TIMER_ANIM {
                rt.tick_render();
            }
            return LRESULT(0);
        }
        WM_DESTROY => {
            unsafe {
                PostQuitMessage(0);
            }
            return LRESULT(0);
        }
        _ => {}
    }
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

pub fn run_live() -> i32 {
    unsafe {
        let _ = OleInitialize(None);
    }

    let settings = crate::config::IslandSettings::load();
    let mut model = AppModel::new(settings);
    let monitors = enumerate_monitors();
    model.monitor_count = monitors.len();

    let hinst = unsafe { GetModuleHandleW(None).unwrap_or_default() };
    let hicon = unsafe {
        LoadIconW(Some(hinst.into()), PCWSTR(1 as *const u16))
            .or_else(|_| LoadIconW(None, windows::Win32::UI::WindowsAndMessaging::IDI_APPLICATION))
            .unwrap_or_default()
    };

    let cls_name = w!("WinIslandNativeHost");
    let wc = WNDCLASSEXW {
        cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
        lpfnWndProc: Some(wnd_proc),
        hInstance: hinst.into(),
        hIcon: hicon,
        hCursor: unsafe { LoadCursorW(None, IDC_ARROW).unwrap_or_default() },
        lpszClassName: cls_name,
        ..Default::default()
    };
    unsafe {
        RegisterClassExW(&wc);
    }

    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_TOPMOST
                | WS_EX_TOOLWINDOW
                | WS_EX_NOACTIVATE
                | WS_EX_NOREDIRECTIONBITMAP,
            cls_name,
            w!("WinIsland"),
            WS_POPUP,
            CW_USEDEFAULT,
            0,
            CANVAS_W as i32,
            CANVAS_H as i32,
            None,
            None,
            Some(hinst.into()),
            None,
        )
    };
    let Ok(hwnd) = hwnd else {
        unsafe {
            OleUninitialize();
        }
        return 1;
    };
    unsafe {
        let disable: i32 = 1;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_TRANSITIONS_FORCEDISABLED,
            (&raw const disable) as *const std::ffi::c_void,
            std::mem::size_of::<i32>() as u32,
        );
    }

    let gpu = match GpuEngine::new(Some(hwnd), CANVAS_W, CANVAS_H) {
        Ok(g) => g,
        Err(_) => {
            unsafe {
                let _ = DestroyWindow(hwnd);
                OleUninitialize();
            }
            return 1;
        }
    };

    let running = Arc::new(AtomicBool::new(true));
    let (evt_tx, evt_rx) = channel();
    let (media_tx, media_rx) = channel();
    let (audio_tx, audio_rx) = channel();
    let (notif_dismiss_tx, notif_dismiss_rx) = channel();
    let (drop_tx, drop_rx) = channel();

    let hwnd_raw = hwnd.0 as isize;
    let wake_fn = move || unsafe {
        let _ = PostMessageW(Some(HWND(hwnd_raw as *mut _)), WM_APP_WAKE, WPARAM(0), LPARAM(0));
    };

    spawn_audio_worker(running.clone(), audio_rx, evt_tx.clone(), wake_fn.clone());
    spawn_media_worker(running.clone(), media_rx, evt_tx.clone(), wake_fn.clone());
    spawn_system_worker(running.clone(), evt_tx.clone(), wake_fn.clone());
    spawn_notification_worker(running.clone(), notif_dismiss_rx, evt_tx.clone(), wake_fn.clone());
    spawn_ipc_server(evt_tx, wake_fn);

    let drop_target = IslandDropTarget::new(move |m| {
        let _ = drop_tx.send(m);
        unsafe {
            let _ = PostMessageW(Some(HWND(hwnd_raw as *mut _)), WM_APP_DROP_MSG, WPARAM(0), LPARAM(0));
        }
    });
    unsafe {
        let _ = RegisterDragDrop(hwnd, &drop_target);
        let _ = AddClipboardFormatListener(hwnd);
        let _ = RegisterHotKey(
            Some(hwnd),
            HOTKEY_ID,
            MOD_CONTROL | MOD_ALT | MOD_NOREPEAT,
            VK_SPACE.0 as u32,
        );
    }

    let mut nid = NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: TRAY_UID,
        uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
        uCallbackMessage: WM_APP_TRAY,
        hIcon: hicon,
        ..Default::default()
    };
    let tip = "WinIsland — Dynamic Island (Ctrl+Alt+Space)";
    for (i, ch) in tip.encode_utf16().take(127).enumerate() {
        nid.szTip[i] = ch;
    }
    unsafe {
        let _ = Shell_NotifyIconW(NIM_ADD, &nid);
    }

    let mut clip_store = ClipboardStore::new(24);
    clip_store.capture_current(hwnd, &mut model.clips);

    let mut ui = UiState::new();
    ui.snap_immediate(&model);

    let mut rt = Box::new(AppRuntime {
        hwnd,
        gpu,
        ui,
        model,
        running,
        evt_rx,
        media_tx,
        audio_tx,
        notif_dismiss_tx,
        drop_rx,
        timer_ctl: TimerController::new(),
        clip_store,
        spectrum: SpectrumSynthesizer::new(),
        monitors,
        last_rgn_key: None,
        pressed_inside: false,
        prev_lbtn: false,
        prev_rbtn: false,
        modal_open: false,
        fs_active_raw: false,
        fs_override: false,
        fs_hide_pending_at: None,
        auto_expand_done: false,
        last_anim_t: Instant::now(),
        last_spec_t: Instant::now(),
        anim_timer_active: true,
        dirty: true,
        nid,
    });

    rt.reposition_window();
    rt.tick_render();

    let rt_ptr: *mut AppRuntime = &mut *rt;
    unsafe {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, rt_ptr as isize);
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        let _ = SetTimer(Some(hwnd), TIMER_ANIM, 10, None);
        let _ = SetTimer(Some(hwnd), TIMER_HIT, 14, None);
        let _ = SetTimer(Some(hwnd), TIMER_HOUSEKEEP, 200, None);
    }

    let mut msg = MSG::default();
    unsafe {
        while GetMessageW(&mut msg, None, 0, 0).into() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
        let _ = PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE);
        OleUninitialize();
    }
    drop(rt);
    0
}

fn generate_gradient_art(gpu: &mut GpuEngine, c_tl: (u8, u8, u8), c_br: (u8, u8, u8)) {
    let sz = 128u32;
    let mut px = vec![0u8; (sz * sz * 4) as usize];
    for y in 0..sz {
        for x in 0..sz {
            let t = ((x + y) as f32) / (2.0 * sz as f32);
            let r = (c_tl.0 as f32 * (1.0 - t) + c_br.0 as f32 * t) as u8;
            let g = (c_tl.1 as f32 * (1.0 - t) + c_br.1 as f32 * t) as u8;
            let b = (c_tl.2 as f32 * (1.0 - t) + c_br.2 as f32 * t) as u8;
            let idx = ((y * sz + x) * 4) as usize;
            px[idx] = b;
            px[idx + 1] = g;
            px[idx + 2] = r;
            px[idx + 3] = 255;
        }
    }
    if let Some(bmp) = gpu.create_pbgra_bitmap(sz, sz, &px) {
        gpu.art_bmp = Some(bmp.clone());
        gpu.art_blurred_bmp = Some(bmp);
    }
}

pub fn run_smoke_render(out_dir: &Path) -> i32 {
    let _ = std::fs::create_dir_all(out_dir);
    unsafe {
        let _ = windows::Win32::System::Com::CoInitializeEx(
            None,
            windows::Win32::System::Com::COINIT_APARTMENTTHREADED,
        );
    }
    let Ok(mut gpu) = GpuEngine::new(None, CANVAS_W, CANVAS_H) else {
        return 2;
    };

    let mut model = AppModel::new(crate::config::IslandSettings::default());
    model.media.active = true;
    model.media.app = "Spotify".into();
    model.media.app_id = "Spotify.exe".into();
    model.media.title = "Blinding Lights — Synthwave Midnight Edition".into();
    model.media.artist = "The Weeknd".into();
    model.media.status = "Playing".into();
    model.media.end_sec = 224.0;
    model.media.pos_sec = 89.0;
    model.media.can_seek = true;
    model.media.can_next = true;
    model.media.can_prev = true;
    model.media.accent = Color::hex(0xE11D48, 1.0);
    model.media.sessions = vec![
        MediaSessionInfo { app: "Spotify".into(), app_id: "Spotify.exe".into() },
        MediaSessionInfo { app: "Media Player".into(), app_id: "ZuneMusic".into() },
    ];
    model.spectrum = [0.35, 0.62, 0.88, 0.72, 0.96, 0.68, 0.82, 0.50, 0.28];
    model.timer.active = true;
    model.timer.running = true;
    model.timer.remaining_sec = 1120.0;
    model.privacy.mic_apps = vec!["Discord".into()];
    model.audio.volume = 0.68;
    model.audio.device_name = "Realtek High Definition Audio".into();
    model.audio.devices = vec![
        AudioDeviceInfo { id: "1".into(), name: "Speakers (Realtek)".into(), is_default: true },
        AudioDeviceInfo { id: "2".into(), name: "AirPods Pro Stereo".into(), is_default: false },
        AudioDeviceInfo { id: "3".into(), name: "MSI Optix HDMI".into(), is_default: false },
    ];
    model.audio.app_sessions = vec![
        AppAudioSession { pid: 101, name: "Spotify".into(), volume: 0.82, muted: false, peak: 0.54 },
        AppAudioSession { pid: 102, name: "Chrome".into(), volume: 0.55, muted: false, peak: 0.22 },
        AppAudioSession { pid: 103, name: "Discord".into(), volume: 0.74, muted: true, peak: 0.08 },
    ];
    model.sys = SystemStats {
        cpu_pct: 24.0,
        ram_pct: 46.0,
        ram_used_gb: 14.6,
        ram_total_gb: 31.8,
        net_down_kbps: 2450.0,
        net_up_kbps: 380.0,
        gpu_pct: Some(38.0),
        gpu_temp: Some(49),
        gpu_vram_pct: Some(41.0),
        battery_pct: Some(92),
        battery_plugged: true,
    };
    model.notifs = vec![
        ToastItem { id: 1, app: "Telegram".into(), title: "Shayan".into(), body: "نسخه جدید راست خیلی سریع شده!".into(), ts_ms: 0 },
        ToastItem { id: 2, app: "GitHub".into(), title: "WinIsland v2.0.0".into(), body: "Release artifact built cleanly (1.1 MB)".into(), ts_ms: 0 },
    ];

    generate_gradient_art(&mut gpu, (225, 29, 72), (124, 58, 237));

    let mut ui = UiState::new();

    // 1. Compact Split Pill (Media + Timer Metaball)
    model.expanded = false;
    ui.snap_immediate(&model);
    gpu.begin_draw();
    gpu.fill_round_rect(0.0, 0.0, CANVAS_W, CANVAS_H, 0.0, Color::hex(0x0E1320, 1.0));
    ui.render(&mut gpu, &model);
    gpu.end_draw();
    let _ = gpu.save_offscreen_png(&out_dir.join("01_compact_split.png"));

    // 2. Expanded Media Hub
    model.expanded = true;
    model.active_tab = TabId::Media;
    ui.snap_immediate(&model);
    gpu.begin_draw();
    gpu.fill_round_rect(0.0, 0.0, CANVAS_W, CANVAS_H, 0.0, Color::hex(0x0E1320, 1.0));
    ui.render(&mut gpu, &model);
    gpu.end_draw();
    let _ = gpu.save_offscreen_png(&out_dir.join("02_expanded_media.png"));

    // 3. Concave Top Notch + Persian RTL + Mixer Output Switcher
    model.settings.style_mode = "notch".into();
    model.settings.language = "fa".into();
    model.active_tab = TabId::Mixer;
    ui.snap_immediate(&model);
    gpu.begin_draw();
    gpu.fill_round_rect(0.0, 0.0, CANVAS_W, CANVAS_H, 0.0, Color::hex(0x0E1320, 1.0));
    ui.render(&mut gpu, &model);
    gpu.end_draw();
    let _ = gpu.save_offscreen_png(&out_dir.join("03_notch_persian_mixer.png"));

    // 4. Pill + Focus Timer & Scratchpad Calculator
    model.settings.style_mode = "pill".into();
    model.settings.language = "en".into();
    model.active_tab = TabId::Focus;
    model.note_text = "= 125 * 4.5".into();
    model.note_cursor = model.note_text.chars().count();
    model.note_focused = true;
    model.calc_result = eval_math(&model.note_text);
    ui.snap_immediate(&model);
    gpu.begin_draw();
    gpu.fill_round_rect(0.0, 0.0, CANVAS_W, CANVAS_H, 0.0, Color::hex(0x0E1320, 1.0));
    ui.render(&mut gpu, &model);
    gpu.end_draw();
    let _ = gpu.save_offscreen_png(&out_dir.join("04_focus_calc.png"));

    // 5. System Telemetry Tab
    model.active_tab = TabId::System;
    ui.snap_immediate(&model);
    gpu.begin_draw();
    gpu.fill_round_rect(0.0, 0.0, CANVAS_W, CANVAS_H, 0.0, Color::hex(0x0E1320, 1.0));
    ui.render(&mut gpu, &model);
    gpu.end_draw();
    let _ = gpu.save_offscreen_png(&out_dir.join("05_system.png"));

    // 6. Settings Tab (with Theme presets & 2x5 toggles)
    model.active_tab = TabId::Settings;
    ui.snap_immediate(&model);
    gpu.begin_draw();
    gpu.fill_round_rect(0.0, 0.0, CANVAS_W, CANVAS_H, 0.0, Color::hex(0x0E1320, 1.0));
    ui.render(&mut gpu, &model);
    gpu.end_draw();
    let _ = gpu.save_offscreen_png(&out_dir.join("06_settings.png"));

    // 7. Alerts Tab (with RTL Persian notification)
    model.active_tab = TabId::Alerts;
    ui.snap_immediate(&model);
    gpu.begin_draw();
    gpu.fill_round_rect(0.0, 0.0, CANVAS_W, CANVAS_H, 0.0, Color::hex(0x0E1320, 1.0));
    ui.render(&mut gpu, &model);
    gpu.end_draw();
    let _ = gpu.save_offscreen_png(&out_dir.join("07_alerts.png"));

    // 8. Persian RTL Settings Tab
    model.settings.language = "fa".into();
    model.active_tab = TabId::Settings;
    ui.snap_immediate(&model);
    gpu.begin_draw();
    gpu.fill_round_rect(0.0, 0.0, CANVAS_W, CANVAS_H, 0.0, Color::hex(0x0E1320, 1.0));
    ui.render(&mut gpu, &model);
    gpu.end_draw();
    let _ = gpu.save_offscreen_png(&out_dir.join("08_persian_settings.png"));

    0
}
