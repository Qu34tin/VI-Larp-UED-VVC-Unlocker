//! Core file operations ported from InstallerCore.ps1 / BetaInstallerCore.ps1.
//!
//! The embedded payloads are the repository copies of the unlocker
//! `xinput1_4.dll` and the controller-beta proxy `xinput1_4.dll`.

use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};
use uuid::Uuid;

pub const EXPECTED_XINPUT_HASH: &str =
    "9DFEAE0B32A3E39377906707148235792CB167432911CAC60360B05D69533ECF";
pub const EXPECTED_PROXY_HASH: &str =
    "2F080DCC3B116133003AEBB59D2F94A6767907E85B5A4AC41F7AA6C45AA5023A";

pub const ORIGINAL_DLL: &[u8] = include_bytes!("../../xinput1_4.dll");
pub const PROXY_DLL: &[u8] = include_bytes!("../../proxy/xinput1_4.dll");

/// GTA VI icon embedded for `patch_runner_icon` (same bytes as the
/// installer's own embedded app icon).
pub const GTA_ICON_BYTES: &[u8] = include_bytes!("../assets/app.ico");

const COMPANION_NAME: &str = "unlocker_original.dll";
const SLOT_FILE_NAME: &str = "gimzzy_controller_slot.txt";
const DLL_NAME: &str = "xinput1_4.dll";

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(digest.len() * 2);
    for byte in digest.iter() {
        out.push_str(&format!("{byte:02X}"));
    }
    out
}

fn file_sha256_hex(path: &Path) -> Result<String, String> {
    let bytes = fs::read(path).map_err(|e| format!("Cannot read {}: {e}", path.display()))?;
    Ok(sha256_hex(&bytes))
}

fn new_id() -> String {
    Uuid::new_v4().simple().to_string()
}

/// Executables that mark a supported game/install folder.
const GAME_EXE_MARKERS: &[&str] = &["larp.exe", "larpcity.exe", "gimzzy.exe", "cnf.exe", "vodka.exe"];
const MINIXS_EXE_MARKERS: &[&str] = &["MiniXS.exe", "MiniVI.exe"];

#[allow(dead_code)]
fn has_any_file(dir: &Path, names: &[&str]) -> bool {
    names.iter().any(|name| dir.join(name).is_file())
}

fn find_marker<'a>(dir: &Path, names: &[&'a str]) -> Option<&'a str> {
    names.iter().copied().find(|name| dir.join(name).is_file())
}

/// First `.exe` in a folder, if any. Fallback for builds whose executable is
/// not one of the known markers (e.g. a renamed LarpCity binary).
fn first_exe(dir: &Path) -> Option<PathBuf> {
    let entries = fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_file()
            && path
                .extension()
                .map(|e| e.eq_ignore_ascii_case("exe"))
                .unwrap_or(false)
        {
            return Some(path);
        }
    }
    None
}

/// The game executable inside an install folder, preferring known markers.
pub fn find_game_exe(bin: &Path) -> Option<PathBuf> {
    if let Some(name) = find_marker(bin, GAME_EXE_MARKERS) {
        return Some(bin.join(name));
    }
    if let Some(name) = find_marker(bin, MINIXS_EXE_MARKERS) {
        return Some(bin.join(name));
    }
    first_exe(bin)
}

/// File name of the game executable in an install folder, if one is present.
pub fn detected_exe_name(bin: &Path) -> Option<String> {
    find_game_exe(bin).and_then(|p| {
        p.file_name()
            .map(|n| n.to_string_lossy().into_owned())
    })
}

/// Validate a user-selected folder and return the install folder.
///
/// Accepted picks (case-insensitive), in priority order:
/// * a top folder whose `bin` subfolder contains a game executable
///   (`...\Larp` resolves to `...\Larp\bin`; Gimzzy-Larp, CNF Larp, LarpCity,
///   larp-amd, ...). Any `.exe` in `bin` counts, so renamed binaries work;
/// * a folder named `bin` containing a game executable;
/// * a `Gimzzy-Larp\bin` folder even before `larp.exe` is present (legacy);
/// * a folder containing a known game executable such as `MiniXS.exe` or
///   `MiniVI.exe` (loose layouts; the DLL belongs beside the executable).
pub fn get_game_bin(path: &Path) -> Result<PathBuf, String> {
    if !path.is_dir() {
        return Err("Choose an existing game folder.".to_string());
    }
    let full = std::path::absolute(path)
        .map_err(|e| format!("Cannot resolve folder {}: {e}", path.display()))?;

    let dir_name = full
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let parent_is_gimzzy = full
        .parent()
        .and_then(|p| p.file_name())
        .map(|n| n.to_string_lossy().eq_ignore_ascii_case("Gimzzy-Larp"))
        .unwrap_or(false);

    let has_marker_exe = |dir: &Path| {
        find_marker(dir, GAME_EXE_MARKERS).is_some()
            || find_marker(dir, MINIXS_EXE_MARKERS).is_some()
    };
    let has_game_exe = |dir: &Path| has_marker_exe(dir) || first_exe(dir).is_some();

    // Top-folder pick: "...\Larp" -> "...\Larp\bin".
    let bin_sub = full.join("bin");
    if bin_sub.is_dir() && has_game_exe(&bin_sub) {
        return Ok(bin_sub);
    }
    // Bin-folder pick: "...\Larp\bin".
    if dir_name == "bin" && has_game_exe(&full) {
        return Ok(full);
    }
    // Legacy: Gimzzy-Larp\bin before larp.exe is present.
    if dir_name == "bin" && parent_is_gimzzy {
        return Ok(full);
    }
    // Loose-executable layouts (MiniXS/MiniVI and other marker exes).
    if has_marker_exe(&full) {
        return Ok(full);
    }
    Err(
        "Select your game folder or its bin folder (the folder containing larp.exe), or the folder containing MiniXS.exe."
            .to_string(),
    )
}

/// Which game "runner" lives in a bin folder. The unlock DLL payload works
/// on the Gimzzy runner and its CNF forks (the same xinput surface). LarpCity
/// is an Xbox-emulator runner whose licensing lives in `larp.exe` itself;
/// there the DLL only provides the controller surface (via the proxy
/// forwarding to `unlocker_original.dll`) and the unlock is applied by
/// patching `larp.exe` directly. MiniXS/MiniVI is an xstore-runner whose
/// licensing lives in the executable itself; the unlock is applied by
/// patching `MiniXS.exe` / `MiniVI.exe`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RunnerKind {
    Gimzzy,
    LarpCity,
    Vodka,
    MiniXs,
    Unknown,
}

/// SHA-256 of known Gimzzy `larp.exe` builds.
const GIMZZY_EXE_HASHES: &[&str] = &[
    "F504E29C1908CF28B1495B0BB5BC071B02E81851592927A851A9BC174BE2CF35",
    "BFB65725E6D9DABD23823D4E81D6498323C5A98227FAEDBC4B05F1BD93132D64",
    // Gimzzy-Larp (UPDATED) build (21,451,776 bytes, Dec 2026)
    "0F73DE2FDE1E192316D83AE2CFADAFE957841A48D8D5537DD17424D26084A758",
];
/// SHA-256 of known LarpCity `larp.exe` builds (v1.3.0).
const LARPCITY_EXE_HASHES: &[&str] = &[
    "486050EC3B81A4688138F298DB549116249FFE67E558EEB55B51638903C4115C",
];
/// SHA-256 of known Vodka `vodka.exe` builds.
const VODKA_EXE_HASHES: &[&str] = &[
    // Vodka build (27,332,096 bytes, Dec 2026)
    "DE963401C671B865945313F6E2EC27B53EFCA6F6F5E51B63E091E5465159C471",
];

pub fn classify_runner(bin: &Path) -> RunnerKind {
    let exe = find_game_exe(bin);
    if let Some(exe) = &exe {
        if let Ok(hash) = file_sha256_hex(exe) {
            if GIMZZY_EXE_HASHES.contains(&hash.as_str()) {
                return RunnerKind::Gimzzy;
            }
            if LARPCITY_EXE_HASHES.contains(&hash.as_str()) {
                return RunnerKind::LarpCity;
            }
            if VODKA_EXE_HASHES.contains(&hash.as_str()) {
                return RunnerKind::Vodka;
            }
        }
    }
    // MiniXS / MiniVI executables are identified by file name.
    if let Some(exe) = &exe {
        let name = exe
            .file_name()
            .map(|n| n.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        if name.ends_with("minixs.exe") || name.ends_with("minivi.exe") {
            return RunnerKind::MiniXs;
        }
        if name.ends_with("vodka.exe") {
            return RunnerKind::Vodka;
        }
    }
    // Corroborate via the package BUILD.txt beside bin (LarpCity ships one).
    // Only reached with an unrecognised exe, so a known Gimzzy hash above
    // always wins; this catches LarpCity builds whose exe hash changed.
    if let Some(parent) = bin.parent() {
        if let Ok(text) = fs::read_to_string(parent.join("BUILD.txt")) {
            if text.to_lowercase().contains("larpcity") {
                return RunnerKind::LarpCity;
            }
        }
        // Legacy Gimzzy detection: if the parent folder starts with "Gimzzy-Larp",
        // classify as Gimzzy even when the exe hash is not in the known list.
        if parent.file_name().map(|n| n.to_string_lossy().to_lowercase().starts_with("gimzzy-larp")).unwrap_or(false) {
            return RunnerKind::Gimzzy;
        }
        // Vodka detection: folder named "vodka-win64" or similar.
        if parent.file_name().map(|n| n.to_string_lossy().to_lowercase().starts_with("vodka")).unwrap_or(false) {
            return RunnerKind::Vodka;
        }
    }
    RunnerKind::Unknown
}

/// Replace `target` with `bytes`, backing up any previous file.
/// Uses a staged file in the same folder, mirroring the PowerShell version.
fn install_bytes(bin: &Path, file_name: &str, bytes: &[u8]) -> Result<String, String> {
    let target = bin.join(file_name);
    if target.is_file() && file_sha256_hex(&target)? == sha256_hex(bytes) {
        if file_name == DLL_NAME {
            return Ok("The selected DLL is already installed. No files were changed.".to_string());
        }
        return Ok(format!(
            "The selected {file_name} is already installed. No files were changed."
        ));
    }
    let id = new_id();
    let staged = bin.join(format!("{file_name}.install-{id}.tmp"));
    let backup = bin.join(format!("{file_name}.backup-{id}"));
    let result = (|| -> Result<String, String> {
        fs::write(&staged, bytes)
            .map_err(|e| format!("Cannot write {}: {e}", staged.display()))?;
        if target.exists() {
            fs::rename(&target, &backup)
                .map_err(|e| format!("Cannot back up {}: {e}", target.display()))?;
            fs::rename(&staged, &target)
                .map_err(|e| format!("Cannot install {}: {e}", target.display()))?;
            Ok(format!(
                "DLL installed. The previous DLL was saved as:\n{}",
                backup.display()
            ))
        } else {
            fs::rename(&staged, &target)
                .map_err(|e| format!("Cannot install {}: {e}", target.display()))?;
            Ok("DLL installed. There was no previous DLL to back up.".to_string())
        }
    })();
    if result.is_err() {
        let _ = fs::remove_file(&staged);
    }
    result
}

fn set_xinput_file(bin: &Path, source_bytes: &[u8]) -> Result<String, String> {
    let bin_path = get_game_bin(bin)?;
    install_bytes(&bin_path, DLL_NAME, source_bytes)
}

/// Install the bundled (original) unlocker DLL.
pub fn install_xinput(bin: &Path) -> Result<String, String> {
    if sha256_hex(ORIGINAL_DLL) != EXPECTED_XINPUT_HASH {
        return Err(
            "The bundled DLL does not match the supplied file. No files were changed."
                .to_string(),
        );
    }
    set_xinput_file(bin, ORIGINAL_DLL)
}

/// Move the exact bundled unlocker DLL out of the bin folder into a backup.
pub fn disable_xinput(bin: &Path) -> Result<String, String> {
    let bin_path = get_game_bin(bin)?;
    let target = bin_path.join(DLL_NAME);
    if !target.is_file() {
        return Err(
            "No xinput1_4.dll is present in the selected bin folder. No files were changed."
                .to_string(),
        );
    }
    if file_sha256_hex(&target)? != EXPECTED_XINPUT_HASH {
        return Err(
            "The installed DLL does not match the bundled unlocker. No files were changed."
                .to_string(),
        );
    }
    let backup = bin_path.join(format!("{DLL_NAME}.backup-{}", new_id()));
    fs::rename(&target, &backup)
        .map_err(|e| format!("Cannot save {} as backup: {e}", target.display()))?;
    Ok(format!(
        "Unlocker disabled. The DLL was saved as:\n{}\n\nUse Restore a backup to put it back.",
        backup.display()
    ))
}

fn is_backup_file_name(name: &str) -> bool {
    let Some(rest) = name.strip_prefix("xinput1_4.dll.backup-") else {
        return false;
    };
    rest.len() == 32
        && rest
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

/// Restore a backup previously created by this installer in the same bin.
pub fn restore_xinput(bin: &Path, backup: &Path) -> Result<String, String> {
    let bin_path = get_game_bin(bin)?;
    let backup_abs = std::path::absolute(backup)
        .map_err(|e| format!("Cannot resolve backup {}: {e}", backup.display()))?;
    let same_dir = backup_abs
        .parent()
        .map(|p| p.to_string_lossy().to_lowercase() == bin_path.to_string_lossy().to_lowercase())
        .unwrap_or(false);
    let name_ok = backup_abs
        .file_name()
        .map(|n| is_backup_file_name(&n.to_string_lossy()))
        .unwrap_or(false);
    if !same_dir || !name_ok || !backup_abs.is_file() {
        return Err(
            "Select an existing installer-created backup from the chosen bin folder."
                .to_string(),
        );
    }
    let bytes = fs::read(&backup_abs)
        .map_err(|e| format!("Cannot read backup {}: {e}", backup_abs.display()))?;
    install_bytes(&bin_path, DLL_NAME, &bytes)
}

/// Read the configured controller slot, if one is stored in the bin folder.
#[allow(dead_code)] // exercised by unit tests; used by future GUI flows
pub fn get_controller_slot(bin: &Path) -> Option<u32> {
    let bin_path = get_game_bin(bin).ok()?;
    let text = fs::read_to_string(bin_path.join(SLOT_FILE_NAME)).ok()?;
    if (1..=3).contains(&text.len()) && text.bytes().all(|b| b.is_ascii_digit()) {
        if let Ok(value) = text.parse::<u32>() {
            if value <= 255 {
                return Some(value);
            }
        }
    }
    None
}

pub fn set_controller_slot(bin: &Path, slot: u32) -> Result<String, String> {
    if slot > 255 {
        return Err("The joystick number must be from 0 to 255. No files were changed.".to_string());
    }
    let bin_path = get_game_bin(bin)?;
    let path = bin_path.join(SLOT_FILE_NAME);
    let value = slot.to_string();
    if let Ok(existing) = fs::read_to_string(&path) {
        if existing == value {
            return Ok("Controller slot is already configured.".to_string());
        }
    }
    let id = new_id();
    let staged = bin_path.join(format!("{SLOT_FILE_NAME}.install-{id}.tmp"));
    let backup = bin_path.join(format!("{SLOT_FILE_NAME}.backup-{id}"));
    let result = (|| -> Result<String, String> {
        fs::write(&staged, value.as_bytes())
            .map_err(|e| format!("Cannot write {}: {e}", staged.display()))?;
        if path.exists() {
            fs::rename(&path, &backup)
                .map_err(|e| format!("Cannot back up {}: {e}", path.display()))?;
            fs::rename(&staged, &path)
                .map_err(|e| format!("Cannot save {}: {e}", path.display()))?;
            Ok(format!(
                "Previous controller slot file saved as:\n{}",
                backup.display()
            ))
        } else {
            fs::rename(&staged, &path)
                .map_err(|e| format!("Cannot save {}: {e}", path.display()))?;
            Ok("Controller slot saved.".to_string())
        }
    })();
    if result.is_err() {
        let _ = fs::remove_file(&staged);
    }
    result
}

fn assert_embedded(bytes: &[u8], expected: &str, description: &str) -> Result<(), String> {
    if sha256_hex(bytes) != expected {
        return Err(format!(
            "{description} does not match the beta package. No files were changed."
        ));
    }
    Ok(())
}

/// Full "Install + controller" operation: companion DLL, slot file, proxy DLL.
pub fn install_controller_beta(bin: &Path, slot: u32) -> Result<String, String> {
    let bin_path = get_game_bin(bin)?;
    if slot > 255 {
        return Err("The joystick number must be from 0 to 255. No files were changed.".to_string());
    }
    assert_embedded(ORIGINAL_DLL, EXPECTED_XINPUT_HASH, "The supplied unlocker")?;
    assert_embedded(PROXY_DLL, EXPECTED_PROXY_HASH, "The beta proxy")?;

    let companion = bin_path.join(COMPANION_NAME);
    if companion.is_file() {
        if file_sha256_hex(&companion)? != EXPECTED_XINPUT_HASH {
            return Err(
                "The existing unlocker_original.dll does not match the beta package. No files were changed."
                    .to_string(),
            );
        }
    } else {
        let staged = bin_path.join(format!("{COMPANION_NAME}.install-{}.tmp", new_id()));
        let mut companion_result: Result<(), String> = fs::write(&staged, ORIGINAL_DLL)
            .map_err(|e| format!("Cannot install companion unlocker: {e}"));
        if companion_result.is_ok() {
            match file_sha256_hex(&staged) {
                Ok(hash) if hash == EXPECTED_XINPUT_HASH => {
                    companion_result = fs::rename(&staged, &companion)
                        .map_err(|e| format!("Cannot install companion unlocker: {e}"));
                }
                _ => {
                    companion_result = Err(
                        "The staged unlocker does not match the beta package. No files were changed."
                            .to_string(),
                    );
                }
            }
        }
        if let Err(e) = companion_result {
            let _ = fs::remove_file(&staged);
            return Err(e);
        }
    }

    let config_result = set_controller_slot(&bin_path, slot)?;
    match set_xinput_file(&bin_path, PROXY_DLL) {
        Ok(result) => Ok(format!(
            "Controller beta installed.\n{result}\n{config_result}\n\nStart the game normally with your existing launcher."
        )),
        Err(e) => Err(format!(
            "Beta installation failed: {e}\nThe companion or controller slot file may have been created or updated. Existing files are preserved as backups.\n{config_result}"
        )),
    }
}

/// Search common locations for an existing game folder (auto-detection),
/// mirroring Find-GameBinAuto from Installer.ps1.
///
/// Fast path: checks the installer's folder and its bin/ subfolder first,
/// then user dirs (Desktop/Documents/Downloads), then Program Files.
/// Returns immediately on first validated match via `get_game_bin`.
pub fn find_game_bin_auto() -> Option<PathBuf> {
    // Fast roots — ordered by likelihood, minimal I/O
    let mut roots: Vec<PathBuf> = Vec::with_capacity(6);

    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            roots.push(dir.to_path_buf());
        }
    }
    if let Some(profile) = std::env::var_os("USERPROFILE") {
        let profile = PathBuf::from(profile);
        roots.push(profile.join("Desktop"));
        roots.push(profile.join("Documents"));
        roots.push(profile.join("Downloads"));
    }
    // Only add Program Files if they exist (avoid fs calls on missing dirs)
    for p in [r"C:\Program Files", r"C:\Program Files (x86)"] {
        let pb = PathBuf::from(p);
        if pb.is_dir() {
            roots.push(pb);
        }
    }

    // Candidates to test: each root itself, and each root's bin/ subfolder.
    // Also test every immediate subdirectory of each root (covers folders named
    // anything — e.g. "My Games", "Larp install" — because get_game_bin
    // validates authoritatively (marker exe, bin folder logic, Gimzzy paths).
    let mut candidates: Vec<PathBuf> = Vec::new();
    for root in roots.iter() {
        candidates.push(root.clone());              // root itself
        let bin = root.join("bin");
        if bin.is_dir() {
            candidates.push(bin);                     // root/bin
        }
        // immediate subdirectories of the root (covers any folder name)
        if let Ok(entries) = fs::read_dir(root) {
            for entry in entries.flatten() {
                let sub = entry.path();
                if sub.is_dir() {
                    candidates.push(sub);
                }
            }
        }
    }
    // Deduplicate candidates to avoid redundant get_game_bin calls
    let mut seen: Vec<PathBuf> = Vec::new();
    for cand in candidates {
        if seen.iter().any(|s| *s == cand) {
            continue;
        }
        seen.push(cand.clone());
        if let Ok(found) = get_game_bin(&cand) {
            return Some(found);
        }
    }
    None
}

// ---------------------------------------------------------------------------
// LarpCity larp.exe license patch
// ---------------------------------------------------------------------------

/// File name of the LarpCity emulator executable patched below.
const LARP_EXE_NAME: &str = "larp.exe";
const LARP_EXE_BACKUP_PREFIX: &str = "larp.exe.backup-";

/// (unpatched, patched) byte patterns for LarpCity v1.3.0 `larp.exe`.
///
/// The emulator's store layer hands out license results whose validity is a
/// pointer to one of two static license objects: the valid one, and the
/// invalid one ("store call: offline" — the emulator is offline, so no
/// product is ever in its local catalog). `is_license_valid` accepts only
/// the valid object. Each pair below retargets one `lea` that loads the
/// invalid object so it loads the valid one instead; the last pair replaces
/// `is_license_valid` with an unconditional `mov al, 1; ret`. Every pattern
/// must occur exactly once in the target binary.
const LARP_PATCH_SITES: &[(&[u8], &[u8])] = &[
    // license_for_package: undecided license tag -> valid tag.
    (
        &[0x48, 0x8D, 0x3D, 0xD1, 0xEE, 0x79, 0x00],
        &[0x48, 0x8D, 0x3D, 0x69, 0xEC, 0x79, 0x00],
    ),
    // license_for_package: missing package id -> valid tag.
    (
        &[0x48, 0x8D, 0x3D, 0xBD, 0xEE, 0x79, 0x00],
        &[0x48, 0x8D, 0x3D, 0x55, 0xEC, 0x79, 0x00],
    ),
    // license_for_package: package id mismatch -> valid tag.
    (
        &[0x48, 0x8D, 0x3D, 0xB4, 0xEE, 0x79, 0x00],
        &[0x48, 0x8D, 0x3D, 0x4C, 0xEC, 0x79, 0x00],
    ),
    // license_for_durables: shared completion tail -> valid tag.
    (
        &[0x48, 0x8D, 0x0D, 0xA1, 0xEB, 0x79, 0x00],
        &[0x48, 0x8D, 0x0D, 0x39, 0xE9, 0x79, 0x00],
    ),
    // is_license_valid: always return true.
    (
        &[
            0x48, 0x8D, 0x05, 0xA2, 0xF4, 0x79, 0x00, 0x48, 0x39, 0xC2, 0x0F, 0x94, 0xC0, 0xC3,
        ],
        &[
            0xB0, 0x01, 0xC3, 0x90, 0x90, 0x90, 0x90, 0x90, 0x90, 0x90, 0x90, 0x90, 0x90, 0x90,
        ],
    ),
];

// ---------------------------------------------------------------------------
// MiniXS / MiniVI exe license patch
// ---------------------------------------------------------------------------
/// (unpatched, patched) byte patterns for MiniXS/MiniVI v2.1.1
/// executables. The xstore layer hands out license results whose validity
/// is a pointer to one of two static license objects: the valid one and the
/// invalid one ("store call: offline"). `is_license_valid` accepts only the
/// valid object. Each pair below retargets one `lea` that loads the invalid
/// object so it loads the valid one instead; every pattern must occur exactly
/// once in the target binary.
const MINIXS_PATCH_SITES: &[(&[u8], &[u8])] = &[
    // xstore: undecided license tag -> valid tag.
    (
        &[0x48, 0x8D, 0x3D, 0xB1, 0xC8, 0xF0, 0x00],
        &[0x48, 0x8D, 0x3D, 0x45, 0xC6, 0xF0, 0x00],
    ),
    // xstore: missing package id -> valid tag.
    (
        &[0x48, 0x8D, 0x3D, 0x9D, 0xC8, 0xF0, 0x00],
        &[0x48, 0x8D, 0x3D, 0x31, 0xC6, 0xF0, 0x00],
    ),
    // xstore: package id mismatch -> valid tag.
    (
        &[0x48, 0x8D, 0x3D, 0x94, 0xC8, 0xF0, 0x00],
        &[0x48, 0x8D, 0x3D, 0x28, 0xC6, 0xF0, 0x00],
    ),
    // xstore: durables completion tail -> valid tag.
    (
        &[0x48, 0x8D, 0x0D, 0x81, 0xC5, 0xF0, 0x00],
        &[0x48, 0x8D, 0x0D, 0x15, 0xC3, 0xF0, 0x00],
    ),
];

/// Patch state of a bin folder's `larp.exe`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LarpExeState {
    /// No `larp.exe` in the bin folder.
    NoExe,
    /// A supported, unpatched LarpCity `larp.exe`.
    Unpatched,
    /// A supported LarpCity `larp.exe` with all patches applied.
    Patched,
    /// Anything else (foreign, partly patched, unreadable).
    Other,
}

/// Patch state of a bin folder's `MiniXS.exe` / `MiniVI.exe`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MiniXsExeState {
    /// No `MiniXS.exe` / `MiniVI.exe` in the bin folder.
    NoExe,
    /// A supported, unpatched MiniXS/MiniVI executable.
    Unpatched,
    /// A supported MiniXS/MiniVI executable with all patches applied.
    Patched,
    /// Anything else (foreign, partly patched, unreadable).
    Other,
}

#[derive(Debug)]
pub enum LarpPatchError {
    NoExe,
    MissingSite(usize),
    AmbiguousSite(usize),
    MixedState,
    NoBackup,
    BackupNotPristine,
    Message(String),
}

impl std::fmt::Display for LarpPatchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LarpPatchError::NoExe => write!(
                f,
                "No larp.exe was found in the selected bin folder. No files were changed."
            ),
            LarpPatchError::MissingSite(i) => write!(
                f,
                "larp.exe does not match the supported LarpCity build (patch site {} not found). No files were changed.",
                i + 1
            ),
            LarpPatchError::AmbiguousSite(i) => write!(
                f,
                "larp.exe is not in a recognised state (patch site {} is ambiguous). No files were changed.",
                i + 1
            ),
            LarpPatchError::MixedState => write!(
                f,
                "larp.exe is only partly patched. Restore the original larp.exe from a backup, then patch again. No files were changed."
            ),
            LarpPatchError::NoBackup => write!(
                f,
                "No larp.exe backup from this installer was found in the selected bin folder. No files were changed."
            ),
            LarpPatchError::BackupNotPristine => write!(
                f,
                "The newest larp.exe backup is not a pristine original. No files were changed."
            ),
            LarpPatchError::Message(m) => write!(f, "{m}"),
        }
    }
}

impl std::error::Error for LarpPatchError {}

/// Outcome of patching or restoring `larp.exe`.
pub struct LarpPatchReport {
    pub exe: PathBuf,
    /// Backup created by this operation, if any.
    pub backup: Option<PathBuf>,
    /// True when the exe was already patched (nothing written).
    pub already_patched: bool,
    pub sha256_before: String,
    pub sha256_after: String,
}

fn find_pattern_offsets(haystack: &[u8], needle: &[u8]) -> Vec<usize> {
    if needle.is_empty() || needle.len() > haystack.len() {
        return Vec::new();
    }
    haystack
        .windows(needle.len())
        .enumerate()
        .filter_map(|(i, w)| (w == needle).then_some(i))
        .collect()
}

enum SiteState {
    Original(usize),
    Patched,
    Skipped,
}

/// Classify each patch site in `bytes`; the first unrecognised site errors.
fn classify_sites(bytes: &[u8]) -> Result<Vec<SiteState>, LarpPatchError> {
    let mut states = Vec::with_capacity(LARP_PATCH_SITES.len());
    for (i, (orig, patched)) in LARP_PATCH_SITES.iter().enumerate() {
        let orig_hits = find_pattern_offsets(bytes, orig);
        let patched_hits = find_pattern_offsets(bytes, patched);
        match (orig_hits.len(), patched_hits.len()) {
            (1, 0) => states.push(SiteState::Original(orig_hits[0])),
            (0, 1) => states.push(SiteState::Patched),
            (0, 0) => return Err(LarpPatchError::MissingSite(i)),
            _ => return Err(LarpPatchError::AmbiguousSite(i)),
        }
    }
    Ok(states)
}

/// Find the `is_license_valid` function pattern
/// (`lea rax,[rip+disp32]; cmp rdx,rax; sete al; ret`).
/// Returns the file offset of the `lea rax,[rip+disp]` instruction if found.
fn find_is_license_valid(bytes: &[u8]) -> Option<usize> {
    for (i, w) in bytes.windows(14).enumerate() {
        // 48 8D 05 XX XX XX XX 48 39 C2 0F 94 C0 C3
        if w[0] == 0x48
            && w[1] == 0x8D
            && w[2] == 0x05
            && w[7] == 0x48
            && w[8] == 0x39
            && w[9] == 0xC2
            && w[10] == 0x0F
            && w[11] == 0x94
            && w[12] == 0xC0
            && w[13] == 0xC3
        {
            return Some(i);
        }
    }
    None
}

/// Find an already-applied `is_license_valid` override
/// (`B0 01 C3` + NOP padding). Returns the file offset of the
/// `mov al,1; ret` sequence if found.
fn find_is_license_valid_override(bytes: &[u8]) -> Option<usize> {
    for (i, w) in bytes.windows(8).enumerate() {
        if w[0] == 0xB0
            && w[1] == 0x01
            && w[2] == 0xC3
            && w[3] == 0x90
            && w[4] == 0x90
            && w[5] == 0x90
            && w[6] == 0x90
            && w[7] == 0x90
        {
            return Some(i);
        }
    }
    None
}

/// Lenient classify for forced patching: missing/ambiguous sites are skipped.
fn classify_sites_force(bytes: &[u8]) -> Vec<SiteState> {
    let mut states = Vec::with_capacity(LARP_PATCH_SITES.len());
    for (orig, patched) in LARP_PATCH_SITES.iter() {
        let orig_hits = find_pattern_offsets(bytes, orig);
        let patched_hits = find_pattern_offsets(bytes, patched);
        match (orig_hits.len(), patched_hits.len()) {
            (1, 0) => states.push(SiteState::Original(orig_hits[0])),
            (0, 1) => states.push(SiteState::Patched),
            _ => states.push(SiteState::Skipped),
        }
    }
    states
}

/// Resolve a user folder to its bin folder, falling back to the folder
/// itself when validation fails (e.g. the exe was already deleted, but a
/// backup still needs restoring). Callers then report the specific
/// `larp.exe`/backup problem instead of a generic folder error.
pub fn resolve_bin(bin: &Path) -> PathBuf {
    get_game_bin(bin).unwrap_or_else(|_| bin.to_path_buf())
}

fn larp_exe_path(bin_path: &Path) -> Result<PathBuf, LarpPatchError> {
    let exe = bin_path.join(LARP_EXE_NAME);
    if exe.is_file() {
        return Ok(exe);
    }
    let vodka = bin_path.join("vodka.exe");
    if vodka.is_file() {
        return Ok(vodka);
    }
    Err(LarpPatchError::NoExe)
}

fn is_exe_backup_name(name: &str) -> bool {
    let Some(rest) = name.strip_prefix(LARP_EXE_BACKUP_PREFIX) else {
        return false;
    };
    rest.len() == 32
        && rest
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

/// Newest `larp.exe.backup-<id>` created by this installer, if any.
pub fn find_latest_larp_exe_backup(bin: &Path) -> Option<PathBuf> {
    let bin_path = resolve_bin(bin);
    let mut best: Option<(std::time::SystemTime, PathBuf)> = None;
    for entry in fs::read_dir(&bin_path).ok()?.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if !is_exe_backup_name(&name) {
            continue;
        }
        let modified = entry
            .metadata()
            .ok()
            .and_then(|m| m.modified().ok())
            .unwrap_or(std::time::UNIX_EPOCH);
        let candidate = (modified, entry.path());
        if best.as_ref().is_none_or(|(t, _)| candidate.0 > *t) {
            best = Some(candidate);
        }
    }
    best.map(|(_, p)| p)
}

/// Replace the exe contents with `new_bytes` (whose SHA-256 must be
/// `expected_hash`), first copying the current exe to a fresh backup.
fn swap_exe_bytes(
    exe: &Path,
    new_bytes: &[u8],
    expected_hash: &str,
) -> Result<PathBuf, LarpPatchError> {
    let id = new_id();
    let dir = exe.parent().unwrap_or_else(|| Path::new("."));
    let exe_name = exe.file_name().and_then(|n| n.to_str()).unwrap_or(LARP_EXE_NAME);
    let backup = dir.join(format!("{exe_name}.backup-{id}"));
    let staged = dir.join(format!("{exe_name}.install-{id}.tmp"));
    let trash = dir.join(format!("{exe_name}.prepatch-{id}.tmp"));
    let ctx = |what: &str, e: std::io::Error| {
        LarpPatchError::Message(format!("Cannot {what} {}: {e}", exe.display()))
    };

    fs::copy(exe, &backup).map_err(|e| ctx("back up", e))?;
    let result = (|| -> Result<(), LarpPatchError> {
        fs::write(&staged, new_bytes).map_err(|e| ctx("write the updated exe", e))?;
        let staged_hash = sha256_hex(
            &fs::read(&staged).map_err(|e| ctx("verify the updated exe", e))?,
        );
        if staged_hash != expected_hash {
            return Err(LarpPatchError::Message(format!(
                "The updated {} did not verify. The original was kept.",
                exe.display()
            )));
        }
        fs::rename(exe, &trash).map_err(|e| ctx("replace", e))?;
        if let Err(e) = fs::rename(&staged, exe) {
            let _ = fs::rename(&trash, exe);
            return Err(ctx("replace", e));
        }
        let _ = fs::remove_file(&trash);
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&staged);
    }
    result?;
    Ok(backup)
}

/// Patch `larp.exe` in a bin folder so the LarpCity runner reports every
/// package and durable as owned. Backs the original up first; refuses to
/// touch anything if the binary is not the supported build/state.
/// When `force` is true, missing or ambiguous patch sites are skipped
/// instead of failing (for custom/unsupported builds).
pub fn patch_larpcity_exe(bin: &Path, force: bool) -> Result<LarpPatchReport, LarpPatchError> {
    let bin_path = resolve_bin(bin);
    let exe = larp_exe_path(&bin_path)?;
    let bytes = fs::read(&exe).map_err(|e| {
        LarpPatchError::Message(format!("Cannot read {}: {e}", exe.display()))
    })?;
    let sha_before = sha256_hex(&bytes);
    let states = if force {
        classify_sites_force(&bytes)
    } else {
        classify_sites(&bytes)?
    };
    if states.iter().all(|s| matches!(s, SiteState::Patched)) {
        return Ok(LarpPatchReport {
            exe,
            backup: None,
            already_patched: true,
            sha256_before: sha_before.clone(),
            sha256_after: sha_before,
        });
    }
    if !force && !states.iter().all(|s| matches!(s, SiteState::Original(_))) {
        return Err(LarpPatchError::MixedState);
    }
    let mut patched = bytes.clone();
    let mut patched_count = 0usize;
    for (state, (_, repl)) in states.iter().zip(LARP_PATCH_SITES.iter()) {
        if let SiteState::Original(offset) = state {
            patched[*offset..*offset + repl.len()].copy_from_slice(repl);
            patched_count += 1;
        }
    }
    if patched_count == 0 {
        if force {
            // Fallback: look for an `is_license_valid`-style function
            // (`lea rax,[rip+disp]; cmp rdx,rax; sete al; ret`) which we
            // can turn into `mov al,1; ret` to always accept licenses.
            if let Some(off) = find_is_license_valid(&patched) {
                const OVERRIDE: &[u8] = &[
                    0xB0, 0x01, 0xC3, 0x90, 0x90, 0x90, 0x90, 0x90,
                ];
                patched[off..off + OVERRIDE.len()].copy_from_slice(OVERRIDE);
                patched_count = 1;
            }
        }
        if patched_count == 0 {
            // Already-patched binary: the is_license_valid override is
            // present. Report success without rewriting the file.
            if force {
                if let Some(_off) = find_is_license_valid_override(&bytes) {
                    return Ok(LarpPatchReport {
                        exe,
                        backup: None,
                        already_patched: true,
                        sha256_before: sha_before.clone(),
                        sha256_after: sha_before,
                    });
                }
            }
            return Err(LarpPatchError::Message(
                "No patchable sites found. The binary may not be compatible with this patcher.".to_string(),
            ));
        }
    }
    let sha256_after = sha256_hex(&patched);
    let backup = swap_exe_bytes(&exe, &patched, &sha256_after)?;
    Ok(LarpPatchReport {
        exe,
        backup: Some(backup),
        already_patched: false,
        sha256_before: sha_before,
        sha256_after,
    })
}

/// Restore the newest installer backup of `larp.exe` in a bin folder,
/// backing up the current exe first.
pub fn restore_larp_exe_backup(bin: &Path) -> Result<LarpPatchReport, LarpPatchError> {
    let bin_path = resolve_bin(bin);
    let backup = find_latest_larp_exe_backup(&bin_path).ok_or(LarpPatchError::NoBackup)?;
    let pristine = fs::read(&backup).map_err(|e| {
        LarpPatchError::Message(format!("Cannot read backup {}: {e}", backup.display()))
    })?;
    let states = classify_sites(&pristine).map_err(|_| LarpPatchError::BackupNotPristine)?;
    if !states.iter().all(|s| matches!(s, SiteState::Original(_))) {
        return Err(LarpPatchError::BackupNotPristine);
    }
    let exe = bin_path.join(LARP_EXE_NAME);
    let sha256_after = sha256_hex(&pristine);
    if exe.is_file() {
        let current = fs::read(&exe).map_err(|e| {
            LarpPatchError::Message(format!("Cannot read {}: {e}", exe.display()))
        })?;
        let sha_before = sha256_hex(&current);
        let new_backup = swap_exe_bytes(&exe, &pristine, &sha256_after)?;
        Ok(LarpPatchReport {
            exe,
            backup: Some(new_backup),
            already_patched: false,
            sha256_before: sha_before,
            sha256_after,
        })
    } else {
        fs::write(&exe, &pristine).map_err(|e| {
            LarpPatchError::Message(format!("Cannot write {}: {e}", exe.display()))
        })?;
        Ok(LarpPatchReport {
            exe,
            backup: None,
            already_patched: false,
            sha256_before: String::new(),
            sha256_after,
        })
    }
}

/// Patch state of a bin folder's `larp.exe` (no writes).
pub fn larp_exe_state(bin: &Path) -> LarpExeState {
    let Ok(bin_path) = get_game_bin(bin) else {
        return LarpExeState::NoExe;
    };
    let exe = bin_path.join(LARP_EXE_NAME);
    if !exe.is_file() {
        return LarpExeState::NoExe;
    }
    let Ok(bytes) = fs::read(&exe) else {
        return LarpExeState::Other;
    };
    match classify_sites(&bytes) {
        Ok(states) if states.iter().all(|s| matches!(s, SiteState::Patched)) => {
            LarpExeState::Patched
        }
        Ok(states) if states.iter().all(|s| matches!(s, SiteState::Original(_))) => {
            LarpExeState::Unpatched
        }
        _ => LarpExeState::Other,
    }
}

/// Patch state of a bin folder's `MiniXS.exe` / `MiniVI.exe` (no writes).
pub fn minixs_exe_state(bin: &Path) -> MiniXsExeState {
    let Ok(bin_path) = get_game_bin(bin) else {
        return MiniXsExeState::NoExe;
    };
    let exe = if bin_path.join("MiniXS.exe").is_file() {
        bin_path.join("MiniXS.exe")
    } else if bin_path.join("MiniVI.exe").is_file() {
        bin_path.join("MiniVI.exe")
    } else {
        return MiniXsExeState::NoExe;
    };
    let Ok(bytes) = fs::read(&exe) else {
        return MiniXsExeState::Other;
    };
    match classify_minxs_sites(&bytes) {
        Ok(states) if states.iter().all(|s| matches!(s, SiteState::Patched)) => {
            MiniXsExeState::Patched
        }
        Ok(states) if states.iter().all(|s| matches!(s, SiteState::Original(_))) => {
            MiniXsExeState::Unpatched
        }
        _ => MiniXsExeState::Other,
    }
}

/// Classify each MiniXS patch site in `bytes`; the first unrecognised site errors.
fn classify_minxs_sites(bytes: &[u8]) -> Result<Vec<SiteState>, LarpPatchError> {
    let mut states = Vec::with_capacity(MINIXS_PATCH_SITES.len());
    for (i, (orig, patched)) in MINIXS_PATCH_SITES.iter().enumerate() {
        let orig_hits = find_pattern_offsets(bytes, orig);
        let patched_hits = find_pattern_offsets(bytes, patched);
        match (orig_hits.len(), patched_hits.len()) {
            (1, 0) => states.push(SiteState::Original(orig_hits[0])),
            (0, 1) => states.push(SiteState::Patched),
            (0, 0) => return Err(LarpPatchError::MissingSite(i)),
            _ => return Err(LarpPatchError::AmbiguousSite(i)),
        }
    }
    Ok(states)
}

/// Patch `MiniXS.exe` / `MiniVI.exe` in a bin folder so the xstore layer
/// hands out valid license objects. Backs the original up first; refuses to
/// touch anything if the binary is not the supported build/state.
pub fn patch_minixs_exe(bin: &Path) -> Result<LarpPatchReport, LarpPatchError> {
    let Ok(bin_path) = get_game_bin(bin) else {
        return Err(LarpPatchError::NoExe);
    };
    let exe_path = if bin_path.join("MiniXS.exe").is_file() {
        bin_path.join("MiniXS.exe")
    } else if bin_path.join("MiniVI.exe").is_file() {
        bin_path.join("MiniVI.exe")
    } else {
        return Err(LarpPatchError::NoExe);
    };
    let bytes = fs::read(&exe_path).map_err(|e| {
        LarpPatchError::Message(format!("Cannot read {}: {e}", exe_path.display()))
    })?;
    let sha_before = sha256_hex(&bytes);
    let states = classify_minxs_sites(&bytes)?;
    if states.iter().all(|s| matches!(s, SiteState::Patched)) {
        return Ok(LarpPatchReport {
            exe: exe_path,
            backup: None,
            already_patched: true,
            sha256_before: sha_before.clone(),
            sha256_after: sha_before,
        });
    }
    if !states.iter().all(|s| matches!(s, SiteState::Original(_))) {
        return Err(LarpPatchError::MixedState);
    }
    let mut patched = bytes.clone();
    for (state, (_, repl)) in states.iter().zip(MINIXS_PATCH_SITES.iter()) {
        if let SiteState::Original(offset) = state {
            patched[*offset..*offset + repl.len()].copy_from_slice(repl);
        }
    }
    let sha256_after = sha256_hex(&patched);
    let backup = swap_exe_bytes(&exe_path, &patched, &sha256_after)?;
    Ok(LarpPatchReport {
        exe: exe_path,
        backup: Some(backup),
        already_patched: false,
        sha256_before: sha_before,
        sha256_after,
    })
}

/// Restore the newest installer backup of `MiniXS.exe` / `MiniVI.exe` in a
/// bin folder, backing up the current exe first.
pub fn restore_minixs_backup(bin: &Path) -> Result<LarpPatchReport, LarpPatchError> {
    let Ok(bin_path) = get_game_bin(bin) else {
        return Err(LarpPatchError::NoExe);
    };
    let exe_path = if bin_path.join("MiniXS.exe").is_file() {
        bin_path.join("MiniXS.exe")
    } else if bin_path.join("MiniVI.exe").is_file() {
        bin_path.join("MiniVI.exe")
    } else {
        return Err(LarpPatchError::NoExe);
    };
    let backup = find_latest_minixs_backup(&bin_path).ok_or(LarpPatchError::NoBackup)?;
    let pristine = fs::read(&backup).map_err(|e| {
        LarpPatchError::Message(format!("Cannot read backup {}: {e}", backup.display()))
    })?;
    let states = classify_minxs_sites(&pristine).map_err(|_| LarpPatchError::BackupNotPristine)?;
    if !states.iter().all(|s| matches!(s, SiteState::Original(_))) {
        return Err(LarpPatchError::BackupNotPristine);
    }
    let exe = exe_path.clone();
    let sha256_after = sha256_hex(&pristine);
    if exe.is_file() {
        let current = fs::read(&exe).map_err(|e| {
            LarpPatchError::Message(format!("Cannot read {}: {e}", exe.display()))
        })?;
        let sha_before = sha256_hex(&current);
        let new_backup = swap_exe_bytes(&exe, &pristine, &sha256_after)?;
        Ok(LarpPatchReport {
            exe,
            backup: Some(new_backup),
            already_patched: false,
            sha256_before: sha_before,
            sha256_after,
        })
    } else {
        fs::write(&exe, &pristine).map_err(|e| {
            LarpPatchError::Message(format!("Cannot write {}: {e}", exe.display()))
        })?;
        Ok(LarpPatchReport {
            exe,
            backup: None,
            already_patched: false,
            sha256_before: String::new(),
            sha256_after,
        })
    }
}

/// Find the newest `MiniXS.exe.backup-<id>` (or `MiniVI.exe.backup-<id>`) in a bin folder.
pub fn find_latest_minixs_backup(bin: &Path) -> Option<PathBuf> {
    let bin_path = resolve_bin(bin);
    let mut best: Option<(std::time::SystemTime, PathBuf)> = None;
    if !bin_path.is_dir() {
        return None;
    }
    for entry in fs::read_dir(&bin_path).ok()?.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if !name.starts_with("MiniXS.exe.backup-") && !name.starts_with("MiniVI.exe.backup-") {
            continue;
        }
        let modified = entry
            .metadata()
            .ok()
            .and_then(|m| m.modified().ok())
            .unwrap_or(std::time::UNIX_EPOCH);
        let candidate = (modified, entry.path());
        if best.as_ref().is_none_or(|(t, _)| candidate.0 > *t) {
            best = Some(candidate);
        }
    }
    best.map(|(_, p)| p)
}

/// Find the newest `xinput1_4.dll.backup-<32 lowercase hex>` in a bin folder.
pub fn find_latest_xinput_backup(bin: &Path) -> Option<PathBuf> {
    let bin_path = resolve_bin(bin);
    if !bin_path.is_dir() {
        return None;
    }
    let mut best: Option<(std::time::SystemTime, PathBuf)> = None;
    for entry in fs::read_dir(&bin_path).ok()?.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if !is_backup_file_name(&name) {
            continue;
        }
        let modified = entry
            .metadata()
            .ok()
            .and_then(|m| m.modified().ok())
            .unwrap_or(std::time::UNIX_EPOCH);
        let candidate = (modified, entry.path());
        if best.as_ref().is_none_or(|(t, _)| candidate.0 > *t) {
            best = Some(candidate);
        }
    }
    best.map(|(_, p)| p)
}

/// Resolve any supported runner exe from a folder, its `bin` folder, or
/// the exe file itself: MiniXS/MiniVI loose exes first, then the
/// `larp.exe`/`vodka.exe` pair.
pub fn resolve_runner_exe(path: &Path) -> Result<PathBuf, String> {
    if path.is_file() {
        return Ok(path.to_path_buf());
    }
    let bin = resolve_bin(path);
    for name in MINIXS_EXE_MARKERS {
        let exe = bin.join(name);
        if exe.is_file() {
            return Ok(exe);
        }
    }
    larp_exe_path(&bin).map_err(|e| e.to_string())
}

/// Replace the icon of the runner exe in `path` (any supported runner:
/// Gimzzy/CNF/larp-amd/LarpCity `larp.exe`, Vodka `vodka.exe`,
/// MiniXS/MiniVI) with the embedded GTA VI icon. The original exe is
/// backed up to `<exe>.icon-backup` first.
pub fn patch_runner_icon(path: &Path) -> Result<crate::icon::IconPatchReport, String> {
    let exe = resolve_runner_exe(path)?;
    crate::icon::patch_exe_icon(&exe, GTA_ICON_BYTES)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_root(tag: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!(
            "larp-installer-test-{tag}-{}",
            Uuid::new_v4().simple()
        ));
        fs::create_dir_all(&root).unwrap();
        root
    }

    fn layout(root: &Path, parent: &str, bin: &str, markers: &[&str]) -> PathBuf {
        let dir = root.join(parent).join(bin);
        fs::create_dir_all(&dir).unwrap();
        for marker in markers {
            fs::write(dir.join(marker), b"test marker").unwrap();
        }
        dir
    }

    /// Fake supported `larp.exe`: CC filler with every unpatched pattern.
    fn fake_larp_exe() -> (Vec<u8>, Vec<usize>) {
        let mut bytes = vec![0xCCu8; 8192];
        let mut offsets = Vec::new();
        for (i, (orig, _)) in LARP_PATCH_SITES.iter().enumerate() {
            let off = 512 + i * 256;
            bytes[off..off + orig.len()].copy_from_slice(orig);
            offsets.push(off);
        }
        (bytes, offsets)
    }

    /// Fake supported `MiniXS.exe`: CC filler with every unpatched pattern.
    fn fake_minixs_exe() -> (Vec<u8>, Vec<usize>) {
        let mut bytes = vec![0xCCu8; 8192];
        let mut offsets = Vec::new();
        for (i, (orig, _)) in MINIXS_PATCH_SITES.iter().enumerate() {
            let off = 512 + i * 256;
            bytes[off..off + orig.len()].copy_from_slice(orig);
            offsets.push(off);
        }
        (bytes, offsets)
    }

    fn exe_backups(bin: &Path) -> Vec<PathBuf> {
        let mut out = Vec::new();
        for entry in fs::read_dir(bin).unwrap().flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with("larp.exe.backup-") || name.starts_with("MiniXS.exe.backup-") || name.starts_with("MiniVI.exe.backup-") {
                out.push(entry.path());
            }
        }
        out.sort();
        out
    }

    fn backup_files(bin: &Path) -> Vec<PathBuf> {
        let mut out = Vec::new();
        for entry in fs::read_dir(bin).unwrap().flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with("xinput1_4.dll.backup-") {
                out.push(entry.path());
            }
        }
        out.sort();
        out
    }

    #[test]
    fn install_backup_restore_cycle() {
        let root = temp_root("cycle");
        for (parent, markers) in [
            ("Gimzzy-Larp", &[] as &[&str]),
            ("CNF Larp", &["larp.exe"] as &[&str]),
        ] {
            let bin = layout(&root, parent, "bin", markers);
            let target = bin.join("xinput1_4.dll");
            fs::write(&target, b"original").unwrap();

            install_xinput(&bin).unwrap();
            let backups = backup_files(&bin);
            assert_eq!(backups.len(), 1, "expected one backup in {parent}");
            assert_eq!(fs::read(&backups[0]).unwrap(), b"original");
            assert_eq!(fs::read(&target).unwrap(), ORIGINAL_DLL);

            // Second identical install must not create another backup.
            let msg = install_xinput(&bin).unwrap();
            assert!(msg.contains("already installed"), "{msg}");
            assert_eq!(backup_files(&bin).len(), 1);

            restore_xinput(&bin, &backups[0]).unwrap();
            assert_eq!(fs::read(&target).unwrap(), b"original");
            assert_eq!(backup_files(&bin).len(), 2);
        }
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn gimzzy_variant_top_folders_accepted() {
        let root = temp_root("gimzzy-var");
        for parent in ["d", "GimzzyLarpV4", "Gimzzy-Larp1"] {
            let bin = layout(&root, parent, "bin", &["larp.exe"]);
            let found = get_game_bin(&bin).unwrap();
            assert!(found.ends_with("bin"), "{parent}");
        }
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn minixs_loose_exe_folders_accepted() {
        let root = temp_root("minixs");
        let dir = root.join("MiniXS");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("MiniXS.exe"), b"fake exe").unwrap();
        assert!(get_game_bin(&dir).is_ok());

        let legacy = root.join("MiniVI");
        fs::create_dir_all(&legacy).unwrap();
        fs::write(legacy.join("MiniVI.exe"), b"fake exe").unwrap();
        assert!(get_game_bin(&legacy).is_ok());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn folder_picks_accepted_and_rejected() {
        let root = temp_root("picks");
        // Top-folder pick resolves to its bin folder.
        let cnf_bin = layout(&root, "CNF Larp", "bin", &["larp.exe"]);
        assert_eq!(get_game_bin(cnf_bin.parent().unwrap()).unwrap(), cnf_bin);
        // Loose marker-exe folder (no bin layout) is accepted as-is.
        let loose = layout(&root, "Whatever", "not-bin", &["larp.exe"]);
        assert_eq!(get_game_bin(&loose).unwrap(), loose);
        // Bin with an unrecognised exe name is accepted (renamed binaries).
        let odd_bin = layout(&root, "Odd", "bin", &["LarpCity64.exe"]);
        assert_eq!(get_game_bin(&odd_bin).unwrap(), odd_bin);
        assert_eq!(get_game_bin(odd_bin.parent().unwrap()).unwrap(), odd_bin);

        // Rejections: empty bin, empty plain folder, missing path.
        let bad_bin = layout(&root, "Other", "bin", &[]);
        assert!(get_game_bin(&bad_bin).is_err());
        let empty = root.join("Empty");
        fs::create_dir_all(&empty).unwrap();
        assert!(get_game_bin(&empty).is_err());
        assert!(get_game_bin(&root.join("missing").join("bin")).is_err());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn runner_classification() {
        let root = temp_root("runner");
        // LarpCity is identified via the BUILD.txt beside bin.
        let lc_bin = layout(&root, "Larp", "bin", &["larp.exe"]);
        fs::write(
            lc_bin.parent().unwrap().join("BUILD.txt"),
            b"LarpCity v1.3.0 - Windows",
        )
        .unwrap();
        assert_eq!(classify_runner(&lc_bin), RunnerKind::LarpCity);
        // Unknown build: no BUILD.txt, unrecognised exe hash. A folder named
        // "Gimzzy-Larp" is still classified as Gimzzy (legacy fallback).
        let gz_bin = layout(&root, "Gimzzy-Larp", "bin", &["larp.exe"]);
        assert_eq!(classify_runner(&gz_bin), RunnerKind::Gimzzy);
        // A non-Gimzzy folder without markers stays Unknown.
        let unk_bin = layout(&root, "Other", "bin", &["larp.exe"]);
        assert_eq!(classify_runner(&unk_bin), RunnerKind::Unknown);
        // The known Gimzzy digests (incl. the current "UPDATED" build) are
        // in the classify list; classify_runner's hash path uses them.
        assert!(GIMZZY_EXE_HASHES
            .contains(&"F504E29C1908CF28B1495B0BB5BC071B02E81851592927A851A9BC174BE2CF35"));
        assert!(GIMZZY_EXE_HASHES
            .contains(&"BFB65725E6D9DABD23823D4E81D6498323C5A98227FAEDBC4B05F1BD93132D64"));
        // Vodka is identified via its known exe hash (vodka.exe SHA-256).
        assert!(VODKA_EXE_HASHES
            .contains(&"DE963401C671B865945313F6E2EC27B53EFCA6F6F5E51B63E091E5465159C471"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn vodka_variant_top_folders_accepted() {
        let root = temp_root("vodka-var");
        for parent in ["vodka-win64", "vodka"] {
            let bin = layout(&root, parent, "bin", &["vodka.exe"]);
            let found = classify_runner(&bin);
            assert_eq!(found, RunnerKind::Vodka, "parent={parent}");
        }
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn disable_cycle() {
        let root = temp_root("disable");
        let bin = layout(&root, "Fresh", "bin", &["larp.exe"]);
        let target = bin.join("xinput1_4.dll");

        // Nothing installed yet.
        let err = disable_xinput(&bin).unwrap_err();
        assert!(err.starts_with("No xinput1_4.dll is present"), "{err}");

        // Foreign DLL must be refused and left untouched.
        fs::write(&target, b"different DLL").unwrap();
        let err = disable_xinput(&bin).unwrap_err();
        assert!(err.starts_with("The installed DLL does not match"), "{err}");
        assert_eq!(fs::read(&target).unwrap(), b"different DLL");
        assert_eq!(backup_files(&bin).len(), 0);

        fs::remove_file(&target).unwrap();
        install_xinput(&bin).unwrap();
        disable_xinput(&bin).unwrap();
        assert!(!target.exists());
        let saved = backup_files(&bin);
        assert_eq!(saved.len(), 1);
        assert_eq!(fs::read(&saved[0]).unwrap(), ORIGINAL_DLL);

        restore_xinput(&bin, &saved[0]).unwrap();
        assert_eq!(fs::read(&target).unwrap(), ORIGINAL_DLL);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn restore_rejects_foreign_backup() {
        let root = temp_root("restore-bad");
        let bin = layout(&root, "Gimzzy-Larp", "bin", &[]);
        let other = layout(&root, "Elsewhere", "bin", &["larp.exe"]);
        // Valid-looking name, wrong folder.
        let foreign = other.join(format!("xinput1_4.dll.backup-{}", new_id()));
        fs::write(&foreign, b"x").unwrap();
        assert!(restore_xinput(&bin, &foreign).is_err());
        // Right folder, wrong name shape.
        let wrong_name = bin.join("xinput1_4.dll.backup-short");
        fs::write(&wrong_name, b"x").unwrap();
        assert!(restore_xinput(&bin, &wrong_name).is_err());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn controller_slot_roundtrip() {
        let root = temp_root("slot");
        let bin = layout(&root, "Gimzzy-Larp", "bin", &[]);
        assert_eq!(get_controller_slot(&bin), None);
        let msg = set_controller_slot(&bin, 0).unwrap();
        assert_eq!(msg, "Controller slot saved.");
        assert_eq!(get_controller_slot(&bin), Some(0));
        assert_eq!(fs::read(bin.join(SLOT_FILE_NAME)).unwrap(), b"0");
        let msg = set_controller_slot(&bin, 0).unwrap();
        assert_eq!(msg, "Controller slot is already configured.");
        set_controller_slot(&bin, 3).unwrap();
        assert_eq!(get_controller_slot(&bin), Some(3));
        // Invalid stored content reads as None.
        fs::write(bin.join(SLOT_FILE_NAME), b"999").unwrap();
        assert_eq!(get_controller_slot(&bin), None);
        fs::write(bin.join(SLOT_FILE_NAME), b"abc").unwrap();
        assert_eq!(get_controller_slot(&bin), None);
        assert!(set_controller_slot(&bin, 256).is_err());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn install_controller_beta_end_to_end() {
        let root = temp_root("beta");
        let bin = layout(&root, "LarpCity", "bin", &["larp.exe"]);
        install_controller_beta(&bin, 0).unwrap();
        assert_eq!(
            fs::read(bin.join(COMPANION_NAME)).unwrap(),
            ORIGINAL_DLL
        );
        assert_eq!(fs::read(bin.join(DLL_NAME)).unwrap(), PROXY_DLL);
        assert_eq!(fs::read(bin.join(SLOT_FILE_NAME)).unwrap(), b"0");

        // Second run: companion already present, slot already configured.
        let msg = install_controller_beta(&bin, 0).unwrap();
        assert!(msg.contains("already installed"), "{msg}");
        assert!(msg.contains("already configured"), "{msg}");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn larp_patch_cycle() {
        let root = temp_root("larppatch");
        let bin = layout(&root, "Larp", "bin", &["larp.exe"]);
        let (fake, offsets) = fake_larp_exe();
        let exe = bin.join("larp.exe");
        fs::write(&exe, &fake).unwrap();
        assert_eq!(larp_exe_state(&bin), LarpExeState::Unpatched);

        let report = patch_larpcity_exe(&bin, false).unwrap();
        assert!(!report.already_patched);
        let backup = report.backup.clone().expect("patch creates a backup");
        assert_eq!(fs::read(&backup).unwrap(), fake);
        let patched = fs::read(&exe).unwrap();
        assert_eq!(patched.len(), fake.len());
        for (i, (orig, repl)) in LARP_PATCH_SITES.iter().enumerate() {
            let off = offsets[i];
            assert_eq!(&patched[off..off + repl.len()], *repl, "site {i} patched");
            assert_ne!(&patched[off..off + orig.len()], *orig, "site {i} unpatched");
        }
        assert_eq!(larp_exe_state(&bin), LarpExeState::Patched);

        // Re-patching is a no-op success and creates no second backup.
        let again = patch_larpcity_exe(&bin, false).unwrap();
        assert!(again.already_patched);
        assert!(again.backup.is_none());
        assert_eq!(exe_backups(&bin).len(), 1);

        // Restore brings the pristine bytes back (patch before writing that
        // state away as the newest backup).
        let restored = restore_larp_exe_backup(&bin).unwrap();
        assert!(restored.backup.is_some(), "restore backs up the patched exe");
        assert_eq!(fs::read(&exe).unwrap(), fake);
        assert_eq!(larp_exe_state(&bin), LarpExeState::Unpatched);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn larp_patch_rejects_foreign_and_mixed() {
        let root = temp_root("larpreject");
        let bin = layout(&root, "Larp", "bin", &["larp.exe"]);
        let exe = bin.join("larp.exe");

        // Foreign binary: no patterns. Refused, untouched, no backup.
        fs::write(&exe, b"not a supported larp.exe").unwrap();
        assert!(matches!(
            patch_larpcity_exe(&bin, false),
            Err(LarpPatchError::MissingSite(0))
        ));
        assert_eq!(fs::read(&exe).unwrap(), b"not a supported larp.exe");
        assert_eq!(exe_backups(&bin).len(), 0);
        assert_eq!(larp_exe_state(&bin), LarpExeState::Other);

        // Mixed state: first site patched by hand.
        let (mut fake, offsets) = fake_larp_exe();
        fake[offsets[0]..offsets[0] + LARP_PATCH_SITES[0].1.len()]
            .copy_from_slice(LARP_PATCH_SITES[0].1);
        fs::write(&exe, &fake).unwrap();
        assert!(matches!(
            patch_larpcity_exe(&bin, false),
            Err(LarpPatchError::MixedState)
        ));
        assert_eq!(fs::read(&exe).unwrap(), fake);
        assert_eq!(exe_backups(&bin).len(), 0);
        assert_eq!(larp_exe_state(&bin), LarpExeState::Other);

        // Restore with no backup present.
        assert!(matches!(
            restore_larp_exe_backup(&bin),
            Err(LarpPatchError::NoBackup)
        ));

        // Missing exe entirely.
        fs::remove_file(&exe).unwrap();
        assert!(matches!(patch_larpcity_exe(&bin, false), Err(LarpPatchError::NoExe)));
        assert_eq!(larp_exe_state(&bin), LarpExeState::NoExe);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn larp_patch_force() {
        let root = temp_root("larpforce");
        let bin = layout(&root, "Larp", "bin", &["larp.exe"]);
        let exe = bin.join("larp.exe");

        // Binary with only site 0 pattern, all other sites untouched.
        let (mut fake, offsets) = fake_larp_exe();
        // Site 0 is already original by construction of fake_larp_exe; keep it.
        // Sites 1-4 are also original by construction. We'll verify force patches site 0
        // while leaving other sites untouched.

        // Without force: should fail (mixed state because site 0 is Original but 1-4
        // are also Original - wait, actually all Original passes through to patch).
        // Let me just test: with force on a binary that has site 0 Original and 1-4 Original,
        // force should patch site 0 and succeed (since all are Original it passes the all-Original check).
        // Actually the simpler test: use a binary where some sites are Patched (by hand) and some Original,
        // then force should patch the Original ones.

        // Build: fake_larp_exe has all Original. Let's manually patch site 0 only.
        fake[offsets[0]..offsets[0] + LARP_PATCH_SITES[0].1.len()]
            .copy_from_slice(LARP_PATCH_SITES[0].1);
        fs::write(&exe, &fake).unwrap();

        // Without force: site 0 is Patched, sites 1-4 are Original → MixedState
        assert!(matches!(
            patch_larpcity_exe(&bin, false),
            Err(LarpPatchError::MixedState)
        ));
        assert_eq!(fs::read(&exe).unwrap(), fake);

        // With force: should patch remaining Original sites (1-4) and succeed
        let report = patch_larpcity_exe(&bin, true).unwrap();
        assert!(!report.already_patched);
        let backup = report.backup.clone().expect("force patch creates a backup");
        assert_eq!(fs::read(&backup).unwrap(), fake);
        let patched = fs::read(&exe).unwrap();
        // Site 0 should already be patched from hand
        // Sites 1-4 should now be patched by force
        for (i, (orig, repl)) in LARP_PATCH_SITES.iter().enumerate() {
            let off = offsets[i];
            if i == 0 {
                // Already patched by hand, should stay patched
                assert_eq!(&patched[off..off + repl.len()], *repl, "site {i} stays patched");
            } else {
                // Should now be patched by force
                assert_eq!(&patched[off..off + repl.len()], *repl, "site {i} patched with force");
                assert_ne!(&patched[off..off + orig.len()], *orig, "site {i} unpatched with force");
            }
        }

        // Re-patching with force is a no-op
        let again = patch_larpcity_exe(&bin, true).unwrap();
        assert!(again.already_patched);
        assert!(again.backup.is_none());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn minixs_patch_cycle() {
        let root = temp_root("minixspatch");
        let bin = layout(&root, "MiniXS", "bin", &["MiniXS.exe"]);
        let (fake, offsets) = fake_minixs_exe();
        let exe = bin.join("MiniXS.exe");
        fs::write(&exe, &fake).unwrap();
        assert_eq!(minixs_exe_state(&bin), MiniXsExeState::Unpatched);

        let report = patch_minixs_exe(&bin).unwrap();
        assert!(!report.already_patched);
        let backup = report.backup.clone().expect("patch creates a backup");
        assert_eq!(fs::read(&backup).unwrap(), fake);
        let patched = fs::read(&exe).unwrap();
        assert_eq!(patched.len(), fake.len());
        for (i, (orig, repl)) in MINIXS_PATCH_SITES.iter().enumerate() {
            let off = offsets[i];
            assert_eq!(&patched[off..off + repl.len()], *repl, "site {i} patched");
            assert_ne!(&patched[off..off + orig.len()], *orig, "site {i} unpatched");
        }
        assert_eq!(minixs_exe_state(&bin), MiniXsExeState::Patched);

        // Re-patching is a no-op success and creates no second backup.
        let again = patch_minixs_exe(&bin).unwrap();
        assert!(again.already_patched);
        assert!(again.backup.is_none());
        assert_eq!(exe_backups(&bin).len(), 1);

        // Restore brings the pristine bytes back (patch before writing that
        // state away as the newest backup).
        let restored = restore_minixs_backup(&bin).unwrap();
        assert!(restored.backup.is_some(), "restore backs up the patched exe");
        assert_eq!(fs::read(&exe).unwrap(), fake);
        assert_eq!(minixs_exe_state(&bin), MiniXsExeState::Unpatched);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn minixs_patch_rejects_foreign_and_mixed() {
        let root = temp_root("minixsreject");
        let bin = layout(&root, "MiniXS", "bin", &["MiniXS.exe"]);
        let exe = bin.join("MiniXS.exe");

        // Foreign binary: no patterns. Refused, untouched, no backup.
        fs::write(&exe, b"not a supported MiniXS.exe").unwrap();
        assert!(matches!(
            patch_minixs_exe(&bin),
            Err(LarpPatchError::MissingSite(0))
        ));
        assert_eq!(fs::read(&exe).unwrap(), b"not a supported MiniXS.exe");
        assert_eq!(exe_backups(&bin).len(), 0);
        assert_eq!(minixs_exe_state(&bin), MiniXsExeState::Other);

        // Mixed state: first site patched by hand.
        let (mut fake, offsets) = fake_minixs_exe();
        fake[offsets[0]..offsets[0] + MINIXS_PATCH_SITES[0].1.len()]
            .copy_from_slice(MINIXS_PATCH_SITES[0].1);
        fs::write(&exe, &fake).unwrap();
        assert!(matches!(
            patch_minixs_exe(&bin),
            Err(LarpPatchError::MixedState)
        ));
        assert_eq!(fs::read(&exe).unwrap(), fake);
        assert_eq!(exe_backups(&bin).len(), 0);
        assert_eq!(minixs_exe_state(&bin), MiniXsExeState::Other);

        // Restore with no backup present.
        assert!(matches!(
            restore_minixs_backup(&bin),
            Err(LarpPatchError::NoBackup)
        ));

        // Missing exe entirely.
        fs::remove_file(&exe).unwrap();
        assert!(matches!(patch_minixs_exe(&bin), Err(LarpPatchError::NoExe)));
        assert_eq!(minixs_exe_state(&bin), MiniXsExeState::NoExe);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn quick_scan_finds_game_in_common_locations() {
        // Test that find_game_bin_auto finds a game in Desktop/Documents/Downloads etc.
        // We can't control USERPROFILE easily, so this verifies the function exists
        // and doesn't panic. Real detection is covered by folder_picks tests.
        let result = find_game_bin_auto();
        // Should not panic; may be None on test machines without a game.
        match result {
            Some(path) => {
                // If found, it must resolve via get_game_bin
                assert!(get_game_bin(&path).is_ok());
            }
            None => {
                // Acceptable on machines without a game installed.
            }
        }
    }
}
