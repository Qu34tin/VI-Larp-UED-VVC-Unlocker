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
/// Victory Bogdy runner executables (one per build profile: amd, generic,
/// nvidia, intel). Each launcher version folder contains exactly one.
const VICTORY_EXE_MARKERS: &[&str] = &[
    "victory-amd.exe",
    "victory.exe",
    "victory-nvidia.exe",
    "victory-intel.exe",
];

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
    if let Some(name) = find_marker(bin, VICTORY_EXE_MARKERS) {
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
/// * a folder containing a known game executable such as `MiniXS.exe`,
///   `MiniVI.exe` or the Victory Bogdy runner (`victory-amd.exe` and the
///   other `victory*.exe` profiles), where the DLL lands beside the exe.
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
            || find_marker(dir, VICTORY_EXE_MARKERS).is_some()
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
        "Select your game folder or its bin folder (the folder containing larp.exe), the folder containing MiniXS.exe, or the Victory Bogdy build folder containing victory-amd.exe."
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
/// patching `MiniXS.exe` / `MiniVI.exe`. Victory Bogdy is a standalone
/// xstore/HLE runner launched from `%LOCALAPPDATA%\VIctoryBogdy`; its
/// licensing also lives in the executable, so the unlock is applied by
/// patching `victory*.exe`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RunnerKind {
    Gimzzy,
    LarpCity,
    Vodka,
    MiniXs,
    VictoryBogdy,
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
        if name.starts_with("victory") && name.ends_with(".exe") {
            return RunnerKind::VictoryBogdy;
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

/// State of the `xinput1_4.dll` in a bin folder.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum XinputState {
    /// No `xinput1_4.dll` in the folder.
    Missing,
    /// This installer's bundled unlocker DLL.
    BundledUnlocker,
    /// This installer's controller proxy DLL.
    ControllerProxy,
    /// Any other DLL (for example Kerosene's `xinput1_4.dll`).
    Foreign,
}

/// Classify the `xinput1_4.dll` in a bin folder (no writes).
pub fn xinput_state(bin: &Path) -> XinputState {
    let Ok(bin_path) = get_game_bin(bin) else {
        return XinputState::Missing;
    };
    let target = bin_path.join(DLL_NAME);
    if !target.is_file() {
        return XinputState::Missing;
    }
    match file_sha256_hex(&target) {
        Ok(hash) if hash == EXPECTED_XINPUT_HASH => XinputState::BundledUnlocker,
        Ok(hash) if hash == EXPECTED_PROXY_HASH => XinputState::ControllerProxy,
        _ => XinputState::Foreign,
    }
}

/// How the installer treats controller support.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum InstallMode {
    /// Unlock only: no controller proxy, companion DLL or controller slot
    /// file. On runners whose unlock lives in the executable, an existing
    /// `xinput1_4.dll` (for example Kerosene's) is left untouched.
    UnlockOnly,
    /// Unlock plus controller support (controller proxy DLL, companion DLL
    /// and controller slot file).
    UnlockAndController,
}

/// True for runners whose unlock is applied by patching the game executable,
/// so no bundled DLL is needed when installing the unlock alone.
fn unlock_lives_in_exe(runner: RunnerKind, larp_state: LarpExeState) -> bool {
    matches!(
        runner,
        RunnerKind::LarpCity | RunnerKind::Vodka | RunnerKind::MiniXs | RunnerKind::VictoryBogdy
    ) || (runner == RunnerKind::Unknown
        && matches!(
            larp_state,
            LarpExeState::Unpatched | LarpExeState::Patched | LarpExeState::Other
        ))
}

/// Newest `xinput1_4.dll.backup-<id>` whose bytes are neither of the bundled
/// payloads (i.e. a previous third-party DLL such as Kerosene's).
fn newest_foreign_xinput_backup(bin_path: &Path) -> Option<PathBuf> {
    let mut best: Option<(std::time::SystemTime, PathBuf)> = None;
    for entry in fs::read_dir(bin_path).ok()?.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if !is_backup_file_name(&name) {
            continue;
        }
        let path = entry.path();
        let Ok(hash) = file_sha256_hex(&path) else {
            continue;
        };
        if hash == EXPECTED_XINPUT_HASH || hash == EXPECTED_PROXY_HASH {
            continue;
        }
        let modified = entry
            .metadata()
            .ok()
            .and_then(|m| m.modified().ok())
            .unwrap_or(std::time::UNIX_EPOCH);
        let candidate = (modified, path);
        if best.as_ref().is_none_or(|(t, _)| candidate.0 > *t) {
            best = Some(candidate);
        }
    }
    best.map(|(_, p)| p)
}

fn move_to_backup(path: &Path) -> Result<PathBuf, String> {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "file".to_string());
    let backup = path.with_file_name(format!("{name}.backup-{}", new_id()));
    fs::rename(path, &backup).map_err(|e| format!("Cannot back up {}: {e}", path.display()))?;
    Ok(backup)
}

fn slot_file_is_valid(path: &Path) -> bool {
    fs::read_to_string(path).ok().is_some_and(|text| {
        (1..=3).contains(&text.len())
            && text.bytes().all(|b| b.is_ascii_digit())
            && text.parse::<u32>().is_ok_and(|value| value <= 255)
    })
}

/// Remove the controller layer this installer added. On Gimzzy/CNF-style
/// runners (where the bundled DLL is the unlock) the proxy is replaced by the
/// plain unlocker DLL; on exe-patched runners the proxy is removed and the
/// newest third-party DLL backup (e.g. Kerosene's `xinput1_4.dll`) is
/// restored when one exists, otherwise the proxy is moved to a backup. The
/// companion `unlocker_original.dll` and controller slot file are moved to
/// backups. Foreign `xinput1_4.dll` files are never modified, and the game
/// executable is left alone.
pub fn remove_controller_support(bin: &Path) -> Result<String, String> {
    let bin_path = get_game_bin(bin)?;
    let runner = classify_runner(&bin_path);
    let larp_state = larp_exe_state(&bin_path);
    let exe_based = unlock_lives_in_exe(runner, larp_state);
    let mut lines: Vec<String> = Vec::new();

    let target = bin_path.join(DLL_NAME);
    if target.is_file() {
        let hash = file_sha256_hex(&target)?;
        if hash == EXPECTED_PROXY_HASH {
            if exe_based {
                if let Some(backup) = newest_foreign_xinput_backup(&bin_path) {
                    restore_xinput(&bin_path, &backup)?;
                    lines.push(format!(
                        "Controller proxy removed. Previous xinput1_4.dll restored from backup:\n{}",
                        backup.display()
                    ));
                } else {
                    let backup = move_to_backup(&target)?;
                    lines.push(format!(
                        "Controller proxy removed. The proxy DLL was saved as:\n{}",
                        backup.display()
                    ));
                }
            } else {
                // Gimzzy/CNF-style runner: the bundled unlocker DLL is the
                // unlock, so keep it (without the controller proxy).
                let msg = install_xinput(&bin_path)?;
                lines.push(format!(
                    "Controller proxy replaced by the plain unlocker DLL.\n{msg}"
                ));
            }
        } else if hash == EXPECTED_XINPUT_HASH {
            lines.push(
                "The bundled unlocker DLL is kept (no controller proxy installed).".to_string(),
            );
        } else {
            lines.push("The existing xinput1_4.dll was left untouched.".to_string());
        }
    } else {
        lines.push("No xinput1_4.dll is installed.".to_string());
    }

    let companion = bin_path.join(COMPANION_NAME);
    if companion.is_file() {
        if file_sha256_hex(&companion).is_ok_and(|hash| hash == EXPECTED_XINPUT_HASH) {
            let backup = move_to_backup(&companion)?;
            lines.push(format!(
                "Companion DLL removed (saved as backup):\n{}",
                backup.display()
            ));
        }
    }
    let slot = bin_path.join(SLOT_FILE_NAME);
    if slot.is_file() && slot_file_is_valid(&slot) {
        let backup = move_to_backup(&slot)?;
        lines.push(format!(
            "Controller slot file removed (saved as backup):\n{}",
            backup.display()
        ));
    }
    Ok(lines.join("\n"))
}

/// Complete install used by the wizard and the CLI.
///
/// * `UnlockOnly` patches the runner executable where licensing lives in the
///   exe and leaves any existing `xinput1_4.dll` untouched (so Kerosene's DLL
///   keeps working). Gimzzy/CNF-style runners, which need the bundled
///   unlocker DLL, get the plain unlocker DLL without the controller proxy,
///   companion DLL or slot file.
/// * `UnlockAndController` is the full install: controller proxy, companion
///   DLL, slot file and the runner exe patch where needed.
pub fn install(bin: &Path, mode: InstallMode, slot: u32) -> Result<String, String> {
    let bin_path = get_game_bin(bin)?;
    let runner = classify_runner(&bin_path);
    let larp_state = larp_exe_state(&bin_path);
    if mode == InstallMode::UnlockAndController && slot > 255 {
        return Err("The joystick number must be from 0 to 255. No files were changed.".to_string());
    }
    let exe_based = unlock_lives_in_exe(runner, larp_state);
    let mut body = String::new();

    if mode == InstallMode::UnlockAndController {
        body.push_str(&install_controller_beta(&bin_path, slot)?);
    }

    let patch = match runner {
        RunnerKind::MiniXs => Some(patch_minixs_exe(&bin_path)),
        RunnerKind::VictoryBogdy => Some(patch_victory_bogdy_exe(&bin_path)),
        RunnerKind::LarpCity | RunnerKind::Vodka => {
            let force = runner == RunnerKind::Vodka || larp_state == LarpExeState::Other;
            Some(patch_larpcity_exe(&bin_path, force))
        }
        RunnerKind::Gimzzy => {
            // The unlock lives in the DLL for Gimzzy/CNF; keep the historical
            // best-effort larp.exe patch attempt (ignored if it does not apply).
            if larp_state != LarpExeState::NoExe {
                let _ = patch_larpcity_exe(&bin_path, true);
            }
            None
        }
        RunnerKind::Unknown if larp_state != LarpExeState::NoExe => Some(patch_larpcity_exe(
            &bin_path,
            larp_state == LarpExeState::Other,
        )),
        RunnerKind::Unknown => None,
    };

    match patch {
        None => {}
        Some(Ok(report)) => {
            let exe_name = report
                .exe
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("exe");
            if report.already_patched {
                body.push_str(&format!(
                    "\n\n{exe_name} is already patched: {}\nSHA-256: {}",
                    report.exe.display(),
                    report.sha256_after
                ));
            } else {
                body.push_str(&format!(
                    "\n\n{exe_name} patched: {}\nSHA-256 before: {}\nSHA-256 after: {}",
                    report.exe.display(),
                    report.sha256_before,
                    report.sha256_after
                ));
            }
        }
        Some(Err(e)) => {
            if mode == InstallMode::UnlockOnly {
                return Err(format!(
                    "{e}\n\nUnlock-only installation did not complete, so the game was not unlocked. The game executable was not changed."
                ));
            }
            // Full install: controller support is installed, but report the
            // exe patch failure instead of claiming full success silently.
            body.push_str(&format!(
                "\n\nWarning: the game executable could not be patched: {e}"
            ));
        }
    }

    if mode == InstallMode::UnlockOnly {
        body.push_str("\n\nUnlock-only mode: no controller support was installed.");
        if exe_based {
            let cleanup = remove_controller_support(&bin_path)?;
            body.push('\n');
            body.push_str(&cleanup);
        } else {
            let msg = install_xinput(&bin_path)?;
            body.push('\n');
            body.push_str(&msg);
            let cleanup = remove_controller_support(&bin_path)?;
            body.push('\n');
            body.push_str(&cleanup);
        }
    }
    Ok(body)
}

/// Folder of the Victory Bogdy build the launcher has marked as active
/// (`%LOCALAPPDATA%\VIctoryBogdy\launcher\versions\<selected>`). Read from the
/// launcher's `config.json` without pulling in a JSON dependency.
fn victory_bogdy_active_dir() -> Option<PathBuf> {
    let launcher = PathBuf::from(std::env::var_os("LOCALAPPDATA")?)
        .join("VIctoryBogdy")
        .join("launcher");
    let config = fs::read_to_string(launcher.join("config.json")).ok()?;
    let key = "\"selected\"";
    let after_key = &config[config.find(key)? + key.len()..];
    let after_colon = after_key.split_once(':')?.1.trim_start();
    let rest = after_colon.strip_prefix('"')?;
    let selected = &rest[..rest.find('"')?];
    if selected.is_empty()
        || selected.contains('/')
        || selected.contains('\\')
        || selected.contains(':')
        || selected.contains("..")
    {
        return None;
    }
    let dir = launcher.join("versions").join(selected);
    dir.is_dir().then_some(dir)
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
    // Victory Bogdy lives under LOCALAPPDATA: prefer the launcher's active
    // version, then any other installed version below.
    if let Some(dir) = victory_bogdy_active_dir() {
        if let Ok(found) = get_game_bin(&dir) {
            return Some(found);
        }
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        let versions = PathBuf::from(local)
            .join("VIctoryBogdy")
            .join("launcher")
            .join("versions");
        if versions.is_dir() {
            roots.push(versions);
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
/// (unpatched, patched) byte patterns for MiniXS/MiniVI v2.2.1
/// executables. The license object scheme is unchanged, but the compiler
/// merged the three license_for_package branches into one `cmovne` selection,
/// so this build has two sites instead of four. Each pair must occur exactly
/// once in the target binary.
const MINIXS_PATCH_SITES_V221: &[(&[u8], &[u8])] = &[
    // xstore: license_for_package offline tag -> valid tag.
    (
        &[0x48, 0x8D, 0x15, 0x57, 0xD7, 0xFB, 0x00],
        &[0x48, 0x8D, 0x15, 0xDA, 0xD4, 0xFB, 0x00],
    ),
    // xstore: license_for_durables completion tail -> valid tag.
    (
        &[0x48, 0x8D, 0x0D, 0x42, 0xB1, 0xFB, 0x00],
        &[0x48, 0x8D, 0x0D, 0xC5, 0xAE, 0xFB, 0x00],
    ),
];

/// (unpatched, patched) byte patterns for MiniXS/MiniVI v2.1.2
/// executables. The xstore layer hands out license results whose validity
/// is a pointer to one of two static license objects: the valid one and the
/// invalid one ("store call: offline"). `is_license_valid` accepts only the
/// valid object. Each pair below retargets one `lea` that loads the invalid
/// object so it loads the valid one instead; every pattern must occur exactly
/// once in the target binary.
const MINIXS_PATCH_SITES_V212: &[(&[u8], &[u8])] = &[
    // xstore: undecided license tag -> valid tag.
    (
        &[0x48, 0x8D, 0x3D, 0x69, 0xAE, 0xEB, 0x00],
        &[0x48, 0x8D, 0x3D, 0xFE, 0xAB, 0xEB, 0x00],
    ),
    // xstore: missing package id -> valid tag.
    (
        &[0x48, 0x8D, 0x3D, 0x55, 0xAE, 0xEB, 0x00],
        &[0x48, 0x8D, 0x3D, 0xEA, 0xAB, 0xEB, 0x00],
    ),
    // xstore: package id mismatch -> valid tag.
    (
        &[0x48, 0x8D, 0x3D, 0x4C, 0xAE, 0xEB, 0x00],
        &[0x48, 0x8D, 0x3D, 0xE1, 0xAB, 0xEB, 0x00],
    ),
    // xstore: durables completion tail -> valid tag.
    (
        &[0x48, 0x8D, 0x0D, 0x39, 0xAB, 0xEB, 0x00],
        &[0x48, 0x8D, 0x0D, 0xCE, 0xA8, 0xEB, 0x00],
    ),
];

/// Same layout for MiniXS/MiniVI v2.1.1 executables.
const MINIXS_PATCH_SITES_V211: &[(&[u8], &[u8])] = &[
    // xstore: undecided license tag -> valid tag.
    (
        &[0x48, 0x8D, 0x3D, 0xB1, 0xC8, 0xF0, 0x00],
        &[0x48, 0x8D, 0x3D, 0x46, 0xC6, 0xF0, 0x00],
    ),
    // xstore: missing package id -> valid tag.
    (
        &[0x48, 0x8D, 0x3D, 0x9D, 0xC8, 0xF0, 0x00],
        &[0x48, 0x8D, 0x3D, 0x32, 0xC6, 0xF0, 0x00],
    ),
    // xstore: package id mismatch -> valid tag.
    (
        &[0x48, 0x8D, 0x3D, 0x94, 0xC8, 0xF0, 0x00],
        &[0x48, 0x8D, 0x3D, 0x29, 0xC6, 0xF0, 0x00],
    ),
    // xstore: durables completion tail -> valid tag.
    (
        &[0x48, 0x8D, 0x0D, 0x81, 0xC5, 0xF0, 0x00],
        &[0x48, 0x8D, 0x0D, 0x16, 0xC3, 0xF0, 0x00],
    ),
];

/// Supported MiniXS/MiniVI builds, newest first. Each entry is a complete set
/// of patch sites for one build; the set whose patterns all match the target
/// binary is used.
const MINIXS_PATCH_SETS: &[&[(&[u8], &[u8])]] = &[
    MINIXS_PATCH_SITES_V221,
    MINIXS_PATCH_SITES_V212,
    MINIXS_PATCH_SITES_V211,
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
        Ok((_, states)) if states.iter().all(|s| matches!(s, SiteState::Patched)) => {
            MiniXsExeState::Patched
        }
        Ok((_, states)) if states.iter().all(|s| matches!(s, SiteState::Original(_))) => {
            MiniXsExeState::Unpatched
        }
        _ => MiniXsExeState::Other,
    }
}

/// Classify each MiniXS patch site in `bytes`, returning the supported build
/// set that matched and the state of every site in it. Sets are tried in
/// order; a set only applies when all of its sites are recognised.
fn classify_minxs_sites(bytes: &[u8]) -> Result<(usize, Vec<SiteState>), LarpPatchError> {
    let mut first_ambiguous = None;
    for (set_index, sites) in MINIXS_PATCH_SETS.iter().enumerate() {
        let mut states = Vec::with_capacity(sites.len());
        let mut applies = true;
        for (i, (orig, patched)) in sites.iter().enumerate() {
            let orig_hits = find_pattern_offsets(bytes, orig);
            let patched_hits = find_pattern_offsets(bytes, patched);
            match (orig_hits.len(), patched_hits.len()) {
                (1, 0) => states.push(SiteState::Original(orig_hits[0])),
                (0, 1) => states.push(SiteState::Patched),
                (0, 0) => {
                    applies = false;
                    break;
                }
                _ => {
                    first_ambiguous = Some(i);
                    applies = false;
                    break;
                }
            }
        }
        if applies {
            return Ok((set_index, states));
        }
    }
    if let Some(i) = first_ambiguous {
        return Err(LarpPatchError::AmbiguousSite(i));
    }
    // No supported build matched: report the first site as missing so the UI
    // keeps showing the usual "unsupported build" message.
    Err(LarpPatchError::MissingSite(0))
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
    let (set_index, states) = classify_minxs_sites(&bytes)?;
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
    for (state, (_, repl)) in states.iter().zip(MINIXS_PATCH_SETS[set_index].iter()) {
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
    let (_, states) = classify_minxs_sites(&pristine).map_err(|_| LarpPatchError::BackupNotPristine)?;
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

// ---------------------------------------------------------------------------
// Victory Bogdy exe license patch
// ---------------------------------------------------------------------------
/// A byte pattern with wildcard positions, used for the RIP-relative
/// displacements that change between Victory Bogdy builds.
struct BytePattern {
    bytes: &'static [u8],
    /// Indices in `bytes` that match any byte.
    wildcards: &'static [usize],
}

impl BytePattern {
    fn offsets(&self, haystack: &[u8]) -> Vec<usize> {
        let len = self.bytes.len();
        if len == 0 || len > haystack.len() {
            return Vec::new();
        }
        haystack
            .windows(len)
            .enumerate()
            .filter_map(|(i, window)| {
                let hit = window
                    .iter()
                    .enumerate()
                    .all(|(j, byte)| self.wildcards.contains(&j) || *byte == self.bytes[j]);
                hit.then_some(i)
            })
            .collect()
    }

    /// The only offset where the pattern matches, when it is unambiguous.
    fn unique(&self, haystack: &[u8]) -> Option<usize> {
        let hits = self.offsets(haystack);
        (hits.len() == 1).then(|| hits[0])
    }
}

/// `is_license_valid`: `lea rax,[valid]; cmp rdx,rax; sete al; ret`.
const VICTORY_SIG_VALID: BytePattern = BytePattern {
    bytes: &[
        0x48, 0x8D, 0x05, 0, 0, 0, 0, 0x48, 0x39, 0xC2, 0x0F, 0x94, 0xC0, 0xC3,
    ],
    wildcards: &[3, 4, 5, 6],
};
/// `license_for_package` in v2.3.0 and newer: valid tag in rcx, invalid tag
/// in rdx, selected by `test dil,dil` + `cmovne`.
const VICTORY_SIG_PACKAGE_DIL: BytePattern = BytePattern {
    bytes: &[
        0x48, 0x8D, 0x0D, 0, 0, 0, 0, 0x48, 0x8D, 0x15, 0, 0, 0, 0, 0x40, 0x84, 0xFF, 0x48, 0x0F,
        0x45, 0xD1, 0x48, 0x89, 0x10,
    ],
    wildcards: &[3, 4, 5, 6, 10, 11, 12, 13],
};
/// `license_for_package` in v1.4.0 and `license_for_durables` in v2.3.0 and
/// newer: valid tag in rcx, invalid tag in rdx, `test bl,bl` + `cmovne`.
const VICTORY_SIG_CMOV_BL: BytePattern = BytePattern {
    bytes: &[
        0x48, 0x8D, 0x0D, 0, 0, 0, 0, 0x48, 0x8D, 0x15, 0, 0, 0, 0, 0x84, 0xDB, 0x48, 0x0F, 0x45,
        0xD1, 0x48, 0x89, 0x10,
    ],
    wildcards: &[3, 4, 5, 6, 10, 11, 12, 13],
};
/// `license_for_durables` in v1.4.0: a single unconditional invalid load.
const VICTORY_SIG_DURABLES_UNCOND: BytePattern = BytePattern {
    bytes: &[
        0x48, 0x8D, 0x0D, 0, 0, 0, 0, 0x48, 0x89, 0x08, 0x48, 0xC7, 0x45, 0xF0, 0x08, 0x00, 0x00,
        0x00,
    ],
    wildcards: &[3, 4, 5, 6],
};

/// Patch state of a folder's Victory Bogdy executable.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum VictoryBogdyExeState {
    /// No `victory*.exe` in the folder.
    NoExe,
    /// A supported Victory Bogdy executable with the original licence sites.
    Unpatched,
    /// A supported Victory Bogdy executable that already points at the
    /// valid-licence tag.
    Patched,
    /// Anything else (foreign, unreadable, unrecognised layout).
    Other,
}

/// Located Victory Bogdy licence sites in one executable. File offsets are
/// used consistently, so the PE section bias cancels out.
struct VictoryLayout {
    /// `lea` inside `is_license_valid` that names the valid licence tag.
    valid_lea: usize,
    /// The two `lea`s that feed the licence handle (package, durables).
    sites: [usize; 2],
}

/// Target address of the RIP-relative `lea` at file offset `offset`.
fn lea_target(bytes: &[u8], offset: usize) -> Option<i64> {
    let raw = bytes.get(offset + 3..offset + 7)?;
    let disp = i32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]);
    Some(offset as i64 + 7 + disp as i64)
}

/// Locate the licence sites of a supported Victory Bogdy executable. The
/// signatures only pin the instruction shape (displacements are wildcards),
/// and the package signature must agree with `is_license_valid` on the
/// valid-tag static, so a foreign binary is refused.
fn victory_layout(bytes: &[u8]) -> Option<VictoryLayout> {
    let valid_lea = VICTORY_SIG_VALID.unique(bytes)?;
    let package_dil = VICTORY_SIG_PACKAGE_DIL.unique(bytes);
    let cmov_bl = VICTORY_SIG_CMOV_BL.unique(bytes);
    let durables_uncond = VICTORY_SIG_DURABLES_UNCOND.unique(bytes);

    let (package_sig, durables_site) = match (package_dil, cmov_bl, durables_uncond) {
        // v2.3.0 and newer: both licences use the cmovne selection.
        (Some(package), Some(durables), None) => (package, durables + 7),
        // v1.4.0: package uses cmovne, durables loads the invalid tag directly.
        (None, Some(package), Some(durables)) => (package, durables),
        _ => return None,
    };

    let valid_target = lea_target(bytes, valid_lea)?;
    if lea_target(bytes, package_sig)? != valid_target {
        return None;
    }
    Some(VictoryLayout {
        valid_lea,
        sites: [package_sig + 7, durables_site],
    })
}

fn victory_exe_path(bin_path: &Path) -> Option<PathBuf> {
    VICTORY_EXE_MARKERS
        .iter()
        .map(|name| bin_path.join(name))
        .find(|path| path.is_file())
}

fn victory_backup_name(name: &str) -> bool {
    VICTORY_EXE_MARKERS.iter().any(|marker| {
        name.strip_prefix(*marker)
            .and_then(|rest| rest.strip_prefix(".backup-"))
            .is_some_and(|id| {
                id.len() == 32
                    && id
                        .bytes()
                        .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
            })
    })
}

/// Patch state of a folder's Victory Bogdy executable (no writes).
pub fn victory_bogdy_exe_state(bin: &Path) -> VictoryBogdyExeState {
    let Ok(bin_path) = get_game_bin(bin) else {
        return VictoryBogdyExeState::NoExe;
    };
    let Some(exe) = victory_exe_path(&bin_path) else {
        return VictoryBogdyExeState::NoExe;
    };
    let Ok(bytes) = fs::read(&exe) else {
        return VictoryBogdyExeState::Other;
    };
    let Some(layout) = victory_layout(&bytes) else {
        return VictoryBogdyExeState::Other;
    };
    let Some(valid) = lea_target(&bytes, layout.valid_lea) else {
        return VictoryBogdyExeState::Other;
    };
    if layout
        .sites
        .iter()
        .all(|site| lea_target(&bytes, *site) == Some(valid))
    {
        VictoryBogdyExeState::Patched
    } else {
        VictoryBogdyExeState::Unpatched
    }
}

/// Patch a Victory Bogdy executable so the xstore layer hands out the valid
/// licence object for both packages and durables. Only the RIP displacement
/// of the two `lea`s changes. Backs the original up first; refuses to touch
/// anything if the binary is not a supported build.
pub fn patch_victory_bogdy_exe(bin: &Path) -> Result<LarpPatchReport, LarpPatchError> {
    let Ok(bin_path) = get_game_bin(bin) else {
        return Err(LarpPatchError::NoExe);
    };
    let exe = victory_exe_path(&bin_path).ok_or(LarpPatchError::NoExe)?;
    let exe_name = exe
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "victory*.exe".to_string());
    let bytes = fs::read(&exe)
        .map_err(|e| LarpPatchError::Message(format!("Cannot read {}: {e}", exe.display())))?;
    let sha_before = sha256_hex(&bytes);
    let layout = victory_layout(&bytes).ok_or_else(|| {
        LarpPatchError::Message(format!(
            "{exe_name} is not a supported Victory Bogdy build (licence sites not found). No files were changed."
        ))
    })?;
    let valid = lea_target(&bytes, layout.valid_lea).ok_or_else(|| {
        LarpPatchError::Message(format!(
            "{exe_name} is not a supported Victory Bogdy build (licence tag not found). No files were changed."
        ))
    })?;
    if layout
        .sites
        .iter()
        .all(|site| lea_target(&bytes, *site) == Some(valid))
    {
        return Ok(LarpPatchReport {
            exe,
            backup: None,
            already_patched: true,
            sha256_before: sha_before.clone(),
            sha256_after: sha_before,
        });
    }

    let mut patched = bytes.clone();
    for site in layout.sites {
        let disp = valid - (site as i64 + 7);
        let disp = i32::try_from(disp).map_err(|_| {
            LarpPatchError::Message(format!(
                "{exe_name} is not a supported Victory Bogdy build (licence site out of range). No files were changed."
            ))
        })?;
        let offset = site + 3;
        patched[offset..offset + 4].copy_from_slice(&disp.to_le_bytes());
    }
    // Re-locate in the patched image and require both sites to point at the
    // same static `is_license_valid` compares against.
    let verified = victory_layout(&patched).is_some_and(|relocated| {
        lea_target(&patched, relocated.valid_lea) == Some(valid)
            && relocated
                .sites
                .iter()
                .all(|site| lea_target(&patched, *site) == Some(valid))
    });
    if !verified {
        return Err(LarpPatchError::Message(format!(
            "The updated {exe_name} did not verify. The original was kept."
        )));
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

/// Restore the newest installer backup of a Victory Bogdy executable for this
/// folder, backing up the current exe first.
pub fn restore_victory_bogdy_backup(bin: &Path) -> Result<LarpPatchReport, LarpPatchError> {
    let Ok(bin_path) = get_game_bin(bin) else {
        return Err(LarpPatchError::NoExe);
    };
    let exe = victory_exe_path(&bin_path).ok_or(LarpPatchError::NoExe)?;
    let backup = find_latest_victory_backup(&bin_path).ok_or(LarpPatchError::NoBackup)?;
    let pristine = fs::read(&backup).map_err(|e| {
        LarpPatchError::Message(format!("Cannot read backup {}: {e}", backup.display()))
    })?;
    let layout = victory_layout(&pristine).ok_or(LarpPatchError::BackupNotPristine)?;
    let valid = lea_target(&pristine, layout.valid_lea).ok_or(LarpPatchError::BackupNotPristine)?;
    if layout
        .sites
        .iter()
        .all(|site| lea_target(&pristine, *site) == Some(valid))
    {
        return Err(LarpPatchError::BackupNotPristine);
    }

    let sha256_after = sha256_hex(&pristine);
    let current = fs::read(&exe)
        .map_err(|e| LarpPatchError::Message(format!("Cannot read {}: {e}", exe.display())))?;
    let sha_before = sha256_hex(&current);
    let new_backup = swap_exe_bytes(&exe, &pristine, &sha256_after)?;
    Ok(LarpPatchReport {
        exe,
        backup: Some(new_backup),
        already_patched: false,
        sha256_before: sha_before,
        sha256_after,
    })
}

/// Find the newest `victory*.exe.backup-<32 lowercase hex>` in a folder.
pub fn find_latest_victory_backup(bin: &Path) -> Option<PathBuf> {
    let bin_path = resolve_bin(bin);
    if !bin_path.is_dir() {
        return None;
    }
    let mut best: Option<(std::time::SystemTime, PathBuf)> = None;
    for entry in fs::read_dir(&bin_path).ok()?.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if !victory_backup_name(&name) {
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
/// the exe file itself: MiniXS/MiniVI and Victory Bogdy exes first, then
/// the `larp.exe`/`vodka.exe` pair.
pub fn resolve_runner_exe(path: &Path) -> Result<PathBuf, String> {
    if path.is_file() {
        return Ok(path.to_path_buf());
    }
    let bin = resolve_bin(path);
    if let Some(name) = find_marker(&bin, MINIXS_EXE_MARKERS) {
        return Ok(bin.join(name));
    }
    if let Some(name) = find_marker(&bin, VICTORY_EXE_MARKERS) {
        return Ok(bin.join(name));
    }
    larp_exe_path(&bin).map_err(|e| e.to_string())
}

/// Replace the icon of the runner exe in `path` (any supported runner:
/// Gimzzy/CNF/larp-amd/LarpCity `larp.exe`, Vodka `vodka.exe`,
/// MiniXS/MiniVI, Victory Bogdy) with the embedded GTA VI icon. The
/// original exe is backed up to `<exe>.icon-backup` first.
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

    /// Fake supported `MiniXS.exe`: CC filler with every unpatched pattern
    /// for one supported build.
    fn fake_minixs_exe(set_index: usize) -> (Vec<u8>, Vec<usize>) {
        let mut bytes = vec![0xCCu8; 8192];
        let mut offsets = Vec::new();
        for (i, (orig, _)) in MINIXS_PATCH_SETS[set_index].iter().enumerate() {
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
        for (set_index, sites) in MINIXS_PATCH_SETS.iter().enumerate() {
            let root = temp_root("minixspatch");
            let bin = layout(&root, "MiniXS", "bin", &["MiniXS.exe"]);
            let (fake, offsets) = fake_minixs_exe(set_index);
            let exe = bin.join("MiniXS.exe");
            fs::write(&exe, &fake).unwrap();
            assert_eq!(minixs_exe_state(&bin), MiniXsExeState::Unpatched);

            let report = patch_minixs_exe(&bin).unwrap();
            assert!(!report.already_patched);
            let backup = report.backup.clone().expect("patch creates a backup");
            assert_eq!(fs::read(&backup).unwrap(), fake);
            let patched = fs::read(&exe).unwrap();
            assert_eq!(patched.len(), fake.len());
            for (i, (orig, repl)) in sites.iter().enumerate() {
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

            // Restore brings the pristine bytes back (patch before writing
            // that state away as the newest backup).
            let restored = restore_minixs_backup(&bin).unwrap();
            assert!(
                restored.backup.is_some(),
                "restore backs up the patched exe"
            );
            assert_eq!(fs::read(&exe).unwrap(), fake);
            assert_eq!(minixs_exe_state(&bin), MiniXsExeState::Unpatched);
            let _ = fs::remove_dir_all(&root);
        }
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
        let (mut fake, offsets) = fake_minixs_exe(0);
        let (_, repl) = MINIXS_PATCH_SETS[0][0];
        fake[offsets[0]..offsets[0] + repl.len()].copy_from_slice(repl);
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

    /// Fake supported Victory Bogdy exe: `is_license_valid`, both licence
    /// signatures and a valid/invalid tag. Returns the bytes, the two
    /// package/durables `lea` offsets, and the valid tag target.
    fn fake_victory_exe(legacy: bool) -> (Vec<u8>, [usize; 2], usize) {
        fn place_lea(bytes: &mut [u8], offset: usize, opcode: u8, target: usize) {
            bytes[offset] = 0x48;
            bytes[offset + 1] = 0x8D;
            bytes[offset + 2] = opcode;
            let disp = (target as i64 - (offset as i64 + 7)) as i32;
            bytes[offset + 3..offset + 7].copy_from_slice(&disp.to_le_bytes());
        }

        let valid_target = 4096usize;
        let invalid_target = 4608usize;
        let mut bytes = vec![0xCCu8; 8192];

        // is_license_valid: lea rax,[valid]; cmp rdx,rax; sete al; ret.
        place_lea(&mut bytes, 512, 0x05, valid_target);
        bytes[519..526].copy_from_slice(&[0x48, 0x39, 0xC2, 0x0F, 0x94, 0xC0, 0xC3]);

        let sites = if legacy {
            // v1.4.0: cmovne package site + unconditional durables load.
            place_lea(&mut bytes, 1024, 0x0D, valid_target);
            place_lea(&mut bytes, 1031, 0x15, invalid_target);
            bytes[1038..1047]
                .copy_from_slice(&[0x84, 0xDB, 0x48, 0x0F, 0x45, 0xD1, 0x48, 0x89, 0x10]);
            place_lea(&mut bytes, 1280, 0x0D, invalid_target);
            bytes[1287..1298].copy_from_slice(&[
                0x48, 0x89, 0x08, 0x48, 0xC7, 0x45, 0xF0, 0x08, 0x00, 0x00, 0x00,
            ]);
            [1031, 1280]
        } else {
            // v2.3.0 and newer: cmovne package + cmovne durables.
            place_lea(&mut bytes, 768, 0x0D, valid_target);
            place_lea(&mut bytes, 775, 0x15, invalid_target);
            bytes[782..792]
                .copy_from_slice(&[0x40, 0x84, 0xFF, 0x48, 0x0F, 0x45, 0xD1, 0x48, 0x89, 0x10]);
            place_lea(&mut bytes, 1024, 0x0D, valid_target);
            place_lea(&mut bytes, 1031, 0x15, invalid_target);
            bytes[1038..1047]
                .copy_from_slice(&[0x84, 0xDB, 0x48, 0x0F, 0x45, 0xD1, 0x48, 0x89, 0x10]);
            [775, 1031]
        };
        (bytes, sites, valid_target)
    }

    #[test]
    fn victory_bogdy_folder_accepted() {
        let root = temp_root("victory-folder");
        for (parent, exe) in [
            ("VictoryAmd", "victory-amd.exe"),
            ("Victory", "victory.exe"),
            ("VictoryNvidia", "victory-nvidia.exe"),
        ] {
            let dir = layout(&root, parent, "v2.3.0", &[exe]);
            assert_eq!(get_game_bin(&dir).unwrap(), dir);
            assert_eq!(classify_runner(&dir), RunnerKind::VictoryBogdy);
        }
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn victory_bogdy_patch_cycle() {
        for legacy in [false, true] {
            let root = temp_root("victorypatch");
            let folder = if legacy { "v1.4.0" } else { "v2.3.0" };
            let bin = layout(&root, "VIctoryBogdy", folder, &["victory-amd.exe"]);
            let (fake, sites, valid_target) = fake_victory_exe(legacy);
            let exe = bin.join("victory-amd.exe");
            fs::write(&exe, &fake).unwrap();
            assert_eq!(
                victory_bogdy_exe_state(&bin),
                VictoryBogdyExeState::Unpatched
            );

            let report = patch_victory_bogdy_exe(&bin).unwrap();
            assert!(!report.already_patched);
            let backup = report.backup.clone().expect("patch creates a backup");
            assert_eq!(fs::read(&backup).unwrap(), fake);
            let patched = fs::read(&exe).unwrap();
            assert_eq!(patched.len(), fake.len());
            for site in sites {
                let raw = &patched[site + 3..site + 7];
                let disp = i32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]);
                assert_eq!(
                    site as i64 + 7 + disp as i64,
                    valid_target as i64,
                    "site 0x{site:X} retargeted"
                );
            }
            assert_eq!(victory_bogdy_exe_state(&bin), VictoryBogdyExeState::Patched);

            // Re-patching is a no-op success and creates no second backup.
            let again = patch_victory_bogdy_exe(&bin).unwrap();
            assert!(again.already_patched);
            assert!(again.backup.is_none());

            // Restore brings the pristine bytes back (patched exe backed up).
            let restored = restore_victory_bogdy_backup(&bin).unwrap();
            assert!(restored.backup.is_some());
            assert_eq!(fs::read(&exe).unwrap(), fake);
            assert_eq!(
                victory_bogdy_exe_state(&bin),
                VictoryBogdyExeState::Unpatched
            );
            let _ = fs::remove_dir_all(&root);
        }
    }

    #[test]
    fn victory_bogdy_rejects_foreign_build() {
        let root = temp_root("victoryreject");
        let bin = layout(&root, "VIctoryBogdy", "v2.3.0", &["victory-amd.exe"]);
        let exe = bin.join("victory-amd.exe");

        fs::write(&exe, b"not a supported victory-amd.exe").unwrap();
        assert!(matches!(
            patch_victory_bogdy_exe(&bin),
            Err(LarpPatchError::Message(_))
        ));
        assert_eq!(fs::read(&exe).unwrap(), b"not a supported victory-amd.exe");
        assert_eq!(victory_bogdy_exe_state(&bin), VictoryBogdyExeState::Other);
        assert!(find_latest_victory_backup(&bin).is_none());

        // Restore with no backup present.
        assert!(matches!(
            restore_victory_bogdy_backup(&bin),
            Err(LarpPatchError::NoBackup)
        ));

        // Missing exe entirely.
        fs::remove_file(&exe).unwrap();
        assert!(matches!(
            patch_victory_bogdy_exe(&bin),
            Err(LarpPatchError::NoExe)
        ));
        assert_eq!(victory_bogdy_exe_state(&bin), VictoryBogdyExeState::NoExe);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn xinput_state_classifies_payloads() {
        let root = temp_root("xinput-state");
        let bin = layout(&root, "Gimzzy-Larp", "bin", &[]);
        assert_eq!(xinput_state(&bin), XinputState::Missing);
        fs::write(bin.join(DLL_NAME), b"kerosene dll").unwrap();
        assert_eq!(xinput_state(&bin), XinputState::Foreign);
        fs::write(bin.join(DLL_NAME), ORIGINAL_DLL).unwrap();
        assert_eq!(xinput_state(&bin), XinputState::BundledUnlocker);
        fs::write(bin.join(DLL_NAME), PROXY_DLL).unwrap();
        assert_eq!(xinput_state(&bin), XinputState::ControllerProxy);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn unlock_only_keeps_foreign_xinput_on_larpcity() {
        let root = temp_root("unlock-only-kerosene");
        let bin = layout(&root, "Larp", "bin", &["larp.exe"]);
        fs::write(
            bin.parent().unwrap().join("BUILD.txt"),
            b"LarpCity v1.3.0 - Windows",
        )
        .unwrap();
        let (fake, offsets) = fake_larp_exe();
        fs::write(bin.join("larp.exe"), &fake).unwrap();
        fs::write(bin.join(DLL_NAME), b"kerosene xinput").unwrap();

        let msg = install(&bin, InstallMode::UnlockOnly, 0).unwrap();
        assert!(msg.contains("Unlock-only"), "{msg}");
        assert!(msg.contains("left untouched"), "{msg}");
        // Kerosene's DLL is untouched and no controller files were added.
        assert_eq!(fs::read(bin.join(DLL_NAME)).unwrap(), b"kerosene xinput");
        assert_eq!(backup_files(&bin).len(), 0);
        assert!(!bin.join(COMPANION_NAME).exists());
        assert!(!bin.join(SLOT_FILE_NAME).exists());
        // The exe was patched.
        assert_eq!(larp_exe_state(&bin), LarpExeState::Patched);
        let patched = fs::read(bin.join("larp.exe")).unwrap();
        for (i, (_, repl)) in LARP_PATCH_SITES.iter().enumerate() {
            let off = offsets[i];
            assert_eq!(&patched[off..off + repl.len()], *repl, "site {i}");
        }
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn unlock_only_gimzzy_installs_plain_unlocker_without_controller_files() {
        let root = temp_root("unlock-only-gimzzy");
        let bin = layout(&root, "Gimzzy-Larp", "bin", &["larp.exe"]);
        fs::write(bin.join("larp.exe"), b"fake gimzzy build").unwrap();
        fs::write(bin.join(DLL_NAME), b"previous dll").unwrap();

        let msg = install(&bin, InstallMode::UnlockOnly, 0).unwrap();
        assert!(msg.contains("Unlock-only"), "{msg}");
        assert_eq!(fs::read(bin.join(DLL_NAME)).unwrap(), ORIGINAL_DLL);
        let backups = backup_files(&bin);
        assert_eq!(backups.len(), 1);
        assert_eq!(fs::read(&backups[0]).unwrap(), b"previous dll");
        assert!(!bin.join(COMPANION_NAME).exists());
        assert!(!bin.join(SLOT_FILE_NAME).exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn unlock_only_switches_off_previous_controller_proxy() {
        let root = temp_root("unlock-only-switch");
        let bin = layout(&root, "Larp", "bin", &["larp.exe"]);
        fs::write(
            bin.parent().unwrap().join("BUILD.txt"),
            b"LarpCity v1.3.0 - Windows",
        )
        .unwrap();
        let (fake, _) = fake_larp_exe();
        fs::write(bin.join("larp.exe"), &fake).unwrap();
        fs::write(bin.join(DLL_NAME), b"kerosene xinput").unwrap();

        // First: full install (proxy + companion + slot + foreign backup).
        let full = install(&bin, InstallMode::UnlockAndController, 2).unwrap();
        assert!(full.contains("Controller beta installed"), "{full}");
        assert_eq!(fs::read(bin.join(DLL_NAME)).unwrap(), PROXY_DLL);
        assert!(bin.join(COMPANION_NAME).is_file());
        assert_eq!(fs::read(bin.join(SLOT_FILE_NAME)).unwrap(), b"2");
        assert_eq!(backup_files(&bin).len(), 1);
        assert_eq!(xinput_state(&bin), XinputState::ControllerProxy);

        // Then: unlock-only removes the controller layer and restores Kerosene's DLL.
        let msg = install(&bin, InstallMode::UnlockOnly, 0).unwrap();
        assert!(msg.contains("Previous xinput1_4.dll restored"), "{msg}");
        assert_eq!(fs::read(bin.join(DLL_NAME)).unwrap(), b"kerosene xinput");
        assert!(!bin.join(COMPANION_NAME).exists());
        assert!(!bin.join(SLOT_FILE_NAME).exists());
        assert_eq!(larp_exe_state(&bin), LarpExeState::Patched);
        assert_eq!(xinput_state(&bin), XinputState::Foreign);
        let moved_companion = fs::read_dir(&bin).unwrap().flatten().any(|e| {
            e.file_name()
                .to_string_lossy()
                .starts_with(&format!("{COMPANION_NAME}.backup-"))
        });
        let moved_slot = fs::read_dir(&bin).unwrap().flatten().any(|e| {
            e.file_name()
                .to_string_lossy()
                .starts_with(&format!("{SLOT_FILE_NAME}.backup-"))
        });
        assert!(moved_companion, "companion moved to backup");
        assert!(moved_slot, "slot file moved to backup");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn unlock_only_victory_and_minixs_leave_xinput_untouched() {
        // Victory Bogdy: fake supported exe (v2.3.0 layout) + foreign DLL.
        let root = temp_root("unlock-only-victory");
        let bin = layout(&root, "VIctoryBogdy", "v2.3.0", &["victory-amd.exe"]);
        let (fake, _, _) = fake_victory_exe(false);
        fs::write(bin.join("victory-amd.exe"), &fake).unwrap();
        fs::write(bin.join(DLL_NAME), b"kerosene xinput").unwrap();
        let msg = install(&bin, InstallMode::UnlockOnly, 0).unwrap();
        assert!(msg.contains("left untouched"), "{msg}");
        assert_eq!(victory_bogdy_exe_state(&bin), VictoryBogdyExeState::Patched);
        assert_eq!(fs::read(bin.join(DLL_NAME)).unwrap(), b"kerosene xinput");
        assert!(!bin.join(COMPANION_NAME).exists());
        assert!(!bin.join(SLOT_FILE_NAME).exists());
        assert!(!bin.join("unlocker_original.dll").exists());
        let _ = fs::remove_dir_all(&root);

        // MiniXS: fake supported exe + foreign DLL.
        let root = temp_root("unlock-only-minixs");
        let bin = layout(&root, "MiniXS", "bin", &["MiniXS.exe"]);
        let (fake, _) = fake_minixs_exe(0);
        fs::write(bin.join("MiniXS.exe"), &fake).unwrap();
        fs::write(bin.join(DLL_NAME), b"kerosene xinput").unwrap();
        let msg = install(&bin, InstallMode::UnlockOnly, 0).unwrap();
        assert!(msg.contains("left untouched"), "{msg}");
        assert_eq!(minixs_exe_state(&bin), MiniXsExeState::Patched);
        assert_eq!(fs::read(bin.join(DLL_NAME)).unwrap(), b"kerosene xinput");
        assert!(!bin.join(COMPANION_NAME).exists());
        assert!(!bin.join(SLOT_FILE_NAME).exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn unlock_only_failure_leaves_foreign_xinput_and_reports_error() {
        let root = temp_root("unlock-only-fail");
        let bin = layout(&root, "Larp", "bin", &["larp.exe"]);
        fs::write(
            bin.parent().unwrap().join("BUILD.txt"),
            b"LarpCity v1.3.0 - Windows",
        )
        .unwrap();
        fs::write(bin.join("larp.exe"), b"unsupported binary").unwrap();
        fs::write(bin.join(DLL_NAME), b"kerosene xinput").unwrap();
        let err = install(&bin, InstallMode::UnlockOnly, 0).unwrap_err();
        assert!(
            err.contains("Unlock-only installation did not complete"),
            "{err}"
        );
        assert_eq!(fs::read(bin.join(DLL_NAME)).unwrap(), b"kerosene xinput");
        assert!(!bin.join(COMPANION_NAME).exists());
        assert!(!bin.join(SLOT_FILE_NAME).exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn full_install_reports_patch_failure_instead_of_silently_ignoring_it() {
        let root = temp_root("full-victory-warn");
        let bin = layout(&root, "VIctoryBogdy", "v9.9.9", &["victory-amd.exe"]);
        fs::write(bin.join("victory-amd.exe"), b"unsupported victory build").unwrap();
        let msg = install(&bin, InstallMode::UnlockAndController, 0).unwrap();
        assert!(msg.contains("Controller beta installed"), "{msg}");
        assert!(
            msg.contains("Warning: the game executable could not be patched"),
            "{msg}"
        );
        assert_eq!(fs::read(bin.join(DLL_NAME)).unwrap(), PROXY_DLL);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn remove_controller_support_gimzzy_keeps_plain_unlocker() {
        let root = temp_root("remove-controller-gimzzy");
        let bin = layout(&root, "Gimzzy-Larp", "bin", &["larp.exe"]);
        fs::write(bin.join("larp.exe"), b"fake gimzzy build").unwrap();
        install(&bin, InstallMode::UnlockAndController, 0).unwrap();
        assert_eq!(xinput_state(&bin), XinputState::ControllerProxy);

        let msg = remove_controller_support(&bin).unwrap();
        assert!(msg.contains("plain unlocker DLL"), "{msg}");
        assert_eq!(fs::read(bin.join(DLL_NAME)).unwrap(), ORIGINAL_DLL);
        assert!(!bin.join(COMPANION_NAME).exists());
        assert!(!bin.join(SLOT_FILE_NAME).exists());
        assert_eq!(xinput_state(&bin), XinputState::BundledUnlocker);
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
