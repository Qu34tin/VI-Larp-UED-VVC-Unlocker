#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod core;
mod diagnostic;
pub(crate) mod icon;

use std::path::{Path, PathBuf};

const PATCH_FLAG: &str = "--patch-larpcity-exe";
const RESTORE_FLAG: &str = "--restore-larp-backup";
const MINIXS_PATCH_FLAG: &str = "--patch-minixs-exe";
const MINIXS_RESTORE_FLAG: &str = "--restore-minixs-backup";
const FORCE_FLAG: &str = "--force";
const ICON_FLAG: &str = "--patch-icon";

/// Value for `--flag <path>` or `--flag=<path>`; `Some(None)` when the flag
/// is present but has no usable value.
fn flag_value(args: &[String], flag: &str) -> Option<Option<String>> {
    let prefix = format!("{flag}=");
    for arg in args {
        if let Some(value) = arg.strip_prefix(&prefix) {
            return Some(if value.is_empty() {
                None
            } else {
                Some(value.to_string())
            });
        }
    }
    if let Some(pos) = args.iter().position(|a| a == flag) {
        return Some(match args.get(pos + 1) {
            Some(value) if !value.starts_with("--") => Some(value.clone()),
            _ => None,
        });
    }
    None
}

/// Accept a bin folder, its top folder, or the `larp.exe` file itself.
fn cli_bin_path(value: &str) -> PathBuf {
    let path = PathBuf::from(value);
    if path.is_file() {
        path.parent().map(Path::to_path_buf).unwrap_or(path)
    } else {
        path
    }
}

fn maybe_pause(created_console: bool) {
    if created_console && std::env::var("LARP_NO_PAUSE").as_deref() != Ok("1") {
        println!("\nPress Enter to close this window.");
        let mut line = String::new();
        let _ = std::io::stdin().read_line(&mut line);
    }
}

fn print_usage() {
    println!("Usage:");
    println!("  UltimateVintageUnlocker.exe {PATCH_FLAG} <game-or-bin-folder> [{FORCE_FLAG}]");
    println!("  UltimateVintageUnlocker.exe {RESTORE_FLAG} <game-or-bin-folder>");
    println!("  UltimateVintageUnlocker.exe {MINIXS_PATCH_FLAG} <game-or-bin-folder>");
    println!("  UltimateVintageUnlocker.exe {MINIXS_RESTORE_FLAG} <game-or-bin-folder>");
    println!("  UltimateVintageUnlocker.exe {ICON_FLAG} <game-or-bin-folder-or-exe>");
}

/// Handle `--patch-larpcity-exe` / `--restore-larp-backup`.
/// Returns the exit code when either flag was given.
fn run_larp_cli(args: &[String]) -> Option<i32> {
    let patch = flag_value(args, PATCH_FLAG);
    let restore = flag_value(args, RESTORE_FLAG);
    if patch.is_none() && restore.is_none() {
        return None;
    }
    let attached = diagnostic::ensure_console();
    let created_console = !attached;

    if patch.is_some() && restore.is_some() {
        println!("Pass only one of {PATCH_FLAG} and {RESTORE_FLAG}.");
        print_usage();
        maybe_pause(created_console);
        return Some(2);
    }
    let (is_patch, value) = match (patch, restore) {
        (Some(v), None) => (true, v),
        (None, Some(v)) => (false, v),
        _ => unreachable!(),
    };
    let Some(value) = value else {
        print_usage();
        maybe_pause(created_console);
        return Some(2);
    };

    let bin = cli_bin_path(&value);
    let force = args.iter().any(|a| a == FORCE_FLAG);
    let result = if is_patch {
        core::patch_larpcity_exe(&bin, force)
    } else {
        core::restore_larp_exe_backup(&bin)
    };
    let code = match result {
        Ok(report) => {
            if is_patch && report.already_patched {
                println!("larp.exe is already patched: {}", report.exe.display());
                println!("SHA-256: {}", report.sha256_after);
            } else if is_patch {
                println!("larp.exe patched: {}", report.exe.display());
                if let Some(backup) = &report.backup {
                    println!("Original backed up as: {}", backup.display());
                }
                println!("SHA-256 before: {}", report.sha256_before);
                println!("SHA-256 after:  {}", report.sha256_after);
            } else {
                println!("Original larp.exe restored: {}", report.exe.display());
                match &report.backup {
                    Some(backup) => {
                        println!("Patched exe backed up as: {}", backup.display());
                    }
                    None => println!("No prior larp.exe was present to back up."),
                }
                println!("SHA-256 after:  {}", report.sha256_after);
            }
            0
        }
        Err(e) => {
            println!("Error: {e}");
            1
        }
    };
    maybe_pause(created_console);
    Some(code)
}

/// Handle `--patch-minixs-exe` / `--restore-minixs-backup`.
/// Returns the exit code when either flag was given.
fn run_minixs_cli(args: &[String]) -> Option<i32> {
    let patch = flag_value(args, MINIXS_PATCH_FLAG);
    let restore = flag_value(args, MINIXS_RESTORE_FLAG);
    if patch.is_none() && restore.is_none() {
        return None;
    }
    let attached = diagnostic::ensure_console();
    let created_console = !attached;

    if patch.is_some() && restore.is_some() {
        println!("Pass only one of {MINIXS_PATCH_FLAG} and {MINIXS_RESTORE_FLAG}.");
        print_usage();
        maybe_pause(created_console);
        return Some(2);
    }
    let (is_patch, value) = match (patch, restore) {
        (Some(v), None) => (true, v),
        (None, Some(v)) => (false, v),
        _ => unreachable!(),
    };
    let Some(value) = value else {
        print_usage();
        maybe_pause(created_console);
        return Some(2);
    };

    let bin = cli_bin_path(&value);
    let result = if is_patch {
        core::patch_minixs_exe(&bin)
    } else {
        core::restore_minixs_backup(&bin)
    };
    let code = match result {
        Ok(report) => {
            if is_patch && report.already_patched {
                println!("MiniXS.exe is already patched: {}", report.exe.display());
                println!("SHA-256: {}", report.sha256_after);
            } else if is_patch {
                println!("MiniXS.exe patched: {}", report.exe.display());
                if let Some(backup) = &report.backup {
                    println!("Original backed up as: {}", backup.display());
                }
                println!("SHA-256 before: {}", report.sha256_before);
                println!("SHA-256 after:  {}", report.sha256_after);
            } else {
                println!("Original MiniXS.exe restored: {}", report.exe.display());
                match &report.backup {
                    Some(backup) => {
                        println!("Patched exe backed up as: {}", backup.display());
                    }
                    None => println!("No prior MiniXS.exe was present to back up."),
                }
                println!("SHA-256 after:  {}", report.sha256_after);
            }
            0
        }
        Err(e) => {
            println!("Error: {e}");
            1
        }
    };
    maybe_pause(created_console);
    Some(code)
}

/// Handle `--patch-icon <folder-or-exe>`: replace the runner exe's icon
/// with the embedded GTA VI icon (backup created first).
/// Returns the exit code when the flag was given.
fn run_icon_cli(args: &[String]) -> Option<i32> {
    let value = flag_value(args, ICON_FLAG)?;
    let attached = diagnostic::ensure_console();
    let created_console = !attached;
    let Some(value) = value else {
        print_usage();
        maybe_pause(created_console);
        return Some(2);
    };
    let code = match core::patch_runner_icon(&PathBuf::from(&value)) {
        Ok(report) => {
            println!("Icon patched: {}", report.exe.display());
            println!("Original backed up as: {}", report.backup.display());
            println!(
                "Icon frames: {} ({} old resource(s) removed)",
                report.frames, report.removed
            );
            if report.was_signed {
                println!("Warning: the exe was signed; its signature is now invalid.");
            }
            0
        }
        Err(e) => {
            println!("Error: {e}");
            1
        }
    };
    maybe_pause(created_console);
    Some(code)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--check-controller") {
        std::process::exit(diagnostic::run(&args));
    }
    if let Some(code) = run_larp_cli(&args) {
        std::process::exit(code);
    }
    if let Some(code) = run_minixs_cli(&args) {
        std::process::exit(code);
    }
    if let Some(code) = run_icon_cli(&args) {
        std::process::exit(code);
    }
    app::run();
}
