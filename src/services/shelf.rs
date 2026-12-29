//! File Drop Shelf: OLE IDropTarget, native DoDragDrop drag-out, IFileOpenDialog,
//! Shell file icon extraction, and zero-bloat DEFLATE ZIP bundling.

use crate::math::fmt_size;
use crate::state::ShelfItem;
use miniz_oxide::deflate::compress_to_vec;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use windows::Win32::Foundation::{HWND, POINTL, S_OK};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC,
    DeleteObject, GetDIBits, HBITMAP,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, CoCreateInstance, FORMATETC, IDataObject, TYMED_HGLOBAL,
};
use windows::Win32::System::Ole::{
    CF_HDROP, DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_MOVE, DROPEFFECT_NONE, DoDragDrop,
    IDropSource, IDropSource_Impl, IDropTarget, IDropTarget_Impl,
};
use windows::Win32::System::SystemServices::{MK_LBUTTON, MODIFIERKEYS_FLAGS};
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::{
    DragQueryFileW, FOS_ALLOWMULTISELECT, FOS_FILEMUSTEXIST, FOS_PATHMUSTEXIST, FileOpenDialog,
    HDROP, IFileOpenDialog, ILCreateFromPathW, ILFindLastID, ILFree, IShellItem,
    IShellItemImageFactory, SHCreateDataObject, SHCreateItemFromParsingName, SHGetDesktopFolder,
    SIIGBF_BIGGERSIZEOK, SIIGBF_ICONONLY, SIGDN_FILESYSPATH,
};
use windows::core::{BOOL, PCWSTR, implement, w};

pub fn add_paths_to_shelf(shelf: &mut Vec<ShelfItem>, paths: &[PathBuf]) -> bool {
    let mut added = false;
    for p in paths {
        if !p.exists() {
            continue;
        }
        if shelf.iter().any(|s| s.path == *p) {
            continue;
        }
        let name = p
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| p.display().to_string());
        let size_text = fmt_size(p);
        shelf.push(ShelfItem {
            path: p.clone(),
            name,
            size_text,
        });
        added = true;
    }
    added
}

pub fn browse_add_files(owner: HWND) -> Vec<PathBuf> {
    let mut out = Vec::new();
    unsafe {
        let Ok(dlg): Result<IFileOpenDialog, _> =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)
        else {
            return out;
        };
        if let Ok(opts) = dlg.GetOptions() {
            let _ = dlg.SetOptions(opts | FOS_ALLOWMULTISELECT | FOS_PATHMUSTEXIST | FOS_FILEMUSTEXIST);
        }
        let _ = dlg.SetTitle(w!("Add Files to WinIsland Shelf"));
        if dlg.Show(Some(owner)).is_ok()
            && let Ok(arr) = dlg.GetResults()
            && let Ok(cnt) = arr.GetCount()
        {
            for i in 0..cnt {
                if let Ok(item) = arr.GetItemAt(i)
                    && let Ok(pw) = item.GetDisplayName(SIGDN_FILESYSPATH)
                {
                    let mut len = 0usize;
                    while *pw.0.add(len) != 0 && len < 2048 {
                        len += 1;
                    }
                    let path_s = String::from_utf16_lossy(std::slice::from_raw_parts(pw.0, len));
                    windows::Win32::System::Com::CoTaskMemFree(Some(pw.0 as *const core::ffi::c_void));
                    if !path_s.is_empty() {
                        out.push(PathBuf::from(path_s));
                    }
                }
            }
        }
    }
    out
}

/// Extract OS shell thumbnail or file icon as premultiplied-alpha BGRA8 pixels (`size x size`).
pub fn extract_shell_icon_bgra(path: &Path, size: u32) -> Option<(u32, u32, Vec<u8>)> {
    let wide: Vec<u16> = path
        .as_os_str()
        .to_string_lossy()
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    unsafe {
        let item: IShellItem =
            SHCreateItemFromParsingName(PCWSTR(wide.as_ptr()), None).ok()?;
        let factory: IShellItemImageFactory = windows::core::Interface::cast(&item).ok()?;
        let sz = windows::Win32::Foundation::SIZE {
            cx: size as i32,
            cy: size as i32,
        };
        let hbmp = factory
            .GetImage(sz, SIIGBF_BIGGERSIZEOK)
            .or_else(|_| factory.GetImage(sz, SIIGBF_ICONONLY))
            .ok()?;
        let res = hbitmap_to_bgra(hbmp);
        let _ = DeleteObject(hbmp.into());
        res
    }
}

unsafe fn hbitmap_to_bgra(hbmp: HBITMAP) -> Option<(u32, u32, Vec<u8>)> {
    unsafe {
        let hdc = CreateCompatibleDC(None);
        if hdc.is_invalid() {
            return None;
        }
        let mut bm = windows::Win32::Graphics::Gdi::BITMAP::default();
        if windows::Win32::Graphics::Gdi::GetObjectW(
            hbmp.into(),
            std::mem::size_of::<windows::Win32::Graphics::Gdi::BITMAP>() as i32,
            Some((&raw mut bm) as *mut core::ffi::c_void),
        ) == 0
        {
            let _ = DeleteDC(hdc);
            return None;
        }
        let w = bm.bmWidth.max(1) as u32;
        let h = bm.bmHeight.abs().max(1) as u32;
        let mut bi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w as i32,
                biHeight: -(h as i32), // top-down
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut pixels = vec![0u8; (w * h * 4) as usize];
        let lines = GetDIBits(
            hdc,
            hbmp,
            0,
            h,
            Some(pixels.as_mut_ptr() as *mut core::ffi::c_void),
            &mut bi,
            DIB_RGB_COLORS,
        );
        let _ = DeleteDC(hdc);
        if lines == 0 {
            return None;
        }
        // Premultiply alpha for Direct2D PREMULTIPLIED bitmap
        for px in pixels.chunks_exact_mut(4) {
            let a = px[3] as u32;
            if a < 255 {
                px[0] = ((px[0] as u32 * a) / 255) as u8;
                px[1] = ((px[1] as u32 * a) / 255) as u8;
                px[2] = ((px[2] as u32 * a) / 255) as u8;
            }
        }
        Some((w, h, pixels))
    }
}

fn crc32(data: &[u8]) -> u32 {
    let mut c = 0xFFFF_FFFFu32;
    for &b in data {
        c ^= b as u32;
        for _ in 0..8 {
            let mask = (c & 1).wrapping_neg();
            c = (c >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !c
}

fn collect_zip_entries(base: &Path, prefix: &str, out: &mut Vec<(String, PathBuf)>) {
    if base.is_file() {
        let name = if prefix.is_empty() {
            base.file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| "file".into())
        } else {
            prefix.to_string()
        };
        out.push((name, base.to_path_buf()));
    } else if base.is_dir()
        && let Ok(rd) = fs::read_dir(base)
    {
        for ent in rd.flatten() {
            let p = ent.path();
            let fname = ent.file_name().to_string_lossy().to_string();
            let next_pref = if prefix.is_empty() {
                fname
            } else {
                format!("{prefix}/{fname}")
            };
            collect_zip_entries(&p, &next_pref, out);
        }
    }
}

/// Create a standard DEFLATE ZIP archive in `%TEMP%` with zero external zip crates.
pub fn zip_shelf_files(items: &[ShelfItem]) -> Option<PathBuf> {
    if items.is_empty() {
        return None;
    }
    let epoch = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let zip_path = std::env::temp_dir().join(format!("WinIsland_Bundle_{epoch}.zip"));
    let mut f = File::create(&zip_path).ok()?;

    let mut entries = Vec::new();
    for it in items {
        let root_name = it
            .path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| it.name.clone());
        collect_zip_entries(&it.path, &root_name, &mut entries);
    }
    if entries.is_empty() {
        return None;
    }

    struct Central {
        name: Vec<u8>,
        crc: u32,
        comp_sz: u32,
        uncomp_sz: u32,
        method: u16,
        offset: u32,
    }
    let mut centrals = Vec::with_capacity(entries.len());
    let mut offset = 0u32;

    for (arc_name, src_path) in entries {
        let Ok(raw) = fs::read(&src_path) else {
            continue;
        };
        if raw.len() > (u32::MAX as usize) {
            continue;
        }
        let crc = crc32(&raw);
        let compressed = compress_to_vec(&raw, 6);
        let (method, payload) = if compressed.len() < raw.len() {
            (8u16, compressed)
        } else {
            (0u16, raw.clone())
        };
        let name_bytes = arc_name.into_bytes();
        let name_len = name_bytes.len() as u16;
        let comp_sz = payload.len() as u32;
        let uncomp_sz = raw.len() as u32;

        // Local file header (30 bytes + name) + UTF-8 flag bit 11 (0x0800)
        let mut hdr = Vec::with_capacity(30 + name_bytes.len());
        hdr.extend_from_slice(&0x0403_4B50u32.to_le_bytes());
        hdr.extend_from_slice(&20u16.to_le_bytes());
        hdr.extend_from_slice(&0x0800u16.to_le_bytes());
        hdr.extend_from_slice(&method.to_le_bytes());
        hdr.extend_from_slice(&0u16.to_le_bytes()); // mtime
        hdr.extend_from_slice(&0x5421u16.to_le_bytes()); // mdate
        hdr.extend_from_slice(&crc.to_le_bytes());
        hdr.extend_from_slice(&comp_sz.to_le_bytes());
        hdr.extend_from_slice(&uncomp_sz.to_le_bytes());
        hdr.extend_from_slice(&name_len.to_le_bytes());
        hdr.extend_from_slice(&0u16.to_le_bytes());
        hdr.extend_from_slice(&name_bytes);

        f.write_all(&hdr).ok()?;
        f.write_all(&payload).ok()?;

        centrals.push(Central {
            name: name_bytes,
            crc,
            comp_sz,
            uncomp_sz,
            method,
            offset,
        });
        offset = offset
            .saturating_add(hdr.len() as u32)
            .saturating_add(comp_sz);
    }

    let cd_offset = offset;
    let mut cd_size = 0u32;
    for c in &centrals {
        let mut ch = Vec::with_capacity(46 + c.name.len());
        ch.extend_from_slice(&0x0201_4B50u32.to_le_bytes());
        ch.extend_from_slice(&20u16.to_le_bytes());
        ch.extend_from_slice(&20u16.to_le_bytes());
        ch.extend_from_slice(&0x0800u16.to_le_bytes());
        ch.extend_from_slice(&c.method.to_le_bytes());
        ch.extend_from_slice(&0u16.to_le_bytes());
        ch.extend_from_slice(&0x5421u16.to_le_bytes());
        ch.extend_from_slice(&c.crc.to_le_bytes());
        ch.extend_from_slice(&c.comp_sz.to_le_bytes());
        ch.extend_from_slice(&c.uncomp_sz.to_le_bytes());
        ch.extend_from_slice(&(c.name.len() as u16).to_le_bytes());
        ch.extend_from_slice(&0u16.to_le_bytes());
        ch.extend_from_slice(&0u16.to_le_bytes());
        ch.extend_from_slice(&0u16.to_le_bytes());
        ch.extend_from_slice(&0u16.to_le_bytes());
        ch.extend_from_slice(&0u32.to_le_bytes());
        ch.extend_from_slice(&c.offset.to_le_bytes());
        ch.extend_from_slice(&c.name);
        f.write_all(&ch).ok()?;
        cd_size = cd_size.saturating_add(ch.len() as u32);
    }

    // End of central directory
    let count = centrals.len() as u16;
    let mut eocd = Vec::with_capacity(22);
    eocd.extend_from_slice(&0x0605_4B50u32.to_le_bytes());
    eocd.extend_from_slice(&0u16.to_le_bytes());
    eocd.extend_from_slice(&0u16.to_le_bytes());
    eocd.extend_from_slice(&count.to_le_bytes());
    eocd.extend_from_slice(&count.to_le_bytes());
    eocd.extend_from_slice(&cd_size.to_le_bytes());
    eocd.extend_from_slice(&cd_offset.to_le_bytes());
    eocd.extend_from_slice(&0u16.to_le_bytes());
    f.write_all(&eocd).ok()?;

    Some(zip_path)
}

// -----------------------------------------------------------------------------
// OLE Drag-and-Drop (Drop ONTO Island + Drag OUT from Shelf)
// -----------------------------------------------------------------------------

#[implement(IDropSource)]
struct SimpleDropSource;

impl IDropSource_Impl for SimpleDropSource_Impl {
    fn QueryContinueDrag(
        &self,
        fescape_pressed: BOOL,
        grf_key_state: MODIFIERKEYS_FLAGS,
    ) -> windows::core::HRESULT {
        if fescape_pressed.as_bool() {
            return windows::Win32::Foundation::DRAGDROP_S_CANCEL;
        }
        if (grf_key_state.0 & MK_LBUTTON.0) == 0 {
            return windows::Win32::Foundation::DRAGDROP_S_DROP;
        }
        S_OK
    }

    fn GiveFeedback(&self, _dw_effect: DROPEFFECT) -> windows::core::HRESULT {
        windows::Win32::Foundation::DRAGDROP_S_USEDEFAULTCURSORS
    }
}

/// Start native Windows OLE file drag-out (`DoDragDrop`) using Explorer `SHCreateDataObject`.
pub fn start_file_drag(paths: &[PathBuf]) {
    let existing: Vec<&PathBuf> = paths.iter().filter(|p| p.exists()).collect();
    if existing.is_empty() {
        return;
    }
    unsafe {
        let mut full_pidls: Vec<*mut ITEMIDLIST> = Vec::with_capacity(existing.len());
        let mut child_ptrs: Vec<*const ITEMIDLIST> = Vec::with_capacity(existing.len());

        // If all files share the same parent directory, use relative child PIDLs;
        // fallback cleanly via desktop folder + absolute PIDLs for mixed folders.
        let same_parent = existing.windows(2).all(|w| w[0].parent() == w[1].parent());
        if same_parent
            && let Some(parent) = existing[0].parent()
            && !parent.as_os_str().is_empty()
        {
            let pw: Vec<u16> = parent
                .as_os_str()
                .to_string_lossy()
                .encode_utf16()
                .chain(std::iter::once(0))
                .collect();
            let ppidl = ILCreateFromPathW(PCWSTR(pw.as_ptr()));
            if !ppidl.is_null() {
                if let Ok(desk) = SHGetDesktopFolder()
                    && desk
                        .BindToObject::<_, windows::Win32::UI::Shell::IShellFolder>(ppidl, None)
                        .is_ok()
                {
                    let mut all_ok = true;
                    for p in &existing {
                        let fw: Vec<u16> = p
                            .as_os_str()
                            .to_string_lossy()
                            .encode_utf16()
                            .chain(std::iter::once(0))
                            .collect();
                        let abs = ILCreateFromPathW(PCWSTR(fw.as_ptr()));
                        if abs.is_null() {
                            all_ok = false;
                            break;
                        }
                        let child = ILFindLastID(abs);
                        child_ptrs.push(child);
                        full_pidls.push(abs);
                    }
                    if all_ok {
                        let data_obj: windows::core::Result<IDataObject> = SHCreateDataObject(
                            Some(ppidl),
                            Some(&child_ptrs),
                            None,
                        );
                        ILFree(Some(ppidl));
                        if let Ok(dobj) = data_obj {
                            let src: IDropSource = SimpleDropSource.into();
                            let mut effect = DROPEFFECT_NONE;
                            let _ = DoDragDrop(
                                &dobj,
                                &src,
                                DROPEFFECT_COPY | DROPEFFECT_MOVE,
                                &mut effect,
                            );
                        }
                        for p in full_pidls {
                            ILFree(Some(p));
                        }
                        return;
                    }
                    for p in full_pidls.drain(..) {
                        ILFree(Some(p));
                    }
                    child_ptrs.clear();
                }
                ILFree(Some(ppidl));
            }
        }

        // Mixed directories fallback: desktop folder as parent + full absolute PIDLs
        for p in &existing {
            let fw: Vec<u16> = p
                .as_os_str()
                .to_string_lossy()
                .encode_utf16()
                .chain(std::iter::once(0))
                .collect();
            let abs = ILCreateFromPathW(PCWSTR(fw.as_ptr()));
            if !abs.is_null() {
                child_ptrs.push(abs);
                full_pidls.push(abs);
            }
        }
        let data_obj: windows::core::Result<IDataObject> = SHCreateDataObject(None, Some(&child_ptrs), None);
        if !child_ptrs.is_empty()
            && let Ok(dobj) = data_obj
        {
            let src: IDropSource = SimpleDropSource.into();
            let mut effect = DROPEFFECT_NONE;
            let _ = DoDragDrop(&dobj, &src, DROPEFFECT_COPY | DROPEFFECT_MOVE, &mut effect);
        }
        for p in full_pidls {
            ILFree(Some(p));
        }
    }
}

pub enum DropMessage {
    HoverChanged(bool),
    FilesDropped(Vec<PathBuf>),
}

#[implement(IDropTarget)]
pub struct IslandDropTarget {
    callback: Box<dyn Fn(DropMessage) + Send + Sync>,
    has_files: AtomicBool,
}

impl IslandDropTarget {
    pub fn new(callback: impl Fn(DropMessage) + Send + Sync + 'static) -> IDropTarget {
        Self {
            callback: Box::new(callback),
            has_files: AtomicBool::new(false),
        }
        .into()
    }
}

fn data_object_has_hdrop(dobj: &IDataObject) -> bool {
    let fmt = FORMATETC {
        cfFormat: CF_HDROP.0,
        ptd: std::ptr::null_mut(),
        dwAspect: 1, // DVASPECT_CONTENT
        lindex: -1,
        tymed: TYMED_HGLOBAL.0 as u32,
    };
    unsafe { dobj.QueryGetData(&fmt).is_ok() }
}

fn extract_dropped_files(dobj: &IDataObject) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let fmt = FORMATETC {
        cfFormat: CF_HDROP.0,
        ptd: std::ptr::null_mut(),
        dwAspect: 1,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0 as u32,
    };
    unsafe {
        if let Ok(mut stg) = dobj.GetData(&fmt) {
            let hdrop = HDROP(stg.u.hGlobal.0);
            let cnt = DragQueryFileW(hdrop, 0xFFFF_FFFF, None);
            for i in 0..cnt {
                let needed = DragQueryFileW(hdrop, i, None);
                if needed > 0 {
                    let mut buf = vec![0u16; (needed + 1) as usize];
                    let got = DragQueryFileW(hdrop, i, Some(&mut buf));
                    if got > 0 {
                        let s = String::from_utf16_lossy(&buf[..got as usize]);
                        files.push(PathBuf::from(s));
                    }
                }
            }
            windows::Win32::System::Ole::ReleaseStgMedium(&mut stg);
        }
    }
    files
}

impl IDropTarget_Impl for IslandDropTarget_Impl {
    fn DragEnter(
        &self,
        pdataobj: windows::core::Ref<'_, IDataObject>,
        _grf_key_state: MODIFIERKEYS_FLAGS,
        _pt: &POINTL,
        pdw_effect: *mut DROPEFFECT,
    ) -> windows::core::Result<()> {
        let ok = pdataobj.as_ref().map(data_object_has_hdrop).unwrap_or(false);
        self.has_files.store(ok, Ordering::Relaxed);
        unsafe {
            if !pdw_effect.is_null() {
                *pdw_effect = if ok { DROPEFFECT_COPY } else { DROPEFFECT_NONE };
            }
        }
        (self.callback)(DropMessage::HoverChanged(ok));
        Ok(())
    }

    fn DragOver(
        &self,
        _grf_key_state: MODIFIERKEYS_FLAGS,
        _pt: &POINTL,
        pdw_effect: *mut DROPEFFECT,
    ) -> windows::core::Result<()> {
        unsafe {
            if !pdw_effect.is_null() {
                *pdw_effect = if self.has_files.load(Ordering::Relaxed) {
                    DROPEFFECT_COPY
                } else {
                    DROPEFFECT_NONE
                };
            }
        }
        Ok(())
    }

    fn DragLeave(&self) -> windows::core::Result<()> {
        self.has_files.store(false, Ordering::Relaxed);
        (self.callback)(DropMessage::HoverChanged(false));
        Ok(())
    }

    fn Drop(
        &self,
        pdataobj: windows::core::Ref<'_, IDataObject>,
        _grf_key_state: MODIFIERKEYS_FLAGS,
        _pt: &POINTL,
        pdw_effect: *mut DROPEFFECT,
    ) -> windows::core::Result<()> {
        let ok = self.has_files.swap(false, Ordering::Relaxed);
        (self.callback)(DropMessage::HoverChanged(false));
        if ok && let Some(dobj) = pdataobj.as_ref() {
            let paths = extract_dropped_files(dobj);
            if !paths.is_empty() {
                (self.callback)(DropMessage::FilesDropped(paths));
            }
        }
        unsafe {
            if !pdw_effect.is_null() {
                *pdw_effect = if ok { DROPEFFECT_COPY } else { DROPEFFECT_NONE };
            }
        }
        Ok(())
    }
}
