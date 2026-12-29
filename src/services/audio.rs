//! Native Windows Core Audio master/app mixer, output switcher, and real-time peak spectrum.

use crate::state::{AppAudioSession, AudioCmd, AudioDeviceInfo, AudioSnapshot, WorkerEvent};
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender};
use std::time::{Duration, Instant};
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Foundation::{CloseHandle, PROPERTYKEY};
use windows::Win32::Media::Audio::Endpoints::{IAudioEndpointVolume, IAudioMeterInformation};
use windows::Win32::Media::Audio::{
    DEVICE_STATE_ACTIVE, ERole, IAudioSessionControl2, IAudioSessionManager2,
    IMMDevice, IMMDeviceEnumerator, ISimpleAudioVolume, MMDeviceEnumerator, eCommunications,
    eConsole, eMultimedia, eRender,
};
use windows::Win32::System::Com::StructuredStorage::{PROPVARIANT, PropVariantClear};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
    CoUninitialize, STGM_READ,
};
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
use windows::core::{GUID, HRESULT, Interface, PCWSTR, PWSTR};

const CLSID_POLICY_CONFIG: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);

#[windows::core::interface("f8679f50-850a-41cf-9c72-430f290290c8")]
unsafe trait IPolicyConfig: windows::core::IUnknown {
    unsafe fn get_mix_format(&self, dev: PCWSTR, fmt: *mut *mut core::ffi::c_void) -> HRESULT;
    unsafe fn get_device_format(
        &self,
        dev: PCWSTR,
        default: i32,
        fmt: *mut *mut core::ffi::c_void,
    ) -> HRESULT;
    unsafe fn reset_device_format(&self, dev: PCWSTR) -> HRESULT;
    unsafe fn set_device_format(
        &self,
        dev: PCWSTR,
        efmt: *const core::ffi::c_void,
        mfmt: *const core::ffi::c_void,
    ) -> HRESULT;
    unsafe fn get_processing_period(
        &self,
        dev: PCWSTR,
        default: i32,
        p1: *mut i64,
        p2: *mut i64,
    ) -> HRESULT;
    unsafe fn set_processing_period(&self, dev: PCWSTR, p1: *const i64) -> HRESULT;
    unsafe fn get_share_mode(&self, dev: PCWSTR, mode: *mut core::ffi::c_void) -> HRESULT;
    unsafe fn set_share_mode(&self, dev: PCWSTR, mode: *const core::ffi::c_void) -> HRESULT;
    unsafe fn get_property_value(
        &self,
        dev: PCWSTR,
        b_fx: i32,
        key: *const PROPERTYKEY,
        pv: *mut PROPVARIANT,
    ) -> HRESULT;
    unsafe fn set_property_value(
        &self,
        dev: PCWSTR,
        b_fx: i32,
        key: *const PROPERTYKEY,
        pv: *const PROPVARIANT,
    ) -> HRESULT;
    unsafe fn set_default_endpoint(&self, dev: PCWSTR, role: ERole) -> HRESULT;
}

unsafe fn pwstr_to_string(p: PWSTR) -> String {
    if p.is_null() {
        return String::new();
    }
    let mut len = 0usize;
    unsafe {
        while *p.0.add(len) != 0 && len < 512 {
            len += 1;
        }
        String::from_utf16_lossy(std::slice::from_raw_parts(p.0, len))
    }
}

unsafe fn device_id(dev: &IMMDevice) -> String {
    unsafe {
        let Ok(id_pw) = dev.GetId() else {
            return String::new();
        };
        let s = pwstr_to_string(id_pw);
        CoTaskMemFree(Some(id_pw.0 as *const core::ffi::c_void));
        s
    }
}

unsafe fn device_friendly_name(dev: &IMMDevice) -> String {
    unsafe {
        let Ok(store): Result<IPropertyStore, _> = dev.OpenPropertyStore(STGM_READ) else {
            return "Speakers".into();
        };
        let Ok(mut pv) = store.GetValue(&PKEY_Device_FriendlyName) else {
            return "Speakers".into();
        };
        let mut out = String::new();
        if pv.Anonymous.Anonymous.vt == windows::Win32::System::Variant::VT_LPWSTR {
            let p = pv.Anonymous.Anonymous.Anonymous.pwszVal;
            out = pwstr_to_string(p);
        }
        let _ = PropVariantClear(&mut pv);
        if out.is_empty() {
            "Speakers".into()
        } else {
            out
        }
    }
}

fn process_name_only(pid: u32) -> String {
    if pid == 0 {
        return String::new();
    }
    unsafe {
        let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return String::new();
        };
        let mut buf = [0u16; 520];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            h,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        )
        .is_ok();
        let _ = CloseHandle(h);
        if !ok || len == 0 {
            return String::new();
        }
        let full = String::from_utf16_lossy(&buf[..len as usize]);
        let file = full.rsplit('\\').next().unwrap_or(&full);
        if file.len() > 4 && file[file.len() - 4..].eq_ignore_ascii_case(".exe") {
            file[..file.len() - 4].to_string()
        } else {
            file.to_string()
        }
    }
}

fn enum_output_devices(enumerator: &IMMDeviceEnumerator, default_id: &str) -> Vec<AudioDeviceInfo> {
    let mut out = Vec::new();
    unsafe {
        let Ok(col) = enumerator.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE) else {
            return out;
        };
        let Ok(cnt) = col.GetCount() else {
            return out;
        };
        for i in 0..cnt {
            if let Ok(dev) = col.Item(i) {
                let id = device_id(&dev);
                let name = device_friendly_name(&dev);
                let is_default = !default_id.is_empty() && id == default_id;
                out.push(AudioDeviceInfo {
                    id,
                    name,
                    is_default,
                });
            }
        }
    }
    out
}

fn set_default_audio_device(dev_id: &str) -> bool {
    let wide: Vec<u16> = dev_id.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let Ok(pc): Result<IPolicyConfig, _> = CoCreateInstance(&CLSID_POLICY_CONFIG, None, CLSCTX_ALL)
        else {
            return false;
        };
        let hr1 = pc.set_default_endpoint(PCWSTR(wide.as_ptr()), eConsole);
        let _ = pc.set_default_endpoint(PCWSTR(wide.as_ptr()), eMultimedia);
        let _ = pc.set_default_endpoint(PCWSTR(wide.as_ptr()), eCommunications);
        hr1.is_ok()
    }
}

fn poll_app_sessions(dev: &IMMDevice) -> Vec<AppAudioSession> {
    let mut merged: HashMap<u32, AppAudioSession> = HashMap::new();
    unsafe {
        let Ok(mgr): Result<IAudioSessionManager2, _> = dev.Activate(CLSCTX_ALL, None) else {
            return Vec::new();
        };
        let Ok(seq) = mgr.GetSessionEnumerator() else {
            return Vec::new();
        };
        let Ok(count) = seq.GetCount() else {
            return Vec::new();
        };
        for i in 0..count {
            let Ok(ctrl) = seq.GetSession(i) else {
                continue;
            };
            let Ok(ctrl2): Result<IAudioSessionControl2, _> = ctrl.cast() else {
                continue;
            };
            let Ok(pid) = ctrl2.GetProcessId() else {
                continue;
            };
            if pid == 0 {
                continue;
            }
            let name = process_name_only(pid);
            if name.is_empty() {
                continue;
            }
            let Ok(vol_ctl): Result<ISimpleAudioVolume, _> = ctrl.cast() else {
                continue;
            };
            let vol = vol_ctl.GetMasterVolume().unwrap_or(1.0);
            let muted = vol_ctl.GetMute().map(|b| b.as_bool()).unwrap_or(false);
            let peak = ctrl
                .cast::<IAudioMeterInformation>()
                .and_then(|m| m.GetPeakValue())
                .unwrap_or(0.0)
                .clamp(0.0, 1.0);

            match merged.get_mut(&pid) {
                Some(prev) if peak > prev.peak => {
                    prev.peak = peak;
                    prev.volume = vol;
                    prev.muted = muted;
                }
                None => {
                    merged.insert(
                        pid,
                        AppAudioSession {
                            pid,
                            name,
                            volume: vol,
                            muted,
                            peak,
                        },
                    );
                }
                _ => {}
            }
        }
    }
    let mut items: Vec<AppAudioSession> = merged.into_values().collect();
    items.sort_by(|a, b| {
        a.name
            .to_ascii_lowercase()
            .cmp(&b.name.to_ascii_lowercase())
            .then_with(|| a.pid.cmp(&b.pid))
    });
    items
}

fn apply_app_cmd(dev: &IMMDevice, pid: u32, vol_set: Option<f32>, toggle_mute: bool) {
    unsafe {
        let Ok(mgr): Result<IAudioSessionManager2, _> = dev.Activate(CLSCTX_ALL, None) else {
            return;
        };
        let Ok(seq) = mgr.GetSessionEnumerator() else {
            return;
        };
        let Ok(count) = seq.GetCount() else {
            return;
        };
        for i in 0..count {
            let Ok(ctrl) = seq.GetSession(i) else {
                continue;
            };
            let Ok(ctrl2): Result<IAudioSessionControl2, _> = ctrl.cast() else {
                continue;
            };
            let Ok(spid) = ctrl2.GetProcessId() else {
                continue;
            };
            if spid != pid {
                continue;
            }
            if let Ok(vol_ctl) = ctrl.cast::<ISimpleAudioVolume>() {
                if let Some(v) = vol_set {
                    let _ = vol_ctl.SetMasterVolume(v.clamp(0.0, 1.0), std::ptr::null());
                    if v > 0.005 && vol_ctl.GetMute().map(|b| b.as_bool()).unwrap_or(false) {
                        let _ = vol_ctl.SetMute(false, std::ptr::null());
                    }
                }
                if toggle_mute {
                    let cur = vol_ctl.GetMute().map(|b| b.as_bool()).unwrap_or(false);
                    let _ = vol_ctl.SetMute(!cur, std::ptr::null());
                }
            }
        }
    }
}

pub fn spawn_audio_worker(
    running: Arc<AtomicBool>,
    cmd_rx: Receiver<AudioCmd>,
    tx: Sender<WorkerEvent>,
    on_wake: impl Fn() + Send + Sync + 'static,
) {
    std::thread::Builder::new()
        .name("winisland-audio".into())
        .spawn(move || {
            unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            }
            let mut enumerator: Option<IMMDeviceEnumerator> = unsafe {
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()
            };
            let mut cur_dev: Option<IMMDevice> = None;
            let mut ep_vol: Option<IAudioEndpointVolume> = None;
            let mut ep_meter: Option<IAudioMeterInformation> = None;
            let mut dev_id = String::new();
            let mut dev_name = String::from("Speakers");
            let mut cached_devices: Vec<AudioDeviceInfo> = Vec::new();
            let mut cached_apps: Vec<AppAudioSession> = Vec::new();

            let mut last_dev_refresh = Instant::now() - Duration::from_secs(10);
            let mut last_apps_refresh = Instant::now() - Duration::from_secs(10);
            let mut prev_vol: Option<f32> = None;
            let mut prev_mute: Option<bool> = None;

            while running.load(Ordering::Relaxed) {
                let now = Instant::now();

                let mut force_dev_refresh = false;
                let mut pending_master_vol: Option<f32> = None;
                let mut pending_master_mute = false;
                let mut pending_app_vols: HashMap<u32, f32> = HashMap::new();
                let mut pending_app_mutes: Vec<u32> = Vec::new();

                while let Ok(cmd) = cmd_rx.try_recv() {
                    match cmd {
                        AudioCmd::SetMasterVolume(v) => pending_master_vol = Some(v.clamp(0.0, 1.0)),
                        AudioCmd::ToggleMasterMute => {
                            pending_master_vol = None;
                            pending_master_mute = true;
                        }
                        AudioCmd::SetAppVolume(pid, v) => {
                            pending_app_vols.insert(pid, v.clamp(0.0, 1.0));
                        }
                        AudioCmd::ToggleAppMute(pid) => {
                            pending_app_vols.remove(&pid);
                            pending_app_mutes.push(pid);
                        }
                        AudioCmd::SetDefaultDevice(id) => {
                            if set_default_audio_device(&id) {
                                force_dev_refresh = true;
                                dev_id.clear();
                            }
                        }
                    }
                }

                if enumerator.is_none() {
                    enumerator = unsafe {
                        CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()
                    };
                }

                if force_dev_refresh
                    || ep_vol.is_none()
                    || now.duration_since(last_dev_refresh) >= Duration::from_secs(3)
                {
                    last_dev_refresh = now;
                    if let Some(ref en) = enumerator {
                        unsafe {
                            match en.GetDefaultAudioEndpoint(eRender, eConsole) {
                                Ok(dev) => {
                                    let new_id = device_id(&dev);
                                    if ep_vol.is_none() || new_id != dev_id {
                                        dev_id = new_id;
                                        dev_name = device_friendly_name(&dev);
                                        ep_vol = dev.Activate(CLSCTX_ALL, None).ok();
                                        ep_meter = dev.Activate(CLSCTX_ALL, None).ok();
                                        cur_dev = Some(dev);
                                    }
                                    cached_devices = enum_output_devices(en, &dev_id);
                                }
                                Err(_) => {
                                    cur_dev = None;
                                    ep_vol = None;
                                    ep_meter = None;
                                    cached_devices.clear();
                                }
                            }
                        }
                    }
                }

                if pending_master_mute
                    && let Some(ref ev) = ep_vol
                {
                    unsafe {
                        let cur_m = ev.GetMute().map(|b| b.as_bool()).unwrap_or(false);
                        let _ = ev.SetMute(!cur_m, std::ptr::null());
                    }
                }
                if let Some(v) = pending_master_vol
                    && let Some(ref ev) = ep_vol
                {
                    unsafe {
                        let _ = ev.SetMasterVolumeLevelScalar(v, std::ptr::null());
                        if v > 0.005 && ev.GetMute().map(|b| b.as_bool()).unwrap_or(false) {
                            let _ = ev.SetMute(false, std::ptr::null());
                        }
                    }
                }

                let mut app_acted = false;
                if let Some(ref dev) = cur_dev {
                    for pid in pending_app_mutes {
                        apply_app_cmd(dev, pid, None, true);
                        app_acted = true;
                    }
                    for (pid, v) in pending_app_vols {
                        apply_app_cmd(dev, pid, Some(v), false);
                        app_acted = true;
                    }
                }

                if app_acted
                    || force_dev_refresh
                    || now.duration_since(last_apps_refresh) >= Duration::from_millis(400)
                {
                    last_apps_refresh = now;
                    if let Some(ref dev) = cur_dev {
                        cached_apps = poll_app_sessions(dev);
                    } else {
                        cached_apps.clear();
                    }
                }

                if let Some(ref ev) = ep_vol {
                    unsafe {
                        match (ev.GetMasterVolumeLevelScalar(), ev.GetMute()) {
                            (Ok(vol), Ok(m)) => {
                                let muted = m.as_bool();
                                let peak = ep_meter
                                    .as_ref()
                                    .and_then(|mt| mt.GetPeakValue().ok())
                                    .unwrap_or(0.0)
                                    .clamp(0.0, 1.0);
                                if let (Some(pv), Some(pm)) = (prev_vol, prev_mute)
                                    && ((vol - pv).abs() > 0.004 || muted != pm)
                                {
                                    let _ = tx.send(WorkerEvent::VolumeChanged {
                                        volume: vol,
                                        muted,
                                    });
                                }
                                prev_vol = Some(vol);
                                prev_mute = Some(muted);
                                let _ = tx.send(WorkerEvent::AudioUpdated(AudioSnapshot {
                                    volume: vol.clamp(0.0, 1.0),
                                    muted,
                                    peak,
                                    device_name: dev_name.clone(),
                                    available: true,
                                    devices: cached_devices.clone(),
                                    app_sessions: cached_apps.clone(),
                                }));
                                on_wake();
                            }
                            _ => {
                                ep_vol = None;
                                ep_meter = None;
                                cur_dev = None;
                            }
                        }
                    }
                } else {
                    let _ = tx.send(WorkerEvent::AudioUpdated(AudioSnapshot {
                        available: false,
                        ..Default::default()
                    }));
                    on_wake();
                }

                std::thread::sleep(Duration::from_millis(42));
            }

            unsafe {
                CoUninitialize();
            }
        })
        .ok();
}

pub struct SpectrumSynthesizer {
    pub levels: [f32; 9],
    phase: f32,
    rng: u32,
}

impl SpectrumSynthesizer {
    pub fn new() -> Self {
        Self {
            levels: [0.14; 9],
            phase: 0.0,
            rng: 0x1357_9BDF,
        }
    }

    fn next_rand(&mut self) -> f32 {
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.rng = x;
        (x & 0xFFFF) as f32 / 65535.0
    }

    pub fn step(&mut self, peak: f32, playing: bool, dt: f32) -> [f32; 9] {
        let dt = dt.clamp(0.005, 0.1);
        self.phase += dt * 11.5;
        let mut energy = peak.clamp(0.0, 1.0).powf(0.58);
        if playing && energy < 0.06 {
            energy = 0.15 + 0.06 * (self.phase * 0.65).sin();
        }
        let center = 4.0f32;
        for i in 0..9 {
            let target = if playing {
                let dist = ((i as f32) - center).abs() / center;
                let envelope = 1.0 - 0.25 * dist;
                let wave = 0.56 + 0.44 * (self.phase + (i as f32) * 1.1).sin();
                let jitter = 0.80 + 0.34 * self.next_rand();
                (energy * envelope * wave * jitter * 1.30).clamp(0.10, 1.0)
            } else {
                0.12
            };
            let rate = if target > self.levels[i] { 23.0 } else { 11.0 };
            let alpha = 1.0 - (-dt * rate).exp();
            self.levels[i] += (target - self.levels[i]) * alpha;
        }
        self.levels
    }
}
