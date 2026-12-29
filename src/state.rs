//! Central thread-safe snapshot state and UI <-> worker messaging types.

use crate::config::IslandSettings;
use crate::math::{Color, fmt_timer_mm_ss};
use std::path::PathBuf;
use std::time::Instant;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TabId {
    Media,
    Mixer,
    Focus,
    Shelf,
    Clip,
    System,
    Alerts,
    Settings,
}

impl TabId {
    pub const ALL: [TabId; 8] = [
        TabId::Media,
        TabId::Mixer,
        TabId::Focus,
        TabId::Shelf,
        TabId::Clip,
        TabId::System,
        TabId::Alerts,
        TabId::Settings,
    ];

    pub fn from_str(s: &str) -> Self {
        match s {
            "mixer" => TabId::Mixer,
            "timer" | "focus" => TabId::Focus,
            "shelf" => TabId::Shelf,
            "clip" => TabId::Clip,
            "system" => TabId::System,
            "alerts" => TabId::Alerts,
            "settings" => TabId::Settings,
            _ => TabId::Media,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            TabId::Media => "tab_media",
            TabId::Mixer => "tab_mixer",
            TabId::Focus => "tab_timer",
            TabId::Shelf => "tab_shelf",
            TabId::Clip => "tab_clip",
            TabId::System => "tab_system",
            TabId::Alerts => "tab_alerts",
            TabId::Settings => "tab_settings",
        }
    }
}

#[derive(Debug, Clone)]
pub struct MediaSessionInfo {
    pub app: String,
    pub app_id: String,
}

#[derive(Debug, Clone)]
pub struct MediaState {
    pub active: bool,
    pub app: String,
    pub app_id: String,
    pub title: String,
    pub artist: String,
    pub status: String,
    pub end_sec: f64,
    pub pos_sec: f64,
    pub updated_at: Instant,
    pub can_next: bool,
    pub can_prev: bool,
    pub can_seek: bool,
    pub thumb_key: String,
    pub thumb_bytes: Option<Vec<u8>>,
    pub accent: Color,
    pub sessions: Vec<MediaSessionInfo>,
}

impl Default for MediaState {
    fn default() -> Self {
        Self {
            active: false,
            app: String::new(),
            app_id: String::new(),
            title: String::new(),
            artist: String::new(),
            status: "Closed".into(),
            end_sec: 0.0,
            pos_sec: 0.0,
            updated_at: Instant::now(),
            can_next: false,
            can_prev: false,
            can_seek: false,
            thumb_key: String::new(),
            thumb_bytes: None,
            accent: Color::hex(0x7C5CFF, 1.0),
            sessions: Vec::new(),
        }
    }
}

impl MediaState {
    pub fn is_playing(&self) -> bool {
        self.active && self.status == "Playing"
    }

    pub fn estimated_position(&self) -> f64 {
        if !self.active {
            return 0.0;
        }
        let mut pos = self.pos_sec;
        if self.is_playing() {
            pos += self.updated_at.elapsed().as_secs_f64();
        }
        if self.end_sec > 0.0 {
            pos.clamp(0.0, self.end_sec)
        } else {
            pos.max(0.0)
        }
    }
}

#[derive(Debug, Clone)]
pub struct AudioDeviceInfo {
    pub id: String,
    pub name: String,
    pub is_default: bool,
}

#[derive(Debug, Clone)]
pub struct AppAudioSession {
    pub pid: u32,
    pub name: String,
    pub volume: f32,
    pub muted: bool,
    pub peak: f32,
}

#[derive(Debug, Clone)]
pub struct AudioSnapshot {
    pub volume: f32,
    pub muted: bool,
    pub peak: f32,
    pub device_name: String,
    pub available: bool,
    pub devices: Vec<AudioDeviceInfo>,
    pub app_sessions: Vec<AppAudioSession>,
}

impl Default for AudioSnapshot {
    fn default() -> Self {
        Self {
            volume: 0.5,
            muted: false,
            peak: 0.0,
            device_name: "Speakers".into(),
            available: true,
            devices: Vec::new(),
            app_sessions: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct SystemStats {
    pub cpu_pct: f32,
    pub ram_pct: f32,
    pub ram_used_gb: f32,
    pub ram_total_gb: f32,
    pub net_down_kbps: f64,
    pub net_up_kbps: f64,
    pub gpu_pct: Option<f32>,
    pub gpu_temp: Option<i32>,
    pub gpu_vram_pct: Option<f32>,
    pub battery_pct: Option<u8>,
    pub battery_plugged: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PrivacyStatus {
    pub mic_apps: Vec<String>,
    pub cam_apps: Vec<String>,
}

impl PrivacyStatus {
    pub fn mic_active(&self) -> bool {
        !self.mic_apps.is_empty()
    }
    pub fn cam_active(&self) -> bool {
        !self.cam_apps.is_empty()
    }
}

#[derive(Debug, Clone)]
pub struct ToastItem {
    pub id: u32,
    pub app: String,
    pub title: String,
    pub body: String,
    pub ts_ms: i64,
}

#[derive(Debug, Clone)]
pub struct ClipItem {
    pub id: u64,
    pub text: String,
    pub time_str: String,
    pub pinned: bool,
}

#[derive(Debug, Clone)]
pub struct ShelfItem {
    pub path: PathBuf,
    pub name: String,
    pub size_text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimerMode {
    Countdown,
    Stopwatch,
}

#[derive(Debug, Clone)]
pub struct TimerSnapshot {
    pub mode: TimerMode,
    pub active: bool,
    pub running: bool,
    pub total_sec: f64,
    pub remaining_sec: f64,
    pub elapsed_sec: f64,
}

impl TimerSnapshot {
    pub fn new(default_minutes: i32) -> Self {
        let secs = (default_minutes.max(1) as f64) * 60.0;
        Self {
            mode: TimerMode::Countdown,
            active: false,
            running: false,
            total_sec: secs,
            remaining_sec: secs,
            elapsed_sec: 0.0,
        }
    }

    pub fn progress(&self) -> f32 {
        match self.mode {
            TimerMode::Stopwatch => ((self.elapsed_sec % 60.0) / 60.0) as f32,
            TimerMode::Countdown => {
                if self.total_sec <= 0.0 {
                    0.0
                } else {
                    (1.0 - (self.remaining_sec / self.total_sec)).clamp(0.0, 1.0) as f32
                }
            }
        }
    }

    pub fn formatted(&self) -> String {
        let secs = match self.mode {
            TimerMode::Stopwatch => self.elapsed_sec,
            TimerMode::Countdown => self.remaining_sec,
        };
        fmt_timer_mm_ss(secs)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OsdKind {
    None,
    Volume,
    Lock,
    Privacy,
    Power,
    TimerDone,
    Notif,
}

#[derive(Debug, Clone)]
pub struct OsdState {
    pub kind: OsdKind,
    pub title: String,
    pub body: String,
    pub app: String,
    pub value: f32,
    pub flag: bool,
    pub expires_at: Option<Instant>,
}

impl Default for OsdState {
    fn default() -> Self {
        Self {
            kind: OsdKind::None,
            title: String::new(),
            body: String::new(),
            app: String::new(),
            value: 0.0,
            flag: false,
            expires_at: None,
        }
    }
}

#[derive(Debug, Clone)]
pub enum WorkerEvent {
    MediaUpdated(MediaState),
    AudioUpdated(AudioSnapshot),
    VolumeChanged { volume: f32, muted: bool },
    SystemStatsUpdated(SystemStats),
    LockKeyToggled { which: &'static str, is_on: bool },
    PowerChanged { plugged: bool, pct: Option<u8> },
    PrivacyUpdated(PrivacyStatus),
    PrivacyAlert { kind: &'static str, app: String },
    NotificationsUpdated { items: Vec<ToastItem>, access: String },
    NewNotification(ToastItem),
    IpcToggle,
    IpcExpand(Option<String>),
    IpcQuit,
}

#[derive(Debug, Clone)]
pub enum MediaCmd {
    Toggle,
    Next,
    Prev,
    Seek(f64),
    SelectSession(String),
}

#[derive(Debug, Clone)]
pub enum AudioCmd {
    SetMasterVolume(f32),
    ToggleMasterMute,
    SetAppVolume(u32, f32),
    ToggleAppMute(u32),
    SetDefaultDevice(String),
}

pub struct AppModel {
    pub settings: IslandSettings,
    pub expanded: bool,
    pub active_tab: TabId,
    pub fullscreen_hidden: bool,
    pub manual_hidden: bool,
    pub monitor_count: usize,

    pub media: MediaState,
    pub audio: AudioSnapshot,
    pub opt_vol_until: Option<Instant>,
    pub opt_seek_until: Option<Instant>,
    pub opt_app_vol_until: std::collections::HashMap<u32, Instant>,

    pub spectrum: [f32; 9],
    pub sys: SystemStats,
    pub privacy: PrivacyStatus,
    pub timer: TimerSnapshot,
    pub notifs: Vec<ToastItem>,
    pub notif_access: String,
    pub clips: Vec<ClipItem>,
    pub shelf: Vec<ShelfItem>,
    pub osd: OsdState,

    pub note_text: String,
    pub note_cursor: usize,
    pub note_focused: bool,
    pub calc_result: String,
    pub just_copied_until: Option<Instant>,

    pub art_revision: u64,
}

impl AppModel {
    pub fn new(settings: IslandSettings) -> Self {
        let timer = TimerSnapshot::new(settings.pomodoro_minutes);
        let note_text = settings.quick_note.clone();
        let note_cursor = note_text.chars().count();
        let calc_result = crate::math::eval_math(&note_text);
        Self {
            settings,
            expanded: false,
            active_tab: TabId::Media,
            fullscreen_hidden: false,
            manual_hidden: false,
            monitor_count: 1,
            media: MediaState::default(),
            audio: AudioSnapshot::default(),
            opt_vol_until: None,
            opt_seek_until: None,
            opt_app_vol_until: std::collections::HashMap::new(),
            spectrum: [0.14; 9],
            sys: SystemStats::default(),
            privacy: PrivacyStatus::default(),
            timer,
            notifs: Vec::new(),
            notif_access: "Allowed".into(),
            clips: Vec::new(),
            shelf: Vec::new(),
            osd: OsdState::default(),
            note_text,
            note_cursor,
            note_focused: false,
            calc_result,
            just_copied_until: None,
            art_revision: 0,
        }
    }
}
