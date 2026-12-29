//! Desktop-scoped single-instance named pipe IPC (`toggle`, `expand:<tab>`, `quit`).

use crate::state::WorkerEvent;
use std::ffi::c_void;
use std::sync::mpsc::Sender;
use windows::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_FLAG_OVERLAPPED, FILE_GENERIC_WRITE,
    FILE_SHARE_NONE, OPEN_EXISTING, PIPE_ACCESS_INBOUND, ReadFile, WriteFile,
};
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_BYTE, PIPE_TYPE_BYTE,
    PIPE_WAIT,
};
use windows::Win32::System::StationsAndDesktops::{
    GetThreadDesktop, GetUserObjectInformationW, UOI_NAME,
};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::core::PCWSTR;

fn desktop_pipe_name() -> String {
    let mut name = String::from("Default");
    unsafe {
        if let Ok(desk) = GetThreadDesktop(GetCurrentThreadId()) {
            let mut buf = [0u16; 128];
            let mut needed = 0u32;
            if GetUserObjectInformationW(
                std::mem::transmute(desk),
                UOI_NAME,
                Some(buf.as_mut_ptr() as *mut c_void),
                (buf.len() * 2) as u32,
                Some(&mut needed),
            )
            .is_ok()
            {
                let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
                let raw = String::from_utf16_lossy(&buf[..end]);
                if !raw.is_empty() {
                    name = raw
                        .chars()
                        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
                        .collect();
                }
            }
        }
    }
    format!(r"\\.\pipe\WinIsland_RustIPC_{name}")
}

/// Signal an already running instance on the same desktop. Returns `true` if connected & sent.
pub fn signal_existing_instance(cmd: &str) -> bool {
    let pipe = desktop_pipe_name();
    let wide: Vec<u16> = pipe.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let Ok(h) = CreateFileW(
            PCWSTR(wide.as_ptr()),
            FILE_GENERIC_WRITE.0,
            FILE_SHARE_NONE,
            None,
            OPEN_EXISTING,
            FILE_ATTRIBUTE_NORMAL,
            None,
        ) else {
            return false;
        };
        if h.is_invalid() || h == INVALID_HANDLE_VALUE {
            return false;
        }
        let msg = format!("{cmd}\n");
        let mut written = 0u32;
        let _ = WriteFile(h, Some(msg.as_bytes()), Some(&mut written), None);
        let _ = CloseHandle(h);
        true
    }
}

pub fn spawn_ipc_server(tx: Sender<WorkerEvent>, on_wake: impl Fn() + Send + Sync + 'static) {
    let pipe_name = desktop_pipe_name();
    std::thread::Builder::new()
        .name("winisland-ipc".into())
        .spawn(move || {
            let wide: Vec<u16> = pipe_name.encode_utf16().chain(std::iter::once(0)).collect();
            loop {
                unsafe {
                    let h = CreateNamedPipeW(
                        PCWSTR(wide.as_ptr()),
                        PIPE_ACCESS_INBOUND,
                        PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT,
                        4,
                        256,
                        256,
                        0,
                        None,
                    );
                    let _ = FILE_FLAG_OVERLAPPED; // suppress unused warning if needed
                    if h == INVALID_HANDLE_VALUE || h.is_invalid() {
                        std::thread::sleep(std::time::Duration::from_millis(500));
                        continue;
                    }
                    let connected = ConnectNamedPipe(h, None).is_ok()
                        || windows::Win32::Foundation::GetLastError().0 == 535; // ERROR_PIPE_CONNECTED
                    if connected {
                        let mut buf = [0u8; 256];
                        let mut read = 0u32;
                        if ReadFile(h, Some(&mut buf), Some(&mut read), None).is_ok() && read > 0 {
                            let cmd = String::from_utf8_lossy(&buf[..read as usize])
                                .trim()
                                .to_ascii_lowercase();
                            if cmd == "quit" {
                                let _ = tx.send(WorkerEvent::IpcQuit);
                                on_wake();
                                let _ = DisconnectNamedPipe(h);
                                let _ = CloseHandle(h);
                                break;
                            } else if let Some(tab) = cmd.strip_prefix("expand:") {
                                let _ = tx.send(WorkerEvent::IpcExpand(Some(tab.to_string())));
                                on_wake();
                            } else {
                                let _ = tx.send(WorkerEvent::IpcToggle);
                                on_wake();
                            }
                        }
                        let _ = DisconnectNamedPipe(h);
                    }
                    let _ = CloseHandle(h);
                }
            }
        })
        .ok();
}
