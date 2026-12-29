//! Smart multi-monitor fullscreen & full-coverage maximized window detector.

use std::ffi::c_void;
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, RECT};
use windows::core::{BOOL, PWSTR};
use windows::Win32::Graphics::Dwm::{
    DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
};
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    QueryFullProcessImageNameW,
};
use windows::Win32::UI::Shell::{
    QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN, SHQueryUserNotificationState,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GA_ROOT, GWL_EXSTYLE, GetAncestor, GetClassNameW, GetForegroundWindow,
    GetWindowLongW, GetWindowRect, GetWindowThreadProcessId, IsIconic, IsWindowVisible, IsZoomed,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT,
};

fn is_ignored_class(cls: &str) -> bool {
    matches!(
        cls,
        "Progman"
            | "WorkerW"
            | "Shell_TrayWnd"
            | "Shell_SecondaryTrayWnd"
            | "NotifyIconOverflowWindow"
            | "TaskListThumbnailWnd"
            | "ForegroundStaging"
            | "MultitaskingViewFrame"
            | "Shell_InputSwitchTopLevelWindow"
    )
}

fn is_desktop_class(cls: &str) -> bool {
    matches!(cls, "Progman" | "WorkerW")
}

fn is_ignored_process(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    unsafe {
        let Ok(hproc) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return false;
        };
        let mut buf = [0u16; 512];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            hproc,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        )
        .is_ok();
        let _ = CloseHandle(hproc);
        if !ok || len == 0 {
            return false;
        }
        let full = String::from_utf16_lossy(&buf[..len as usize]);
        let exe = full
            .rsplit(['\\', '/'])
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        matches!(
            exe.as_str(),
            "wallpaper32.exe"
                | "wallpaper64.exe"
                | "webwallpaper32.exe"
                | "ui32.exe"
                | "zebar.exe"
                | "rainmeter.exe"
                | "lively.exe"
                | "nvidia overlay.exe"
                | "nvidia share.exe"
                | "nvcontainer.exe"
                | "shellexperiencehost.exe"
                | "searchhost.exe"
                | "startmenuexperiencehost.exe"
                | "textinputhost.exe"
                | "lockapp.exe"
                | "explorer.exe"
        )
    }
}

unsafe fn get_visual_rect(hwnd: HWND) -> Option<RECT> {
    let mut rect = RECT::default();
    let hr = unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            (&raw mut rect) as *mut c_void,
            std::mem::size_of::<RECT>() as u32,
        )
    };
    if hr.is_ok() {
        return Some(rect);
    }
    if unsafe { GetWindowRect(hwnd, &mut rect).is_ok() } {
        return Some(rect);
    }
    None
}

unsafe fn is_cloaked(hwnd: HWND) -> bool {
    let mut cloaked: u32 = 0;
    let hr = unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            (&raw mut cloaked) as *mut c_void,
            std::mem::size_of::<u32>() as u32,
        )
    };
    hr.is_ok() && cloaked != 0
}

unsafe fn window_on_target_monitor(hwnd: HWND, tx: i32, ty: i32, tw: i32, th: i32) -> bool {
    let hmon = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
    if hmon.is_invalid() {
        return true;
    }
    let mut mi = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if !unsafe { GetMonitorInfoW(hmon, &mut mi).as_bool() } {
        return true;
    }
    let mr = mi.rcMonitor;
    let cx = (mr.left + mr.right) / 2;
    let cy = (mr.top + mr.bottom) / 2;
    cx >= tx - 4 && cx <= tx + tw + 4 && cy >= ty - 4 && cy <= ty + th + 4
}

unsafe fn is_hwnd_fullscreen_on_rect(
    mut hwnd: HWND,
    own_pid: u32,
    tx: i32,
    ty: i32,
    tw: i32,
    th: i32,
) -> bool {
    if hwnd.is_invalid()
        || !unsafe { IsWindowVisible(hwnd).as_bool() }
        || unsafe { IsIconic(hwnd).as_bool() }
    {
        return false;
    }
    let root = unsafe { GetAncestor(hwnd, GA_ROOT) };
    if !root.is_invalid() {
        hwnd = root;
    }
    let mut pid: u32 = 0;
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
    }
    if pid == own_pid {
        return false;
    }

    let mut cls_buf = [0u16; 128];
    let len = unsafe { GetClassNameW(hwnd, &mut cls_buf) };
    let cls = if len > 0 {
        String::from_utf16_lossy(&cls_buf[..len as usize])
    } else {
        String::new()
    };
    if is_ignored_class(&cls) {
        return false;
    }

    let ex = unsafe { GetWindowLongW(hwnd, GWL_EXSTYLE) } as u32;
    if (ex & WS_EX_TRANSPARENT.0) != 0 {
        return false;
    }
    if (ex & WS_EX_NOACTIVATE.0) != 0 && (ex & WS_EX_TOOLWINDOW.0) != 0 {
        return false;
    }

    if is_ignored_process(pid) && cls != "CabinetWClass" {
        return false;
    }

    if unsafe { is_cloaked(hwnd) } {
        return false;
    }
    if !unsafe { window_on_target_monitor(hwnd, tx, ty, tw, th) } {
        return false;
    }
    let Some(win_rect) = (unsafe { get_visual_rect(hwnd) }) else {
        return false;
    };

    let tol = 4;
    if win_rect.left <= tx + tol
        && win_rect.top <= ty + tol
        && win_rect.right >= tx + tw - tol
        && win_rect.bottom >= ty + th - tol
    {
        return true;
    }

    let hmon = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
    let mut mi = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if !hmon.is_invalid() && unsafe { GetMonitorInfoW(hmon, &mut mi).as_bool() } {
        let work = mi.rcWork;
        let ww = win_rect.right - win_rect.left;
        let wh = win_rect.bottom - win_rect.top;
        let work_w = (work.right - work.left).max(1) as f32;
        let work_h = (work.bottom - work.top).max(1) as f32;
        if unsafe { IsZoomed(hwnd).as_bool() }
            && (ww as f32) >= work_w * 0.7
            && (wh as f32) >= work_h * 0.7
            && win_rect.top <= work.top + 24
        {
            return true;
        }
        if win_rect.left <= work.left + 8
            && win_rect.top <= work.top + 8
            && win_rect.right >= work.right - 8
            && win_rect.bottom >= work.bottom - 8
        {
            return true;
        }
    } else if unsafe { IsZoomed(hwnd).as_bool() } {
        return true;
    }

    false
}

pub fn is_fullscreen_active_on_rect(tx: i32, ty: i32, tw: i32, th: i32) -> bool {
    let own_pid = std::process::id();
    unsafe {
        let fg = GetForegroundWindow();
        if !fg.is_invalid() {
            if let Ok(state) = SHQueryUserNotificationState()
                && (state == QUNS_RUNNING_D3D_FULL_SCREEN || state == QUNS_PRESENTATION_MODE)
            {
                let mut root_fg = GetAncestor(fg, GA_ROOT);
                if root_fg.is_invalid() {
                    root_fg = fg;
                }
                let mut pid: u32 = 0;
                GetWindowThreadProcessId(root_fg, Some(&mut pid));
                if pid != own_pid && window_on_target_monitor(root_fg, tx, ty, tw, th) {
                    return true;
                }
            }
            if is_hwnd_fullscreen_on_rect(fg, own_pid, tx, ty, tw, th) {
                return true;
            }
        }

        struct Ctx {
            own_pid: u32,
            tx: i32,
            ty: i32,
            tw: i32,
            th: i32,
            found: bool,
        }
        extern "system" fn enum_cb(hwnd: HWND, lp: LPARAM) -> BOOL {
            let ctx = unsafe { &mut *(lp.0 as *mut Ctx) };
            let mut cls_buf = [0u16; 64];
            let len = unsafe { GetClassNameW(hwnd, &mut cls_buf) };
            if len > 0 {
                let cls = String::from_utf16_lossy(&cls_buf[..len as usize]);
                if is_desktop_class(&cls) && unsafe { IsWindowVisible(hwnd).as_bool() } {
                    // Everything below Progman / WorkerW is wallpaper or behind desktop.
                    return BOOL(0);
                }
            }
            if unsafe { is_hwnd_fullscreen_on_rect(hwnd, ctx.own_pid, ctx.tx, ctx.ty, ctx.tw, ctx.th) } {
                ctx.found = true;
                return BOOL(0);
            }
            BOOL(1)
        }
        let mut ctx = Ctx {
            own_pid,
            tx,
            ty,
            tw,
            th,
            found: false,
        };
        let _ = EnumWindows(Some(enum_cb), LPARAM((&raw mut ctx) as isize));
        ctx.found
    }
}
