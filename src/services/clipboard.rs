//! Native Windows event-driven clipboard monitor & history store.

use crate::config::local_clock_hh_mm;
use crate::state::ClipItem;
use windows::Win32::Foundation::{HANDLE, HGLOBAL, HWND};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, SetClipboardData,
};
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
use windows::Win32::System::Ole::CF_UNICODETEXT;

pub struct ClipboardStore {
    max_items: usize,
    next_id: u64,
    ignore_next: bool,
}

impl ClipboardStore {
    pub fn new(max_items: usize) -> Self {
        Self {
            max_items,
            next_id: 1,
            ignore_next: false,
        }
    }

    pub fn capture_current(&mut self, hwnd: HWND, items: &mut Vec<ClipItem>) -> bool {
        if self.ignore_next {
            self.ignore_next = false;
            return false;
        }
        let Some(text) = read_clipboard_text(hwnd) else {
            return false;
        };
        if text.trim().is_empty() {
            return false;
        }
        self.push_text(text, items);
        true
    }

    pub fn push_text(&mut self, text: String, items: &mut Vec<ClipItem>) {
        let mut was_pinned = false;
        let mut kept: Vec<ClipItem> = Vec::with_capacity(items.len() + 1);
        for it in items.drain(..) {
            if it.text == text {
                was_pinned = it.pinned;
            } else {
                kept.push(it);
            }
        }
        let item = ClipItem {
            id: self.next_id,
            text,
            time_str: local_clock_hh_mm(),
            pinned: was_pinned,
        };
        self.next_id += 1;
        kept.insert(0, item);
        sort_and_cap(&mut kept, self.max_items);
        *items = kept;
    }

    pub fn copy_item(&mut self, hwnd: HWND, items: &[ClipItem], id: u64) -> bool {
        if let Some(it) = items.iter().find(|x| x.id == id) {
            self.ignore_next = true;
            if write_clipboard_text(hwnd, &it.text) {
                return true;
            }
            self.ignore_next = false;
        }
        false
    }

    pub fn toggle_pin(&self, items: &mut Vec<ClipItem>, id: u64) {
        if let Some(it) = items.iter_mut().find(|x| x.id == id) {
            it.pinned = !it.pinned;
        }
        sort_and_cap(items, self.max_items);
    }

    pub fn remove_item(&self, items: &mut Vec<ClipItem>, id: u64) {
        items.retain(|x| x.id != id);
    }

    pub fn clear_unpinned(&self, items: &mut Vec<ClipItem>) {
        items.retain(|x| x.pinned);
    }
}

fn sort_and_cap(items: &mut Vec<ClipItem>, max_items: usize) {
    let mut pinned: Vec<ClipItem> = items.iter().filter(|x| x.pinned).cloned().collect();
    let unpinned: Vec<ClipItem> = items.iter().filter(|x| !x.pinned).cloned().collect();
    pinned.extend(unpinned);
    pinned.truncate(max_items);
    *items = pinned;
}

pub fn read_clipboard_text(hwnd: HWND) -> Option<String> {
    unsafe {
        if OpenClipboard(Some(hwnd)).is_err() {
            return None;
        }
        let res = (|| {
            let h: HANDLE = GetClipboardData(CF_UNICODETEXT.0 as u32).ok()?;
            if h.is_invalid() {
                return None;
            }
            let ptr = GlobalLock(HGLOBAL(h.0)) as *const u16;
            if ptr.is_null() {
                return None;
            }
            let mut len = 0usize;
            while *ptr.add(len) != 0 && len < 65536 {
                len += 1;
            }
            let s = String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len));
            let _ = GlobalUnlock(HGLOBAL(h.0));
            Some(s)
        })();
        let _ = CloseClipboard();
        res
    }
}

pub fn write_clipboard_text(hwnd: HWND, text: &str) -> bool {
    unsafe {
        if OpenClipboard(Some(hwnd)).is_err() {
            return false;
        }
        let ok = (|| {
            if EmptyClipboard().is_err() {
                return false;
            }
            let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
            let byte_len = wide.len() * 2;
            let Ok(hmem) = GlobalAlloc(GMEM_MOVEABLE, byte_len) else {
                return false;
            };
            let dst = GlobalLock(hmem) as *mut u16;
            if dst.is_null() {
                return false;
            }
            std::ptr::copy_nonoverlapping(wide.as_ptr(), dst, wide.len());
            let _ = GlobalUnlock(hmem);
            SetClipboardData(CF_UNICODETEXT.0 as u32, Some(HANDLE(hmem.0))).is_ok()
        })();
        let _ = CloseClipboard();
        ok
    }
}
