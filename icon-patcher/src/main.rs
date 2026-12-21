//! ExeIconPatcher — replace the icon of any Windows exe/dll with a chosen
//! `.ico` (default: the embedded GTA VI icon) by rewriting its
//! RT_ICON / RT_GROUP_ICON resources via BeginUpdateResource/UpdateResource.
//!
//! The original file is backed up first in in-place mode
//! (`<file>.icon-backup`, numbered if taken). `--output` writes a patched
//! copy instead. Authenticode-signed targets are warned about: patching
//! invalidates the signature.

use std::ffi::c_void;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

/// GTA VI icon (16-256px PNG frames), embedded from the installer's asset.
const DEFAULT_ICON: &[u8] = include_bytes!("../../installer-rust/assets/app.ico");

const RT_ICON: u16 = 3;
const RT_GROUP_ICON: u16 = 14;
const LANG_EN_US: u16 = 0x0409;
const LOAD_LIBRARY_AS_IMAGE_RESOURCE: u32 = 0x0000_0020;

// ---------------------------------------------------------------------------
// ICO parsing
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
struct IconFrame {
    /// Raw directory entry bytes [0..12] (width, height, colors, reserved,
    /// planes, bitcount, bytes-in-resource) reused for the group entry.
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
        return Err("file is too small to be an .ico".to_string());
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
    out.extend_from_slice(&0u16.to_le_bytes()); // reserved
    out.extend_from_slice(&1u16.to_le_bytes()); // type = icon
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
    // IS_INTRESOURCE: high word zero -> numeric ID in the low word.
    if (lp_name as usize) >> 16 == 0 {
        let id = (lp_name as usize) as u16;
        (*(param as *mut Vec<u16>)).push(id);
    }
    1 // TRUE: continue enumerating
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

/// Existing (type, id, language) icon resources in `path` (best effort:
/// an unreadable target simply yields an empty list and the patch proceeds
/// to add fresh resources).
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

/// Quick MZ/PE-signature check used to refuse non-PE targets before any
/// backup or output copy is made.
fn is_pe_file(path: &Path) -> bool {
    let mut f = match fs::File::open(path) {
        Ok(f) => f,
        Err(_) => return false,
    };
    let mut head = vec![0u8; 4096];
    let n = match f.read(&mut head) {
        Ok(n) => n,
        Err(_) => return false,
    };
    head.truncate(n);
    if head.len() < 0x40 || &head[0..2] != b"MZ" {
        return false;
    }
    let pe = u32le(&head, 0x3C) as usize;
    pe + 4 <= head.len() && &head[pe..pe + 4] == b"PE\0\0"
}

/// Best-effort Authenticode check: reads the PE optional-header security
/// directory (entry 4). Returns a warning string when signed.
fn pe_signature_warning(path: &Path) -> Option<String> {
    let mut f = fs::File::open(path).ok()?;
    let mut head = vec![0u8; 65536];
    let n = f.read(&mut head).ok()?;
    head.truncate(n);
    if head.len() < 0x40 || &head[0..2] != b"MZ" {
        return None;
    }
    let pe = u32le(&head, 0x3C) as usize;
    if pe + 24 > head.len() || &head[pe..pe + 4] != b"PE\0\0" {
        return None;
    }
    let opt = pe + 24;
    if opt + 2 > head.len() {
        return None;
    }
    let dirs = opt + if u16le(&head, opt) == 0x20B { 112 } else { 96 };
    let cert = dirs + 4 * 8;
    if cert + 8 > head.len() {
        return None;
    }
    let size = u32le(&head, cert + 4);
    if size > 0 {
        Some("WARNING: target is Authenticode-signed; patching will invalidate its signature".to_string())
    } else {
        None
    }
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

struct Report {
    frames: usize,
    removed: usize,
    dest: PathBuf,
    backup: Option<PathBuf>,
}

fn patch_icons(
    target: &Path,
    icon_bytes: &[u8],
    output: Option<&Path>,
    make_backup: bool,
) -> Result<Report, String> {
    let frames = parse_ico(icon_bytes)?;
    if !is_pe_file(target) {
        return Err(format!("{} is not a PE file", target.display()));
    }

    let dest: PathBuf = match output {
        Some(p) => {
            if p == target {
                return Err("output path must differ from the target (omit --output to patch in place)".to_string());
            }
            fs::copy(target, p)
                .map_err(|e| format!("cannot copy target to output {}: {e}", p.display()))?;
            p.to_path_buf()
        }
        None => target.to_path_buf(),
    };

    let mut backup: Option<PathBuf> = None;
    if output.is_none() && make_backup {
        let bp = backup_path(target);
        fs::copy(target, &bp).map_err(|e| format!("cannot create backup {}: {e}", bp.display()))?;
        backup = Some(bp);
    }
    if let Some(warn) = pe_signature_warning(&dest) {
        eprintln!("{warn}");
    }

    let existing = existing_icon_resources(&dest);
    let w = wide(&dest);
    // SAFETY: w is NUL-terminated and outlives the update handle opens below.
    let update = unsafe { BeginUpdateResourceW(w.as_ptr(), 0) };
    if update.is_null() {
        return Err(format!(
            "{}: {} (is the program running? close it first)",
            err_text("BeginUpdateResource"),
            dest.display()
        ));
    }

    let mut result: Result<(), String> = Ok(());
    let mut removed = 0usize;
    for (type_id, id, lang) in &existing {
        // Writing a NULL data pointer deletes that resource. Removal
        // failures are non-fatal: leftover orphan icons are harmless once
        // the group is replaced below.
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
    Ok(Report {
        frames: frames.len(),
        removed,
        dest,
        backup,
    })
}

// ---------------------------------------------------------------------------
// CLI
// ---------------------------------------------------------------------------

const USAGE: &str = "\
ExeIconPatcher — patch the icon of any Windows exe/dll

USAGE:
    ExeIconPatcher.exe <target.exe> [icon.ico] [options]

ARGUMENTS:
    <target.exe>          exe or dll to patch (in place unless --output is given)
    [icon.ico]            icon file (default: embedded GTA VI icon)

OPTIONS:
    --icon <path.ico>     icon file (same as the positional form)
    --output <path>       write the patched copy here instead of in place
    --no-backup           skip the <target>.icon-backup copy (in-place mode)
    --help, -h            show this help

EXAMPLES:
    ExeIconPatcher.exe C:\\Games\\MyGame.exe
    ExeIconPatcher.exe C:\\Games\\MyGame.exe --output C:\\Games\\MyGame.GTA6.exe
    ExeIconPatcher.exe C:\\Games\\MyGame.exe C:\\path\\my.ico
";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut target: Option<PathBuf> = None;
    let mut icon_path: Option<PathBuf> = None;
    let mut output: Option<PathBuf> = None;
    let mut make_backup = true;

    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        match a.as_str() {
            "--help" | "-h" => {
                print!("{USAGE}");
                return;
            }
            "--no-backup" => make_backup = false,
            "--icon" => {
                i += 1;
                match args.get(i) {
                    Some(v) => icon_path = Some(PathBuf::from(v)),
                    None => {
                        eprintln!("--icon needs a path\n\n{USAGE}");
                        std::process::exit(2);
                    }
                }
            }
            "--output" => {
                i += 1;
                match args.get(i) {
                    Some(v) => output = Some(PathBuf::from(v)),
                    None => {
                        eprintln!("--output needs a path\n\n{USAGE}");
                        std::process::exit(2);
                    }
                }
            }
            _ if a.starts_with("--icon=") => icon_path = Some(PathBuf::from(&a["--icon=".len()..])),
            _ if a.starts_with("--output=") => {
                output = Some(PathBuf::from(&a["--output=".len()..]))
            }
            _ if a.starts_with('-') => {
                eprintln!("unknown option {a}\n\n{USAGE}");
                std::process::exit(2);
            }
            _ => {
                if target.is_none() {
                    target = Some(PathBuf::from(a));
                } else if icon_path.is_none() {
                    icon_path = Some(PathBuf::from(a));
                } else {
                    eprintln!("unexpected extra argument {a}\n\n{USAGE}");
                    std::process::exit(2);
                }
            }
        }
        i += 1;
    }

    let target = match target {
        Some(t) => t,
        None => {
            eprintln!("{USAGE}");
            std::process::exit(2);
        }
    };
    if !target.is_file() {
        eprintln!("error: target not found: {}", target.display());
        std::process::exit(1);
    }

    let icon_bytes: Vec<u8> = match &icon_path {
        Some(p) => match fs::read(p) {
            Ok(b) => b,
            Err(e) => {
                eprintln!("error: cannot read icon {}: {e}", p.display());
                std::process::exit(1);
            }
        },
        None => DEFAULT_ICON.to_vec(),
    };

    match patch_icons(&target, &icon_bytes, output.as_deref(), make_backup) {
        Ok(report) => {
            println!(
                "Patched {} icon frame(s) into {} (removed {} old resource(s))",
                report.frames,
                report.dest.display(),
                report.removed
            );
            if let Some(bp) = &report.backup {
                println!("Backup: {}", bp.display());
            }
        }
        Err(e) => {
            eprintln!("error: {e}");
            std::process::exit(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_embedded_icon() {
        let frames = parse_ico(DEFAULT_ICON).expect("embedded icon parses");
        assert_eq!(frames.len(), 6);
        // Last frame is 256x256 (width byte 0) and PNG-compressed.
        assert_eq!(frames[5].entry[0], 0);
        assert_eq!(&frames[5].data[0..4], b"\x89PNG");
        assert_eq!(group_icon_bytes(&frames).len(), 6 + 14 * 6);
    }

    #[test]
    fn rejects_garbage() {
        assert!(parse_ico(b"not an icon").is_err());
        assert!(parse_ico(&[]).is_err());
    }
}
