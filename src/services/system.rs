//! Zero-subprocess system telemetry (CPU/RAM/Net/NVML-GPU/Battery), Lock keys, AC power & Privacy monitor.

use crate::state::{PrivacyStatus, SystemStats, WorkerEvent};
use std::collections::HashSet;
use std::ffi::{c_int, c_uint, c_void};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{ERROR_SUCCESS, FILETIME, FreeLibrary, HMODULE};
use windows::Win32::NetworkManagement::IpHelper::{FreeMibTable, GetIfTable2, MIB_IF_TABLE2};
use windows::Win32::NetworkManagement::Ndis::IF_OPER_STATUS;
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_READ, RegCloseKey, RegEnumKeyExW, RegOpenKeyExW, RegQueryValueExW,
};
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::GetSystemTimes;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_CAPITAL, VK_NUMLOCK};
use windows::core::{PCWSTR, PWSTR, s, w};

fn filetime_u64(ft: FILETIME) -> u64 {
    ((ft.dwHighDateTime as u64) << 32) | (ft.dwLowDateTime as u64)
}

fn is_key_toggled(vk: u16) -> bool {
    unsafe { (GetKeyState(vk as i32) & 1) != 0 }
}

fn clean_consent_name(raw: &str) -> String {
    let mut leaf = raw
        .rsplit('#')
        .next()
        .unwrap_or(raw)
        .rsplit('\\')
        .next()
        .unwrap_or(raw);
    if leaf.len() > 4 && leaf[leaf.len() - 4..].eq_ignore_ascii_case(".exe") {
        leaf = &leaf[..leaf.len() - 4];
    }
    if let Some((head, _)) = leaf.split_once('_')
        && let Some((_, tail)) = head.rsplit_once('.')
        && !tail.is_empty()
    {
        return tail.to_string();
    }
    leaf.to_string()
}

fn read_last_used_stop(hkey: HKEY) -> Option<u64> {
    let mut data: u64 = 0;
    let mut cb = std::mem::size_of::<u64>() as u32;
    let res = unsafe {
        RegQueryValueExW(
            hkey,
            w!("LastUsedTimeStop"),
            None,
            None,
            Some((&raw mut data) as *mut u8),
            Some(&mut cb),
        )
    };
    if res == ERROR_SUCCESS {
        Some(data)
    } else {
        None
    }
}

fn query_capability_active(cap: &str) -> Vec<String> {
    let sub = format!(
        "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\CapabilityAccessManager\\ConsentStore\\{cap}"
    );
    let wide: Vec<u16> = sub.encode_utf16().chain(std::iter::once(0)).collect();
    let mut out = Vec::new();
    let mut seen = HashSet::new();

    unsafe {
        let mut root = HKEY::default();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(wide.as_ptr()),
            Some(0),
            KEY_READ,
            &mut root,
        ) != ERROR_SUCCESS
        {
            return out;
        }

        let mut idx = 0u32;
        loop {
            let mut name_buf = [0u16; 260];
            let mut name_len = name_buf.len() as u32;
            let st = RegEnumKeyExW(
                root,
                idx,
                Some(PWSTR(name_buf.as_mut_ptr())),
                &mut name_len,
                None,
                None,
                None,
                None,
            );
            if st != ERROR_SUCCESS {
                break;
            }
            idx += 1;
            let sub_name = String::from_utf16_lossy(&name_buf[..name_len as usize]);
            if sub_name == "NonPackaged" {
                let mut npk = HKEY::default();
                if RegOpenKeyExW(root, w!("NonPackaged"), Some(0), KEY_READ, &mut npk) == ERROR_SUCCESS
                {
                    let mut j = 0u32;
                    loop {
                        let mut nb = [0u16; 260];
                        let mut nl = nb.len() as u32;
                        if RegEnumKeyExW(
                            npk,
                            j,
                            Some(PWSTR(nb.as_mut_ptr())),
                            &mut nl,
                            None,
                            None,
                            None,
                            None,
                        ) != ERROR_SUCCESS
                        {
                            break;
                        }
                        j += 1;
                        let app_raw = String::from_utf16_lossy(&nb[..nl as usize]);
                        let mut app_w = nb[..nl as usize].to_vec();
                        app_w.push(0);
                        let mut ak = HKEY::default();
                        if RegOpenKeyExW(
                            npk,
                            PCWSTR(app_w.as_ptr()),
                            Some(0),
                            KEY_READ,
                            &mut ak,
                        ) == ERROR_SUCCESS
                        {
                            if read_last_used_stop(ak) == Some(0) {
                                let clean = clean_consent_name(&app_raw);
                                if seen.insert(clean.clone()) {
                                    out.push(clean);
                                }
                            }
                            let _ = RegCloseKey(ak);
                        }
                    }
                    let _ = RegCloseKey(npk);
                }
            } else {
                let mut sub_w = name_buf[..name_len as usize].to_vec();
                sub_w.push(0);
                let mut ak = HKEY::default();
                if RegOpenKeyExW(
                    root,
                    PCWSTR(sub_w.as_ptr()),
                    Some(0),
                    KEY_READ,
                    &mut ak,
                ) == ERROR_SUCCESS
                {
                    if read_last_used_stop(ak) == Some(0) {
                        let clean = clean_consent_name(&sub_name);
                        if seen.insert(clean.clone()) {
                            out.push(clean);
                        }
                    }
                    let _ = RegCloseKey(ak);
                }
            }
        }
        let _ = RegCloseKey(root);
    }
    out
}

#[repr(C)]
struct NvmlUtil {
    gpu: c_uint,
    memory: c_uint,
}

#[repr(C)]
struct NvmlMemory {
    total: u64,
    free: u64,
    used: u64,
}

struct NvmlProbe {
    dll: HMODULE,
    handle: *mut c_void,
    fn_shutdown: Option<unsafe extern "C" fn() -> c_int>,
    fn_util: unsafe extern "C" fn(*mut c_void, *mut NvmlUtil) -> c_int,
    fn_temp: unsafe extern "C" fn(*mut c_void, c_uint, *mut c_uint) -> c_int,
    fn_mem: unsafe extern "C" fn(*mut c_void, *mut NvmlMemory) -> c_int,
}

unsafe impl Send for NvmlProbe {}

impl NvmlProbe {
    fn try_load() -> Option<Self> {
        unsafe {
            let dll = LoadLibraryW(w!("nvml.dll")).ok()?;
            let Some(init_p) = GetProcAddress(dll, s!("nvmlInit_v2")) else {
                let _ = FreeLibrary(dll);
                return None;
            };
            let Some(get_dev_p) = GetProcAddress(dll, s!("nvmlDeviceGetHandleByIndex_v2")) else {
                let _ = FreeLibrary(dll);
                return None;
            };
            let Some(util_p) = GetProcAddress(dll, s!("nvmlDeviceGetUtilizationRates")) else {
                let _ = FreeLibrary(dll);
                return None;
            };
            let Some(temp_p) = GetProcAddress(dll, s!("nvmlDeviceGetTemperature")) else {
                let _ = FreeLibrary(dll);
                return None;
            };
            let Some(mem_p) = GetProcAddress(dll, s!("nvmlDeviceGetMemoryInfo")) else {
                let _ = FreeLibrary(dll);
                return None;
            };
            let shut_p = GetProcAddress(dll, s!("nvmlShutdown"));

            let fn_init: unsafe extern "C" fn() -> c_int = std::mem::transmute(init_p);
            if fn_init() != 0 {
                let _ = FreeLibrary(dll);
                return None;
            }
            let fn_get_dev: unsafe extern "C" fn(c_uint, *mut *mut c_void) -> c_int =
                std::mem::transmute(get_dev_p);
            let mut handle: *mut c_void = std::ptr::null_mut();
            if fn_get_dev(0, &mut handle) != 0 || handle.is_null() {
                if let Some(sp) = shut_p {
                    let fn_shut: unsafe extern "C" fn() -> c_int = std::mem::transmute(sp);
                    let _ = fn_shut();
                }
                let _ = FreeLibrary(dll);
                return None;
            }
            Some(Self {
                dll,
                handle,
                fn_shutdown: shut_p.map(|p| std::mem::transmute(p)),
                fn_util: std::mem::transmute(util_p),
                fn_temp: std::mem::transmute(temp_p),
                fn_mem: std::mem::transmute(mem_p),
            })
        }
    }

    fn query(&self) -> (Option<f32>, Option<i32>, Option<f32>) {
        unsafe {
            let mut util = NvmlUtil { gpu: 0, memory: 0 };
            let gpu = if (self.fn_util)(self.handle, &mut util) == 0 {
                Some(util.gpu as f32)
            } else {
                None
            };
            let mut t = 0u32;
            let temp = if (self.fn_temp)(self.handle, 0, &mut t) == 0 {
                Some(t as i32)
            } else {
                None
            };
            let mut mem = NvmlMemory {
                total: 0,
                free: 0,
                used: 0,
            };
            let vram = if (self.fn_mem)(self.handle, &mut mem) == 0 && mem.total > 0 {
                Some((mem.used as f64 / mem.total as f64 * 100.0) as f32)
            } else {
                None
            };
            (gpu, temp, vram)
        }
    }
}

impl Drop for NvmlProbe {
    fn drop(&mut self) {
        unsafe {
            if let Some(sh) = self.fn_shutdown {
                let _ = sh();
            }
            let _ = FreeLibrary(self.dll);
        }
    }
}

fn net_bytes_totals() -> (u64, u64) {
    let mut rx = 0u64;
    let mut tx = 0u64;
    unsafe {
        let mut table: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
        if GetIfTable2(&mut table).is_ok() && !table.is_null() {
            let rows = std::slice::from_raw_parts((*table).Table.as_ptr(), (*table).NumEntries as usize);
            for row in rows {
                // Skip software loopback (24) & tunnel (131), keep active Up links (IfOperStatusUp = 1)
                if row.Type == 24 || row.Type == 131 || row.OperStatus != IF_OPER_STATUS(1) {
                    continue;
                }
                let desc_end = row.Description.iter().position(|&c| c == 0).unwrap_or(row.Description.len());
                let desc = String::from_utf16_lossy(&row.Description[..desc_end]);
                if desc.contains("Virtual") || desc.contains("Loopback") || desc.contains("Filter") {
                    continue;
                }
                rx = rx.saturating_add(row.InOctets);
                tx = tx.saturating_add(row.OutOctets);
            }
            FreeMibTable(table as *const c_void);
        }
    }
    (rx, tx)
}

fn query_power() -> (Option<u8>, bool) {
    let mut sps = SYSTEM_POWER_STATUS::default();
    if unsafe { GetSystemPowerStatus(&mut sps).is_ok() } {
        let plugged = sps.ACLineStatus != 0;
        let pct = if sps.BatteryFlag != 128 && sps.BatteryLifePercent <= 100 {
            Some(sps.BatteryLifePercent)
        } else {
            None
        };
        (pct, plugged)
    } else {
        (None, true)
    }
}

pub fn spawn_system_worker(
    running: Arc<AtomicBool>,
    sys_tab_active: Arc<AtomicBool>,
    tx: Sender<WorkerEvent>,
    on_wake: impl Fn() + Send + Sync + 'static,
) {
    std::thread::Builder::new()
        .name("winisland-sys".into())
        .spawn(move || {
            let mut nvml: Option<NvmlProbe> = None;
            let mut prev_idle = 0u64;
            let mut prev_kernel = 0u64;
            let mut prev_user = 0u64;
            let mut net_inited = false;
            let mut prev_rx = 0u64;
            let mut prev_tx = 0u64;
            let mut prev_net_t = Instant::now();

            let mut prev_caps = is_key_toggled(VK_CAPITAL.0);
            let mut prev_num = is_key_toggled(VK_NUMLOCK.0);
            let (mut prev_batt_pct, mut prev_plugged) = query_power();

            let mut prev_priv = PrivacyStatus::default();
            let mut priv_inited = false;
            let mut last_priv_t = Instant::now() - Duration::from_secs(2);
            let mut last_stats_t = Instant::now() - Duration::from_secs(2);
            let mut last_pwr_t = Instant::now();
            let mut last_sys_seen = Instant::now() - Duration::from_secs(10);
            let mut gpu_cache = (None, None, None);

            while running.load(Ordering::Relaxed) {
                let now = Instant::now();

                let caps = is_key_toggled(VK_CAPITAL.0);
                if caps != prev_caps {
                    prev_caps = caps;
                    let _ = tx.send(WorkerEvent::LockKeyToggled {
                        which: "caps",
                        is_on: caps,
                    });
                    on_wake();
                }

                let num = is_key_toggled(VK_NUMLOCK.0);
                if num != prev_num {
                    prev_num = num;
                    let _ = tx.send(WorkerEvent::LockKeyToggled {
                        which: "num",
                        is_on: num,
                    });
                    on_wake();
                }

                if now.duration_since(last_pwr_t) >= Duration::from_millis(800) {
                    last_pwr_t = now;
                    let (batt_pct, plugged) = query_power();
                    if plugged != prev_plugged && prev_batt_pct.is_some() {
                        let _ = tx.send(WorkerEvent::PowerChanged {
                            plugged,
                            pct: batt_pct,
                        });
                        on_wake();
                    }
                    prev_batt_pct = batt_pct;
                    prev_plugged = plugged;
                }

                if now.duration_since(last_priv_t) >= Duration::from_millis(850) {
                    last_priv_t = now;
                    let mic = query_capability_active("microphone");
                    let cam = query_capability_active("webcam");
                    let cur = PrivacyStatus {
                        mic_apps: mic,
                        cam_apps: cam,
                    };
                    if !priv_inited {
                        priv_inited = true;
                        prev_priv = cur.clone();
                        let _ = tx.send(WorkerEvent::PrivacyUpdated(cur));
                        on_wake();
                    } else if cur != prev_priv {
                        let new_cam = cur
                            .cam_apps
                            .iter()
                            .find(|a| !prev_priv.cam_apps.contains(a))
                            .cloned();
                        let new_mic = cur
                            .mic_apps
                            .iter()
                            .find(|a| !prev_priv.mic_apps.contains(a))
                            .cloned();
                        prev_priv = cur.clone();
                        let _ = tx.send(WorkerEvent::PrivacyUpdated(cur));
                        if let Some(app) = new_cam {
                            let _ = tx.send(WorkerEvent::PrivacyAlert { kind: "cam", app });
                        } else if let Some(app) = new_mic {
                            let _ = tx.send(WorkerEvent::PrivacyAlert { kind: "mic", app });
                        }
                        on_wake();
                    }
                }

                let want_sys = sys_tab_active.load(Ordering::Relaxed);
                if want_sys {
                    last_sys_seen = now;
                    if now.duration_since(last_stats_t) >= Duration::from_millis(900) {
                        last_stats_t = now;
                        if nvml.is_none() {
                            nvml = NvmlProbe::try_load();
                        }
                        if prev_idle == 0 {
                            unsafe {
                                let (mut fi, mut fk, mut fu) =
                                    (FILETIME::default(), FILETIME::default(), FILETIME::default());
                                if GetSystemTimes(Some(&mut fi), Some(&mut fk), Some(&mut fu)).is_ok() {
                                    prev_idle = filetime_u64(fi);
                                    prev_kernel = filetime_u64(fk);
                                    prev_user = filetime_u64(fu);
                                }
                            }
                        }
                        let mut cpu_pct = 0.0f32;
                        unsafe {
                            let (mut fi, mut fk, mut fu) =
                                (FILETIME::default(), FILETIME::default(), FILETIME::default());
                            if GetSystemTimes(Some(&mut fi), Some(&mut fk), Some(&mut fu)).is_ok() {
                                let idle = filetime_u64(fi);
                                let kernel = filetime_u64(fk);
                                let user = filetime_u64(fu);
                                let d_idle = idle.saturating_sub(prev_idle);
                                let d_tot = kernel
                                    .saturating_sub(prev_kernel)
                                    .saturating_add(user.saturating_sub(prev_user));
                                if d_tot > 0 {
                                    cpu_pct = ((d_tot.saturating_sub(d_idle)) as f64 / d_tot as f64 * 100.0)
                                        .clamp(0.0, 100.0) as f32;
                                }
                                prev_idle = idle;
                                prev_kernel = kernel;
                                prev_user = user;
                            }
                        }

                        let (mut ram_pct, mut ram_used_gb, mut ram_total_gb) = (0.0, 0.0, 0.0);
                        unsafe {
                            let mut ms = MEMORYSTATUSEX {
                                dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
                                ..Default::default()
                            };
                            if GlobalMemoryStatusEx(&mut ms).is_ok() && ms.ullTotalPhys > 0 {
                                ram_total_gb = (ms.ullTotalPhys as f64 / (1024.0 * 1024.0 * 1024.0)) as f32;
                                let used = ms.ullTotalPhys.saturating_sub(ms.ullAvailPhys);
                                ram_used_gb = (used as f64 / (1024.0 * 1024.0 * 1024.0)) as f32;
                                ram_pct = ms.dwMemoryLoad as f32;
                            }
                        }

                        let (rx, tx_b) = net_bytes_totals();
                        let (down_kbps, up_kbps) = if net_inited {
                            let dt = now.duration_since(prev_net_t).as_secs_f64().max(0.1);
                            (
                                (rx.saturating_sub(prev_rx) as f64) / 1024.0 / dt,
                                (tx_b.saturating_sub(prev_tx) as f64) / 1024.0 / dt,
                            )
                        } else {
                            net_inited = true;
                            (0.0, 0.0)
                        };
                        prev_rx = rx;
                        prev_tx = tx_b;
                        prev_net_t = now;

                        if let Some(ref probe) = nvml {
                            gpu_cache = probe.query();
                        }

                        let _ = tx.send(WorkerEvent::SystemStatsUpdated(SystemStats {
                            cpu_pct,
                            ram_pct,
                            ram_used_gb,
                            ram_total_gb,
                            net_down_kbps: down_kbps,
                            net_up_kbps: up_kbps,
                            gpu_pct: gpu_cache.0,
                            gpu_temp: gpu_cache.1,
                            gpu_vram_pct: gpu_cache.2,
                            battery_pct: prev_batt_pct,
                            battery_plugged: prev_plugged,
                        }));
                        on_wake();
                    }
                } else if nvml.is_some() && now.duration_since(last_sys_seen) >= Duration::from_secs(4) {
                    nvml = None;
                    net_inited = false;
                }

                std::thread::sleep(Duration::from_millis(90));
            }
        })
        .ok();
}
