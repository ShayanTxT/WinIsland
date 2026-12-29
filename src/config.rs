//! Persistent configuration, zero-dependency JSON codec, bilingual i18n,
//! Jalali date formatting, and Windows startup registry integration.

use std::fs;
use std::path::PathBuf;
use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE, REG_SZ, RegCloseKey, RegDeleteValueW,
    RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::core::{PCWSTR, w};

const APP_NAME: &str = "WinIsland";
const RUN_REG_SUBKEY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const RUN_VALUE_NAME: PCWSTR = w!("WinIsland");

#[derive(Debug, Clone, PartialEq)]
pub struct IslandSettings {
    pub style_mode: String,   // "pill" | "notch"
    pub theme_preset: String, // "adaptive" | "glass" | "obsidian"
    pub top_margin: i32,
    pub horizontal_offset: i32,
    pub monitor_index: usize,
    pub ui_scale: f32,
    pub language: String, // "en" | "fa"

    pub auto_hide_fullscreen: bool,
    pub hover_peek: bool,
    pub hover_controls: bool,
    pub hover_auto_expand: bool,
    pub scroll_volume: bool,
    pub show_idle_clock: bool,
    pub show_volume_osd: bool,
    pub show_lock_osd: bool,
    pub show_privacy_osd: bool,
    pub show_power_osd: bool,
    pub show_notifications: bool,
    pub ambient_glow: bool,
    pub start_with_windows: bool,

    pub quick_note: String,
    pub pomodoro_minutes: i32,
}

impl Default for IslandSettings {
    fn default() -> Self {
        Self {
            style_mode: "pill".into(),
            theme_preset: "adaptive".into(),
            top_margin: 10,
            horizontal_offset: 0,
            monitor_index: 0,
            ui_scale: 1.0,
            language: "en".into(),
            auto_hide_fullscreen: true,
            hover_peek: true,
            hover_controls: true,
            hover_auto_expand: false,
            scroll_volume: true,
            show_idle_clock: true,
            show_volume_osd: true,
            show_lock_osd: true,
            show_privacy_osd: true,
            show_power_osd: true,
            show_notifications: true,
            ambient_glow: true,
            start_with_windows: false,
            quick_note: String::new(),
            pomodoro_minutes: 25,
        }
    }
}

pub fn get_config_dir() -> PathBuf {
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("USERPROFILE").map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from("."));
    let dir = base.join(APP_NAME);
    let _ = fs::create_dir_all(&dir);
    dir
}

impl IslandSettings {
    pub fn load() -> Self {
        let path = get_config_dir().join("settings.json");
        let mut s = Self::default();
        if let Ok(text) = fs::read_to_string(&path) {
            s.apply_json(&text);
        }
        s.sanitize();
        s.start_with_windows = is_autostart_enabled();
        s
    }

    pub fn save(&self) {
        let path = get_config_dir().join("settings.json");
        let _ = fs::write(path, self.to_json());
    }

    pub fn sanitize(&mut self) {
        if self.style_mode != "notch" {
            self.style_mode = "pill".into();
        }
        if !matches!(self.theme_preset.as_str(), "adaptive" | "glass" | "obsidian") {
            self.theme_preset = "adaptive".into();
        }
        if self.language != "fa" {
            self.language = "en".into();
        }
        self.top_margin = self.top_margin.clamp(2, 28);
        self.horizontal_offset = self.horizontal_offset.clamp(-420, 420);
        self.ui_scale = self.ui_scale.clamp(0.85, 1.25);
        self.pomodoro_minutes = self.pomodoro_minutes.clamp(1, 180);
    }

    fn apply_json(&mut self, input: &str) {
        for (key, val) in parse_flat_json(input) {
            match key.as_str() {
                "style_mode" => {
                    if let JsonVal::Str(v) = val {
                        self.style_mode = v;
                    }
                }
                "theme_preset" => {
                    if let JsonVal::Str(v) = val {
                        self.theme_preset = v;
                    }
                }
                "top_margin" => {
                    if let JsonVal::Num(n) = val {
                        self.top_margin = n.round() as i32;
                    }
                }
                "horizontal_offset" => {
                    if let JsonVal::Num(n) = val {
                        self.horizontal_offset = n.round() as i32;
                    }
                }
                "monitor_index" => {
                    if let JsonVal::Num(n) = val {
                        self.monitor_index = n.max(0.0).round() as usize;
                    }
                }
                "ui_scale" => {
                    if let JsonVal::Num(n) = val {
                        self.ui_scale = n as f32;
                    }
                }
                "language" => {
                    if let JsonVal::Str(v) = val {
                        self.language = v;
                    }
                }
                "auto_hide_fullscreen" => {
                    if let JsonVal::Bool(b) = val {
                        self.auto_hide_fullscreen = b;
                    }
                }
                "hover_peek" => {
                    if let JsonVal::Bool(b) = val {
                        self.hover_peek = b;
                    }
                }
                "hover_controls" => {
                    if let JsonVal::Bool(b) = val {
                        self.hover_controls = b;
                    }
                }
                "hover_auto_expand" => {
                    if let JsonVal::Bool(b) = val {
                        self.hover_auto_expand = b;
                    }
                }
                "scroll_volume" => {
                    if let JsonVal::Bool(b) = val {
                        self.scroll_volume = b;
                    }
                }
                "show_idle_clock" => {
                    if let JsonVal::Bool(b) = val {
                        self.show_idle_clock = b;
                    }
                }
                "show_volume_osd" => {
                    if let JsonVal::Bool(b) = val {
                        self.show_volume_osd = b;
                    }
                }
                "show_lock_osd" => {
                    if let JsonVal::Bool(b) = val {
                        self.show_lock_osd = b;
                    }
                }
                "show_privacy_osd" => {
                    if let JsonVal::Bool(b) = val {
                        self.show_privacy_osd = b;
                    }
                }
                "show_power_osd" => {
                    if let JsonVal::Bool(b) = val {
                        self.show_power_osd = b;
                    }
                }
                "show_notifications" => {
                    if let JsonVal::Bool(b) = val {
                        self.show_notifications = b;
                    }
                }
                "ambient_glow" => {
                    if let JsonVal::Bool(b) = val {
                        self.ambient_glow = b;
                    }
                }
                "start_with_windows" => {
                    if let JsonVal::Bool(b) = val {
                        self.start_with_windows = b;
                    }
                }
                "quick_note" => {
                    if let JsonVal::Str(v) = val {
                        self.quick_note = v;
                    }
                }
                "pomodoro_minutes" => {
                    if let JsonVal::Num(n) = val {
                        self.pomodoro_minutes = n.round() as i32;
                    }
                }
                _ => {}
            }
        }
    }

    pub fn to_json(&self) -> String {
        format!(
            concat!(
                "{{\n",
                "  \"style_mode\": \"{}\",\n",
                "  \"theme_preset\": \"{}\",\n",
                "  \"top_margin\": {},\n",
                "  \"horizontal_offset\": {},\n",
                "  \"monitor_index\": {},\n",
                "  \"ui_scale\": {:.2},\n",
                "  \"language\": \"{}\",\n",
                "  \"auto_hide_fullscreen\": {},\n",
                "  \"hover_peek\": {},\n",
                "  \"hover_controls\": {},\n",
                "  \"hover_auto_expand\": {},\n",
                "  \"scroll_volume\": {},\n",
                "  \"show_idle_clock\": {},\n",
                "  \"show_volume_osd\": {},\n",
                "  \"show_lock_osd\": {},\n",
                "  \"show_privacy_osd\": {},\n",
                "  \"show_power_osd\": {},\n",
                "  \"show_notifications\": {},\n",
                "  \"ambient_glow\": {},\n",
                "  \"start_with_windows\": {},\n",
                "  \"quick_note\": \"{}\",\n",
                "  \"pomodoro_minutes\": {}\n",
                "}}\n"
            ),
            escape_json(&self.style_mode),
            escape_json(&self.theme_preset),
            self.top_margin,
            self.horizontal_offset,
            self.monitor_index,
            self.ui_scale,
            escape_json(&self.language),
            self.auto_hide_fullscreen,
            self.hover_peek,
            self.hover_controls,
            self.hover_auto_expand,
            self.scroll_volume,
            self.show_idle_clock,
            self.show_volume_osd,
            self.show_lock_osd,
            self.show_privacy_osd,
            self.show_power_osd,
            self.show_notifications,
            self.ambient_glow,
            self.start_with_windows,
            escape_json(&self.quick_note),
            self.pomodoro_minutes,
        )
    }
}

fn escape_json(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out
}

#[derive(Debug)]
enum JsonVal {
    Str(String),
    Bool(bool),
    Num(f64),
}

fn parse_flat_json(src: &str) -> Vec<(String, JsonVal)> {
    let mut out = Vec::new();
    let chars: Vec<char> = src.chars().collect();
    let mut i = 0;

    fn skip_ws(c: &[char], i: &mut usize) {
        while *i < c.len() && (c[*i].is_whitespace() || c[*i] == ',') {
            *i += 1;
        }
    }

    fn parse_str(c: &[char], i: &mut usize) -> Option<String> {
        if *i >= c.len() || c[*i] != '"' {
            return None;
        }
        *i += 1;
        let mut s = String::new();
        while *i < c.len() {
            let ch = c[*i];
            *i += 1;
            if ch == '"' {
                return Some(s);
            }
            if ch == '\\' && *i < c.len() {
                let esc = c[*i];
                *i += 1;
                match esc {
                    '"' => s.push('"'),
                    '\\' => s.push('\\'),
                    '/' => s.push('/'),
                    'n' => s.push('\n'),
                    'r' => s.push('\r'),
                    't' => s.push('\t'),
                    'b' => s.push('\x08'),
                    'f' => s.push('\x0c'),
                    'u' if *i + 4 <= c.len() => {
                        let hex: String = c[*i..*i + 4].iter().collect();
                        if let Ok(code) = u16::from_str_radix(&hex, 16)
                            && let Some(uc) = char::from_u32(code as u32)
                        {
                            s.push(uc);
                        }
                        *i += 4;
                    }
                    other => s.push(other),
                }
            } else {
                s.push(ch);
            }
        }
        None
    }

    while i < chars.len() && chars[i] != '{' {
        i += 1;
    }
    if i < chars.len() {
        i += 1;
    }

    while i < chars.len() {
        skip_ws(&chars, &mut i);
        if i >= chars.len() || chars[i] == '}' {
            break;
        }
        let Some(key) = parse_str(&chars, &mut i) else {
            break;
        };
        while i < chars.len() && chars[i].is_whitespace() {
            i += 1;
        }
        if i >= chars.len() || chars[i] != ':' {
            break;
        }
        i += 1;
        while i < chars.len() && chars[i].is_whitespace() {
            i += 1;
        }
        if i >= chars.len() {
            break;
        }
        if chars[i] == '"' {
            if let Some(v) = parse_str(&chars, &mut i) {
                out.push((key, JsonVal::Str(v)));
            }
        } else {
            let start = i;
            while i < chars.len()
                && !matches!(chars[i], ',' | '}' | '\n' | '\r')
                && !chars[i].is_whitespace()
            {
                i += 1;
            }
            let tok: String = chars[start..i].iter().collect();
            if tok == "true" {
                out.push((key, JsonVal::Bool(true)));
            } else if tok == "false" {
                out.push((key, JsonVal::Bool(false)));
            } else if let Ok(n) = tok.parse::<f64>() {
                out.push((key, JsonVal::Num(n)));
            }
        }
    }
    out
}

pub fn is_autostart_enabled() -> bool {
    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, RUN_REG_SUBKEY, Some(0), KEY_READ, &mut hkey)
            != ERROR_SUCCESS
        {
            return false;
        }
        let ok = RegQueryValueExW(hkey, RUN_VALUE_NAME, None, None, None, None) == ERROR_SUCCESS;
        let _ = RegCloseKey(hkey);
        ok
    }
}

pub fn set_autostart_enabled(enabled: bool) -> bool {
    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            RUN_REG_SUBKEY,
            Some(0),
            KEY_SET_VALUE,
            &mut hkey,
        ) != ERROR_SUCCESS
        {
            return false;
        }
        let ok = if enabled {
            let exe = std::env::current_exe()
                .map(|p| format!("\"{}\"", p.display()))
                .unwrap_or_default();
            let wide: Vec<u16> = exe.encode_utf16().chain(std::iter::once(0)).collect();
            let bytes = std::slice::from_raw_parts(wide.as_ptr() as *const u8, wide.len() * 2);
            RegSetValueExW(hkey, RUN_VALUE_NAME, Some(0), REG_SZ, Some(bytes)) == ERROR_SUCCESS
        } else {
            let st = RegDeleteValueW(hkey, RUN_VALUE_NAME);
            st == ERROR_SUCCESS || st.0 == 2 // ERROR_FILE_NOT_FOUND
        };
        let _ = RegCloseKey(hkey);
        ok
    }
}

pub fn gregorian_to_jalali(gy: i32, gm: i32, gd: i32) -> (i32, i32, i32) {
    const G_D_M: [i32; 12] = [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334];
    let gy2 = if gm > 2 { gy + 1 } else { gy };
    let mut days = 355666
        + (365 * gy)
        + ((gy2 + 3) / 4)
        - ((gy2 + 99) / 100)
        + ((gy2 + 399) / 400)
        + gd
        + G_D_M[(gm - 1).clamp(0, 11) as usize];
    let mut jy = -1595 + (33 * (days / 12053));
    days %= 12053;
    jy += 4 * (days / 1461);
    days %= 1461;
    if days > 365 {
        jy += (days - 1) / 365;
        days = (days - 1) % 365;
    }
    let (jm, jd) = if days < 186 {
        (1 + (days / 31), 1 + (days % 31))
    } else {
        (7 + ((days - 186) / 30), 1 + ((days - 186) % 30))
    };
    (jy, jm, jd)
}

const JALALI_MONTHS: [&str; 12] = [
    "فروردین",
    "اردیبهشت",
    "خرداد",
    "تیر",
    "مرداد",
    "شهریور",
    "مهر",
    "آبان",
    "آذر",
    "دی",
    "بهمن",
    "اسفند",
];

const EN_MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

pub fn local_clock_hh_mm() -> String {
    let st = unsafe { GetLocalTime() };
    format!("{:02}:{:02}", st.wHour, st.wMinute)
}

pub fn formatted_today(lang: &str) -> String {
    let st = unsafe { GetLocalTime() };
    if lang == "fa" {
        let (_, jm, jd) = gregorian_to_jalali(st.wYear as i32, st.wMonth as i32, st.wDay as i32);
        let m_name = JALALI_MONTHS
            .get((jm - 1).clamp(0, 11) as usize)
            .copied()
            .unwrap_or("");
        format!("{jd} {m_name} • {:02}:{:02}", st.wHour, st.wMinute)
    } else {
        let m_name = EN_MONTHS
            .get((st.wMonth as usize).saturating_sub(1).min(11))
            .copied()
            .unwrap_or("");
        format!("{m_name} {:02} • {:02}:{:02}", st.wDay, st.wHour, st.wMinute)
    }
}

pub fn tr(lang: &str, key: &str) -> &'static str {
    if lang == "fa" {
        match key {
            "tab_media" => "رسانه",
            "tab_mixer" => "میکسر",
            "tab_timer" => "تمرکز",
            "tab_shelf" => "فایل",
            "tab_clip" => "کلیپ‌بورد",
            "tab_system" => "سیستم",
            "tab_alerts" => "اعلان",
            "tab_settings" => "تنظیمات",
            "no_media" => "در حال حاضر چیزی پخش نمی‌شود",
            "no_media_sub" => "در اسپاتیفای، مرورگر یا تلگرام پخش کنید",
            "drop_hint" => "قفسه موقت جابه‌جایی فایل",
            "drop_sub" => "فایل‌ها را اینجا بکشید یا + را بزنید",
            "drag_all" => "کشیدن همه",
            "zip_all" => "زیپ",
            "clear_all" => "پاک",
            "copy_paths" => "کپی مسیر",
            "timer_ready" => "تایمر تمرکز",
            "timer_mode" => "تایمر",
            "stopwatch" => "کرنومتر",
            "start" => "شروع",
            "pause" => "توقف",
            "resume" => "ادامه",
            "reset" => "ریست",
            "timer_done" => "زمان تایمر تمام شد",
            "volume" => "صدا",
            "muted" => "بی‌صدا",
            "caps_on" => "CAPS LOCK روشن",
            "caps_off" => "CAPS LOCK خاموش",
            "num_on" => "NUM LOCK روشن",
            "num_off" => "NUM LOCK خاموش",
            "mic_active" => "میکروفون فعال شد",
            "cam_active" => "وب‌کم فعال شد",
            "ac_plugged" => "شارژر متصل شد",
            "ac_unplugged" => "حالت باتری",
            "notifications" => "اعلان‌های اخیر",
            "no_notifs" => "اعلان جدیدی وجود ندارد",
            "no_audio_apps" => "هیچ برنامه صوتی فعالی نیست",
            "output_device" => "خروجی صدا",
            "no_clipboard" => "هر متنی کپی کنید اینجا ذخیره می‌شود",
            "copied" => "کپی شد ✓",
            "style_pill" => "کپسول",
            "style_notch" => "ناچ",
            "theme_adaptive" => "تطبیقی",
            "theme_glass" => "شیشه‌ای",
            "theme_obsidian" => "تاریک OLED",
            "fullscreen_hide" => "مخفی در تمام‌صفحه",
            "show_osd" => "نمایش صدا و کلیدها",
            "show_notifs" => "اعلان‌های زنده",
            "ambient_glow" => "درخشش کاور آلبوم",
            "hover_controls" => "کنترل سریع با هاور",
            "hover_expand" => "باز شدن خودکار با هاور",
            "privacy_osd" => "هشدار میکروفون و دوربین",
            "power_osd" => "هشدار شارژ و باتری",
            "autostart" => "اجرا همراه با ویندوز",
            "scale" => "مقیاس",
            "top_margin" => "فاصله از بالا",
            "h_offset" => "جابه‌جایی افقی",
            "quick_note" => "یادداشت یا ماشین‌حساب (= 125 * 4.5)...",
            "cpu" => "پردازنده",
            "ram" => "حافظه رم",
            "gpu" => "گرافیک",
            "net" => "شبکه",
            "battery" => "باتری",
            "notif_denied" => "دسترسی اعلان ویندوز محدود است — باز کردن تنظیمات",
            "focus_app" => "باز کردن برنامه",
            _ => tr("en", key),
        }
    } else {
        match key {
            "tab_media" => "Media",
            "tab_mixer" => "Mixer",
            "tab_timer" => "Focus",
            "tab_shelf" => "Shelf",
            "tab_clip" => "Clipboard",
            "tab_system" => "System",
            "tab_alerts" => "Alerts",
            "tab_settings" => "Settings",
            "no_media" => "Nothing Playing",
            "no_media_sub" => "Play music or video in Spotify, Chrome, or Telegram",
            "drop_hint" => "Stage & transfer files",
            "drop_sub" => "Drop files onto the Island or click + to stage",
            "drag_all" => "Drag All",
            "zip_all" => "Zip",
            "clear_all" => "Clear",
            "copy_paths" => "Copy Paths",
            "timer_ready" => "Focus Timer",
            "timer_mode" => "Timer",
            "stopwatch" => "Stopwatch",
            "start" => "Start",
            "pause" => "Pause",
            "resume" => "Resume",
            "reset" => "Reset",
            "timer_done" => "Timer Finished",
            "volume" => "Volume",
            "muted" => "Muted",
            "caps_on" => "CAPS LOCK ON",
            "caps_off" => "CAPS LOCK OFF",
            "num_on" => "NUM LOCK ON",
            "num_off" => "NUM LOCK OFF",
            "mic_active" => "Microphone Active",
            "cam_active" => "Camera Active",
            "ac_plugged" => "Charger Connected",
            "ac_unplugged" => "On Battery",
            "notifications" => "Recent Notifications",
            "no_notifs" => "No recent notifications",
            "no_audio_apps" => "No active app audio streams",
            "output_device" => "Audio Output",
            "no_clipboard" => "Copy text anywhere to capture history",
            "copied" => "Copied ✓",
            "style_pill" => "Pill",
            "style_notch" => "Notch",
            "theme_adaptive" => "Adaptive",
            "theme_glass" => "Glass",
            "theme_obsidian" => "OLED",
            "fullscreen_hide" => "Hide in Fullscreen",
            "show_osd" => "Volume & Key OSD",
            "show_notifs" => "Live Notifications",
            "ambient_glow" => "Album Ambient Glow",
            "hover_controls" => "Hover Mini-Controls",
            "hover_expand" => "Expand on Hover",
            "privacy_osd" => "Mic & Cam Privacy",
            "power_osd" => "Charger & Power OSD",
            "autostart" => "Start with Windows",
            "scale" => "Scale",
            "top_margin" => "Top Gap",
            "h_offset" => "Offset X",
            "quick_note" => "Quick note or math (= 125 * 4.5)...",
            "cpu" => "CPU",
            "ram" => "RAM",
            "gpu" => "GPU",
            "net" => "NET",
            "battery" => "Power",
            "notif_denied" => "Notification access disabled — open Windows Settings",
            "focus_app" => "Open Player",
            _ => "",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_json_and_jalali() {
        let mut s = IslandSettings::default();
        s.style_mode = "notch".into();
        s.theme_preset = "glass".into();
        s.language = "fa".into();
        s.quick_note = "تست \"نقل‌قول\"\nخط دوم".into();
        let dumped = s.to_json();
        let mut parsed = IslandSettings::default();
        parsed.apply_json(&dumped);
        assert_eq!(parsed.style_mode, "notch");
        assert_eq!(parsed.theme_preset, "glass");
        assert_eq!(parsed.language, "fa");
        assert_eq!(parsed.quick_note, s.quick_note);

        // 2026-03-21 == 1405-01-01 (Nowruz 1405)
        assert_eq!(gregorian_to_jalali(2026, 3, 21), (1405, 1, 1));
    }
}
