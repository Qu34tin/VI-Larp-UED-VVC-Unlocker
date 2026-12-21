//! PE icon patching: replace an exe/dll's RT_ICON / RT_GROUP_ICON
//! resources with a chosen .ico (the embedded GTA VI icon by default),
//! backing up the original first. Used for every supported runner exe
//! (`larp.exe`, `vodka.exe`, `MiniXS.exe`, `MiniVI.exe`).

use std::ffi::c_void;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

const RT_ICON: u16 = 3;
const RT_GROUP_ICON: u16 = 14;
const LANG_EN_US: u16 = 0x0409;
const LOAD_LIBRARY_AS_IMAGE_RESOURCE: u32 = 0x0000_0020;

// ---------------------------------------------------------------------------
// ICO parsing
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
struct IconFrame {
    /// Raw directory entry bytes [0..12] reused for the group entry.
    entry: [u8; 12],
    data: Vec<u8>,
}

fn u16le(b: &[u8], off: usize) -> u16 {
    u16::from_le_bytes([b[off], b[off + 1]])
}

fn u32le(b: &[u8], off: usize) -> u32 {
    u32::from_le_bytes([b[off], b[off + 1], b[off + 2], b[off + 3]])
}

fn parse_ico(bytes: &[u8]) -> Result<Vec<IconFrame>, String> {
    if bytes.len() < 6 {
        return Err("icon file is too small to be an .ico".to_string());
    }
    if u16le(bytes, 0) != 0 {
        return Err("invalid .ico: reserved field must be 0".to_string());
    }
    let icon_type = u16le(bytes, 2);
    if icon_type != 1 {
        return Err(format!("unsupported icon type {icon_type} (expected 1 = ICO)"));
    }
    let count = u16le(bytes, 4) as usize;
    if count == 0 || count > 64 {
        return Err(format!("invalid icon frame count {count}"));
    }
    let mut frames = Vec::with_capacity(count);
    for i in 0..count {
        let dir = 6 + i * 16;
        if dir + 16 > bytes.len() {
            return Err(format!("icon directory entry {i} is truncated"));
        }
        let size = u32le(bytes, dir + 8) as usize;
        let offset = u32le(bytes, dir + 12) as usize;
        let end = offset.checked_add(size).ok_or("icon frame offset overflow")?;
        if end > bytes.len() {
            return Err(format!("icon frame {i} extends past end of file"));
        }
        let data = &bytes[offset..end];
        let is_png = data.len() >= 4 && &data[0..4] == b"\x89PNG";
        let is_dib = data.len() >= 4 && u32le(data, 0) == 40;
        if !is_png && !is_dib {
            return Err(format!("icon frame {i} is neither PNG nor DIB data"));
        }
        let mut entry = [0u8; 12];
        entry.copy_from_slice(&bytes[dir..dir + 12]);
        frames.push(IconFrame { entry, data: data.to_vec() });
    }
    Ok(frames)
}

/// GRPICONDIR payload: header + per-frame 14-byte group entries (the ICO
/// directory entry with the file offset replaced by the resource ID).
fn group_icon_bytes(frames: &[IconFrame]) -> Vec<u8> {
    let mut out = Vec::with_capacity(6 + frames.len() * 14);
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&(frames.len() as u16).to_le_bytes());
    for (i, frame) in frames.iter().enumerate() {
        out.extend_from_slice(&frame.entry);
        out.extend_from_slice(&((i + 1) as u16).to_le_bytes());
    }
    out
}

// ---------------------------------------------------------------------------
// Win32 resource APIs (kernel32)
// ---------------------------------------------------------------------------

type EnumResNameProcW = unsafe extern "system" fn(
    module: *mut c_void,
    lp_type: *const c_void,
    lp_name: *const c_void,
    param: *mut c_void,
) -> i32;
type EnumResLangProcW = unsafe extern "system" fn(
    module: *mut c_void,
    lp_type: *const c_void,
    lp_name: *const c_void,
    lp_lang: *const c_void,
    param: *mut c_void,
) -> i32;

#[link(name = "kernel32")]
extern "system" {
    fn BeginUpdateResourceW(lp_file_name: *const u16, delete_existing: i32) -> *mut c_void;
    fn UpdateResourceW(
        update: *mut c_void,
        lp_type: *const c_void,
        lp_name: *const c_void,
        language: u16,
        data: *const c_void,
        size: u32,
    ) -> i32;
    fn EndUpdateResourceW(update: *mut c_void, discard: i32) -> i32;
    fn LoadLibraryExW(lp_file_name: *const u16, file: *mut c_void, flags: u32) -> *mut c_void;
    fn FreeLibrary(module: *mut c_void) -> i32;
    fn EnumResourceNamesW(
        module: *mut c_void,
        lp_type: *const c_void,
        callback: EnumResNameProcW,
        param: *mut c_void,
    ) -> i32;
    fn EnumResourceLanguagesW(
        module: *mut c_void,
        lp_type: *const c_void,
        lp_name: *const c_void,
        callback: EnumResLangProcW,
        param: *mut c_void,
    ) -> i32;
    fn GetLastError() -> u32;
}

fn res_ptr(id: u16) -> *const c_void {
    id as usize as *const c_void
}

fn err_text(what: &str) -> String {
    // SAFETY: GetLastError is a plain query with no ownership rules.
    let code = unsafe { GetLastError() };
    format!("{what} failed (OS error {code})")
}

unsafe extern "system" fn collect_name(
    _module: *mut c_void,
    _lp_type: *const c_void,
    lp_name: *const c_void,
    param: *mut c_void,
) -> i32 {
    if (lp_name as usize) >> 16 == 0 {
        let id = (lp_name as usize) as u16;
        (*(param as *mut Vec<u16>)).push(id);
    }
    1
}

unsafe extern "system" fn collect_lang(
    _module: *mut c_void,
    _lp_type: *const c_void,
    _lp_name: *const c_void,
    lp_lang: *const c_void,
    param: *mut c_void,
) -> i32 {
    (*(param as *mut Vec<u16>)).push((lp_lang as usize) as u16);
    1
}

fn wide(path: &Path) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    let mut v: Vec<u16> = path.as_os_str().encode_wide().collect();
    v.push(0);
    v
}

/// Existing (type, id, language) icon resources in `path` (best effort).
fn existing_icon_resources(path: &Path) -> Vec<(u16, u16, u16)> {
    let mut out = Vec::new();
    let w = wide(path);
    // SAFETY: LoadLibraryExW with AS_IMAGE_RESOURCE only maps the file for
    // resource enumeration; freed below on every path.
    let module = unsafe {
        LoadLibraryExW(w.as_ptr(), std::ptr::null_mut(), LOAD_LIBRARY_AS_IMAGE_RESOURCE)
    };
    if module.is_null() {
        return out;
    }
    for type_id in [RT_ICON, RT_GROUP_ICON] {
        let mut names: Vec<u16> = Vec::new();
        // SAFETY: callback only appends to the Vec behind `param`, which
        // outlives the call.
        unsafe {
            EnumResourceNamesW(
                module,
                res_ptr(type_id),
                collect_name,
                &mut names as *mut Vec<u16> as *mut c_void,
            );
        }
        for id in names {
            let mut langs: Vec<u16> = Vec::new();
            unsafe {
                EnumResourceLanguagesW(
                    module,
                    res_ptr(type_id),
                    res_ptr(id),
                    collect_lang,
                    &mut langs as *mut Vec<u16> as *mut c_void,
                );
            }
            if langs.is_empty() {
                out.push((type_id, id, 0));
            }
            for lang in langs {
                out.push((type_id, id, lang));
            }
        }
    }
    // SAFETY: `module` came from LoadLibraryExW above and is freed once.
    unsafe {
        FreeLibrary(module);
    }
    out
}

fn read_head(path: &Path, cap: usize) -> Option<Vec<u8>> {
    let mut f = fs::File::open(path).ok()?;
    let mut head = vec![0u8; cap];
    let n = f.read(&mut head).ok()?;
    head.truncate(n);
    Some(head)
}

/// Quick MZ/PE-signature check used to refuse non-PE targets before any
/// backup is made.
fn is_pe_file(path: &Path) -> bool {
    let Some(head) = read_head(path, 0x10000) else {
        return false;
    };
    if head.len() < 0x40 || &head[0..2] != b"MZ" {
        return false;
    }
    let pe = u32le(&head, 0x3C) as usize;
    pe + 4 <= head.len() && &head[pe..pe + 4] == b"PE\0\0"
}

/// Authenticode check: PE optional-header security directory (entry 4).
fn pe_is_signed(path: &Path) -> bool {
    let Some(head) = read_head(path, 0x10000) else {
        return false;
    };
    if head.len() < 0x40 || &head[0..2] != b"MZ" {
        return false;
    }
    let pe = u32le(&head, 0x3C) as usize;
    if pe + 24 > head.len() || &head[pe..pe + 4] != b"PE\0\0" {
        return false;
    }
    let opt = pe + 24;
    if opt + 2 > head.len() {
        return false;
    }
    let dirs = opt + if u16le(&head, opt) == 0x20B { 112 } else { 96 };
    let cert = dirs + 4 * 8;
    cert + 8 <= head.len() && u32le(&head, cert + 4) > 0
}

fn backup_path(target: &Path) -> PathBuf {
    let base = format!("{}.icon-backup", target.display());
    let first = PathBuf::from(&base);
    if !first.exists() {
        return first;
    }
    for i in 1..1000 {
        let cand = PathBuf::from(format!("{base}-{i}"));
        if !cand.exists() {
            return cand;
        }
    }
    PathBuf::from(format!("{base}-999"))
}

#[derive(Debug, Clone)]
pub struct IconPatchReport {
    pub exe: PathBuf,
    pub backup: PathBuf,
    pub frames: usize,
    pub removed: usize,
    pub was_signed: bool,
}

/// Replace the icon resources of `exe` with the frames from `icon_bytes`
/// (.ico data), backing the original up to `<exe>.icon-backup` first.
pub fn patch_exe_icon(exe: &Path, icon_bytes: &[u8]) -> Result<IconPatchReport, String> {
    let frames = parse_ico(icon_bytes)?;
    if !is_pe_file(exe) {
        return Err(format!("{} is not a PE file", exe.display()));
    }
    let was_signed = pe_is_signed(exe);
    let backup = backup_path(exe);
    fs::copy(exe, &backup)
        .map_err(|e| format!("Cannot back up {} to {}: {e}", exe.display(), backup.display()))?;

    let existing = existing_icon_resources(exe);
    let w = wide(exe);
    // SAFETY: w is NUL-terminated and outlives the update handle opens below.
    let update = unsafe { BeginUpdateResourceW(w.as_ptr(), 0) };
    if update.is_null() {
        return Err(format!(
            "{}: {} (is the game running? close it first)",
            err_text("BeginUpdateResource"),
            exe.display()
        ));
    }

    let mut result: Result<(), String> = Ok(());
    let mut removed = 0usize;
    for (type_id, id, lang) in &existing {
        // SAFETY: handle/input pointers are valid for the update session.
        let ok = unsafe {
            UpdateResourceW(update, res_ptr(*type_id), res_ptr(*id), *lang, std::ptr::null(), 0)
        };
        if ok != 0 {
            removed += 1;
        }
    }
    for (i, frame) in frames.iter().enumerate() {
        // SAFETY: frame.data outlives this call; UpdateResource copies it.
        let ok = unsafe {
            UpdateResourceW(
                update,
                res_ptr(RT_ICON),
                res_ptr((i + 1) as u16),
                LANG_EN_US,
                frame.data.as_ptr() as *const c_void,
                frame.data.len() as u32,
            )
        };
        if ok == 0 {
            result = Err(err_text("UpdateResource(RT_ICON)"));
            break;
        }
    }
    if result.is_ok() {
        let group = group_icon_bytes(&frames);
        // SAFETY: group outlives this call; UpdateResource copies it.
        let ok = unsafe {
            UpdateResourceW(
                update,
                res_ptr(RT_GROUP_ICON),
                res_ptr(1),
                LANG_EN_US,
                group.as_ptr() as *const c_void,
                group.len() as u32,
            )
        };
        if ok == 0 {
            result = Err(err_text("UpdateResource(RT_GROUP_ICON)"));
        }
    }
    // SAFETY: handle is from BeginUpdateResourceW and ended exactly once.
    let ended = unsafe { EndUpdateResourceW(update, if result.is_ok() { 0 } else { 1 }) };
    if result.is_ok() && ended == 0 {
        result = Err(err_text("EndUpdateResource"));
    }
    result?;
    Ok(IconPatchReport {
        exe: exe.to_path_buf(),
        backup,
        frames: frames.len(),
        removed,
        was_signed,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("fbicon-{tag}-{}-{nanos}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn parses_embedded_icon() {
        let frames = parse_ico(crate::core::GTA_ICON_BYTES).expect("embedded icon parses");
        assert_eq!(frames.len(), 6);
        assert_eq!(frames[5].entry[0], 0); // 256px frame (width byte 0)
        assert_eq!(&frames[5].data[0..4], b"\x89PNG");
        assert_eq!(group_icon_bytes(&frames).len(), 6 + 14 * 6);
    }

    #[test]
    fn patches_copy_of_test_exe_and_backs_up() {
        let dir = temp_dir("patch");
        let copy = dir.join("game.exe");
        fs::copy(std::env::current_exe().unwrap(), &copy).unwrap();
        let original_len = fs::metadata(&copy).unwrap().len();

        let report = patch_exe_icon(&copy, crate::core::GTA_ICON_BYTES).expect("patch succeeds");
        assert_eq!(report.frames, 6);
        assert!(report.backup.is_file());
        assert_eq!(fs::metadata(&report.backup).unwrap().len(), original_len);
        assert!(is_pe_file(&copy));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_non_pe_without_backup() {
        let dir = temp_dir("nonpe");
        let fake = dir.join("notpe.txt");
        fs::write(&fake, b"not a PE file").unwrap();
        assert!(patch_exe_icon(&fake, crate::core::GTA_ICON_BYTES).is_err());
        assert!(!dir.join("notpe.txt.icon-backup").exists());
        let _ = fs::remove_dir_all(&dir);
    }
}
