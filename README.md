<div align="center">

![Ultimate + Vintage Unlocker banner](assets/banner.svg)

# Ultimate + Vintage Unlocker

**One-click Windows unlocker for Gimzzy-Larp, CNF Larp, LarpCity, larp-amd, Vodka, MiniXS/MiniVI and Victory Bogdy —**
**Ultimate Edition + Vintage Vice City Pack, with controller support.**

[![Latest release](https://img.shields.io/github/v/release/Qu34tin/VI-Larp-UED-VVC-Unlocker?style=for-the-badge&color=8b5cf6)](https://github.com/Qu34tin/VI-Larp-UED-VVC-Unlocker/releases/latest)
[![Total downloads](https://img.shields.io/github/downloads/Qu34tin/VI-Larp-UED-VVC-Unlocker/total?style=for-the-badge&color=06b6d4)](https://github.com/Qu34tin/VI-Larp-UED-VVC-Unlocker/releases)
[![Project website](https://img.shields.io/badge/website-qu34tin.github.io-334155?style=for-the-badge)](https://qu34tin.github.io/VI-Larp-UED-VVC-Unlocker/)
[![Platform](https://img.shields.io/badge/Windows-10%2F11-64748b?style=for-the-badge)](#installation)
[![License: MIT](https://img.shields.io/badge/license-MIT-334155?style=for-the-badge)](LICENSE)

[Download](https://github.com/Qu34tin/VI-Larp-UED-VVC-Unlocker/releases/latest/download/UltimateVintageUnlocker.exe) ·
[Website](https://qu34tin.github.io/VI-Larp-UED-VVC-Unlocker/) ·
[Releases](https://github.com/Qu34tin/VI-Larp-UED-VVC-Unlocker/releases) ·
[Issues](https://github.com/Qu34tin/VI-Larp-UED-VVC-Unlocker/issues)

</div>

A single native Windows executable (written in Rust) that installs the supplied `xinput1_4.dll` unlocker plus a controller proxy into your existing game folder — no extraction, no drivers, no launcher modifications. Launch the game the way you always do.

## Contents

- [Features](#features)
- [Supported runners](#supported-runners)
- [How it works](#how-it-works)
- [Installation](#installation)
- [Command-line reference](#command-line-reference)
- [Recovery](#recovery)
- [Controller diagnostic](#controller-diagnostic)
- [Verify your download](#verify-your-download)
- [Safety and transparency](#safety-and-transparency)
- [Troubleshooting](#troubleshooting)
- [Build from source](#build-from-source)
- [Repository layout](#repository-layout)
- [License](#license)

## Features

| Feature | Description |
| --- | --- |
| **One-click install** | Guided 3-step wizard: pick the game folder, choose controller support or unlock only, confirm. Auto-detection pre-fills your folder. |
| **Seven runner families** | Gimzzy-Larp, CNF Larp, larp-amd, LarpCity, Vodka, MiniXS/MiniVI and Victory Bogdy — identified by exe hash, filename and folder corroboration. |
| **Update-proof unlock** | On Vodka, LarpCity and Victory Bogdy the proxy DLL re-applies the `is_license_valid` override in memory at every launch, so game executable updates cannot strip the unlock. |
| **Controller proxy** | Exports the full standard XInput surface (ordinals 2–8) and forwards to the companion unlocker, system XInput, then the legacy joystick API via your configured slot. |
| **Unlock only (no controller)** | Untick *Install controller support* (or use `--install-unlock-only`) to unlock without the controller proxy. On LarpCity, Vodka, MiniXS/MiniVI and Victory Bogdy an existing `xinput1_4.dll` (for example Kerosene's) is left untouched; a previously installed controller proxy is removed and your previous DLL backup restored. Gimzzy-Larp / CNF Larp get the plain unlocker DLL without the proxy, companion DLL or slot file. |
| **Safe by design** | Every replaced file is backed up first with a unique `backup-<id>` name; writes are staged and verified by hash before they land; foreign DLLs are left untouched in unlock-only mode and backed up before replacement in controller mode. |
| **Exe icon patcher** | Replace any runner exe's icon with the GTA VI logo (original backed up as `<exe>.icon-backup` first) — from the Recovery card or `--patch-icon`. Works for every runner. |
| **Built-in recovery** | Restore any backup, reinstall the original unlocker, disable it, or restore the pristine game exe — anytime, from the wizard or the command line. |
| **Controller diagnostic** | Live XInput + joystick sampling (`--check-controller`) to find the right joystick index; nothing is saved or sent anywhere. |

## Supported runners

| Runner | Folder to select | Unlock method | Controller |
| --- | --- | --- | --- |
| Gimzzy-Larp / CNF Larp / larp-amd | Game folder or its `bin` folder containing `larp.exe` | Bundled unlocker DLL (`xinput1_4.dll`) | Proxy DLL + slot file |
| Gimzzy 2.0–4.0 (any top-folder name) | Top folder or its `bin` folder containing `larp.exe` | Bundled unlocker DLL | Proxy DLL + slot file |
| LarpCity (larpcity/larp) | Game folder or its `bin` folder containing `larp.exe` | `larp.exe` patched in place (five exact sites, verified unique per build); unrecognised builds use the `is_license_valid` override fallback. Original backed up as `larp.exe.backup-<id>` — undo via **Recovery → Restore original larp.exe** or `--restore-larp-backup` | Proxy DLL, full XInput surface |
| Vodka (vodka-win64) | Folder containing `vodka.exe` (standalone NVIDIA RTX runner launching your own copy of the Xbox Series title) | `vodka.exe` `is_license_valid` override (original backed up as `vodka.exe.backup-<id>` first), re-applied in memory at every launch by the runtime patcher | Proxy DLL, full XInput surface (SDL3-compatible) |
| MiniXS / MiniVI | Folder containing `MiniXS.exe` or `MiniVI.exe` | License-object references patched in the exe (v2.1.1, v2.1.2 and v2.2.1 supported; original backed up as `MiniXS.exe.backup-<id>`) — undo via **Recovery → Restore original MiniXS.exe** or `--restore-minixs-backup` | Proxy DLL beside the exe |
| Victory Bogdy | Launcher version folder containing `victory-amd.exe` (also `victory.exe`, `victory-nvidia.exe`, `victory-intel.exe`) | `is_license_valid` licence-object references patched in the runner exe (v1.4.0, v2.2.0, v2.3.0, v2.4.0, v2.5.0, v2.6.0, v2.7.0 and v3.0.0 supported; original backed up as `victory-amd.exe.backup-<id>`) — undo via **Recovery → Restore original Victory exe** or `--restore-victory-backup` | Proxy DLL beside the runner exe (full XInput surface, SDL3-compatible); optional (see unlock only) |

The installer auto-detects a matching folder in your Documents, Desktop, Downloads and Program Files folders, plus the active Victory Bogdy build under `%LOCALAPPDATA%\VIctoryBogdy\launcher\versions`, and validates every selection before touching any file. You can pick either the top game folder (e.g. `…\Larp`) or its `bin` folder — the installer resolves both and shows which executable and runner it detected.

Controller support is optional. Untick **Install controller support** in step 2 (or run `--install-unlock-only`) to unlock without the controller proxy: on runners whose unlock lives in the exe the existing `xinput1_4.dll` is left untouched, so setups such as LarpCity with [Kerosene's `xinput1_4.dll`](https://github.com/Qu34tin/VI-Larp-UED-VVC-Unlocker/issues/27) keep working. If this installer's controller proxy is already present, unlock-only mode removes it and restores your previous `xinput1_4.dll` backup when available.

## How it works

1. **Detection & validation** — the game exe is classified by SHA-256 against known builds, then by filename (`vodka.exe`, `minixs.exe`, `victory-amd.exe`, …), corroborated by the package `BUILD.txt` or folder name. Unknown or foreign files are refused.
2. **Backup first** — every replaced file gets a `xinput1_4.dll.backup-<id>` / `<exe>.backup-<id>` copy in the same folder before anything changes; the `play.cmd` launcher is never touched.
3. **Exe patching where licensing lives in the exe** — LarpCity (`larp.exe` byte sites + `is_license_valid` fallback), Vodka (`is_license_valid` override), MiniXS/MiniVI (license-object retargeting) and Victory Bogdy (license-object retargeting, code-shape signatures with wildcard displacements) are patched in place when the build is recognised; unrecognised builds fall back to the override patch, always with a backup first.
4. **Runtime patcher** — the installed proxy DLL's `DllMain` scans the host exe's loaded image on every launch and re-applies the `is_license_valid` override in memory (`mov al,1; ret`). Because this runs each start, an exe update can no longer strip the unlock on Vodka/LarpCity/Victory Bogdy.
5. **Controller proxy** — the DLL exports all standard XInput functions by name at their original ordinals (2–8: GetState, SetState, GetCapabilities, Enable, GetAudioDeviceIds, GetBatteryInformation, GetKeystroke) and resolves each call against the companion `unlocker_original.dll`, then the system XInput DLL, then your configured joystick slot (`gimzzy_controller_slot.txt`).
6. **Unlock only** — when controller support is unticked, steps 3 (exe patching) and 5 (controller proxy) separate: exe-patched runners are patched as usual with no DLL installed and any existing `xinput1_4.dll` left untouched; Gimzzy-Larp / CNF Larp receive the plain unlocker DLL (`xinput1_4.dll`, same payload as `unlocker_original.dll`) with no companion DLL or slot file. Switching from a previous controller install removes the proxy, restores the newest third-party `xinput1_4.dll.backup-<id>` (e.g. Kerosene's DLL) when one exists, and moves the companion DLL and slot file to backups.

## Installation

1. Download [`UltimateVintageUnlocker.exe`](https://github.com/Qu34tin/VI-Larp-UED-VVC-Unlocker/releases/latest/download/UltimateVintageUnlocker.exe) from the latest release. Nothing else is needed.
2. Close the game, then double-click the installer.
3. **Choose your game folder** — the auto-detected folder is pre-filled; use *Browse…* to pick another one.
4. **Controller (optional)** — to use a gamepad, leave *Install controller support* ticked and select the joystick number (usually `0`). Not sure? Click *Check controller* and move your sticks/buttons; the diagnostic shows live readings and the joystick index. To unlock without controller support (for example to keep Kerosene's `xinput1_4.dll` on LarpCity), untick the checkbox.
5. **Confirm and play** — click *Install + controller* (or *Install unlock only*), confirm, then start the game with your existing launcher (`play.cmd`, LarpCity/larp-amd launcher, Vodka launcher, MiniXS, the Victory Bogdy launcher, …).

No administrator rights are required, but the selected folder must be writable.

## Command-line reference

| Command | Effect |
| --- | --- |
| `UltimateVintageUnlocker.exe --check-controller [seconds]` | Live controller diagnostic for 1–120 seconds (default 15). |
| `UltimateVintageUnlocker.exe --patch-larpcity-exe <game-or-bin-folder> [--force]` | Patch `larp.exe`/`vodka.exe` in place (`--force` also patches unrecognised builds via the override fallback). |
| `UltimateVintageUnlocker.exe --restore-larp-backup <game-or-bin-folder>` | Restore the pristine `larp.exe` from its newest backup (patched exe is backed up first). |
| `UltimateVintageUnlocker.exe --patch-minixs-exe <game-or-bin-folder>` | Patch `MiniXS.exe`/`MiniVI.exe` license references in place. |
| `UltimateVintageUnlocker.exe --restore-minixs-backup <game-or-bin-folder>` | Restore the pristine MiniXS/MiniVI exe from its newest backup. |
| `UltimateVintageUnlocker.exe --patch-victory-exe <victory-bogdy-folder>` | Patch the Victory Bogdy runner exe (`victory-amd.exe` and the other profiles) license references in place. |
| `UltimateVintageUnlocker.exe --restore-victory-backup <victory-bogdy-folder>` | Restore the pristine Victory Bogdy runner exe from its newest backup. |
| `UltimateVintageUnlocker.exe --install-unlock-only <game-or-bin-folder>` | Install the unlock only (no controller proxy, companion DLL or slot file). On LarpCity, Vodka, MiniXS/MiniVI and Victory Bogdy an existing `xinput1_4.dll` is left untouched; Gimzzy-Larp / CNF Larp get the plain unlocker DLL. |
| `UltimateVintageUnlocker.exe --remove-controller <game-or-bin-folder>` | Remove the controller proxy installed by this installer while keeping the unlock; restores a previous `xinput1_4.dll` backup (e.g. Kerosene's) when available. |
| `UltimateVintageUnlocker.exe --patch-icon <game-or-bin-folder-or-exe>` | Replace the runner exe's icon with the embedded GTA VI icon (backup created first). |

```powershell
UltimateVintageUnlocker.exe --patch-larpcity-exe <game-or-bin-folder>
UltimateVintageUnlocker.exe --restore-larp-backup <game-or-bin-folder>
UltimateVintageUnlocker.exe --patch-minixs-exe <game-or-bin-folder>
UltimateVintageUnlocker.exe --restore-minixs-backup <game-or-bin-folder>
UltimateVintageUnlocker.exe --patch-victory-exe <victory-bogdy-folder>
UltimateVintageUnlocker.exe --restore-victory-backup <victory-bogdy-folder>
UltimateVintageUnlocker.exe --install-unlock-only <game-or-bin-folder>
UltimateVintageUnlocker.exe --remove-controller <game-or-bin-folder>
UltimateVintageUnlocker.exe --patch-icon <game-or-bin-folder-or-exe>
UltimateVintageUnlocker.exe --check-controller 15
```

Notes: `--flag=<path>` works as well as `--flag <path>`, and the path may be the game folder, its `bin` folder, or the exe file itself. Set `LARP_NO_PAUSE=1` to skip the "Press Enter" pause in diagnostic/CLI windows.

## Recovery

Every replaced file is backed up first (`xinput1_4.dll.backup-<id>` in the same folder). The **Recovery** card in the installer can, at any time:

- **Restore a backup** — put back any installer-created DLL backup.
- **Restore original unlocker** — reinstall the bundled unlocker DLL (controller proxy disabled).
- **Disable unlocker** — move the exact bundled unlocker DLL into a backup.
- **Restore original larp.exe** — put back the pristine `larp.exe` from the newest `larp.exe.backup-<id>` (LarpCity; the patched exe is backed up first). For Vodka, rename `vodka.exe.backup-<id>` back to `vodka.exe` to undo.
- **Restore original Victory exe** — put back the pristine Victory Bogdy runner from the newest `victory-amd.exe.backup-<id>` (the patched exe is backed up first).
- **Remove controller support** — remove the controller proxy installed by this installer while keeping the unlock. On LarpCity, Vodka, MiniXS/MiniVI and Victory Bogdy a previous `xinput1_4.dll` backup (for example Kerosene's) is restored when available; on Gimzzy-Larp / CNF Larp the proxy is replaced by the plain unlocker DLL. The companion DLL and slot file are moved to backups.
- **Patch exe icon (GTA VI)** — replace the runner exe's icon with the embedded GTA VI icon (the original is backed up as `<exe>.icon-backup`).

## Controller diagnostic

Run `UltimateVintageUnlocker.exe --check-controller [seconds]` (1–120, default 15) from a terminal, or use the *Check controller* button in the wizard. It samples Windows XInput and the legacy joystick API and prints live stick/button readings plus device names. Move each control for a couple of seconds — the index whose readings change is the joystick number to select in the wizard. Nothing is saved or sent anywhere.

## Verify your download

| File | SHA-256 |
| --- | --- |
| `UltimateVintageUnlocker.exe` (v2.0.12 installer) | `436647F26C6885A046D07460CD2AD9F6AC7A3D3BD2329A97BD0D03AF29A28756` |
| Bundled unlocker DLL (`xinput1_4.dll`) | `9DFEAE0B32A3E39377906707148235792CB167432911CAC60360B05D69533ECF` |
| Controller-proxy DLL (`proxy/xinput1_4.dll`, installed with controller support) | `2F080DCC3B116133003AEBB59D2F94A6767907E85B5A4AC41F7AA6C45AA5023A` |

```powershell
Get-FileHash -LiteralPath '.\UltimateVintageUnlocker.exe' -Algorithm SHA256
```

The hash only proves your file matches the published one — it says nothing about safety.

## Safety and transparency

- **Unsigned binaries:** the installer and the bundled DLLs have no Authenticode signature, so Windows SmartScreen will warn you. That is expected for unsigned binaries — verify the SHA-256 hashes above if in doubt.
- **A DLL runs code inside the game process.** The supplied unlocker payload's origin has not been independently verified. Only use it if you trust the source and are entitled to use the content.
- **Reversible by design:** every change is backed up first and can be undone from the Recovery card or the command line. Foreign `xinput1_4.dll` files (e.g. a DLL that does not match the bundled payload) are left untouched in unlock-only mode and backed up as `xinput1_4.dll.backup-<id>` before the controller proxy replaces them in controller mode.

## Troubleshooting

| Problem | Fix |
| --- | --- |
| **Folder rejected** | Pick the `bin` folder containing `larp.exe` (or the folder containing `vodka.exe` / `MiniXS.exe` / `victory-amd.exe`). The installer validates the folder and refuses anything that is not a supported layout. |
| **File-in-use / permission error** | Close the game and make sure your account can write to the selected folder. |
| **"Already installed"** | The DLL in the folder already matches the bundled one; nothing was changed. The controller slot can still be updated. |
| **Controller not recognised in game** | Make sure you are on v2.0.7 or newer (the proxy now exports the full XInput surface SDL3/LarpCity need), then rerun the installer and re-check the joystick number with *Check controller*. Device numbers can shift when devices are reconnected. |
| **Controller shows in the diagnostic but not in game** | The diagnostic reads Windows APIs, not the game; a detected device is not a guarantee of in-game support. Try a different slot number, and verify the game folder actually contains the installed `xinput1_4.dll` + `unlocker_original.dll`. |
| **After a game update** | Updates may overwrite `bin` files — rerun the installer. On Vodka, LarpCity and Victory Bogdy the runtime patcher re-applies the unlock in memory every launch (when its proxy DLL is loaded), so an exe-only update no longer strips it. |
| **Controller drift / camera spins with Kerosene (LarpCity)** | This installer's controller proxy conflicts with setups that rely on Kerosene's `xinput1_4.dll`. Rerun the installer with *Install controller support* unticked (or run `--install-unlock-only`): `larp.exe` is patched and Kerosene's DLL is left untouched. If the proxy was already installed, use *Recovery → Remove controller support* (or `--remove-controller`) to restore your previous DLL backup. |
| **Victory Bogdy not recognised (v2.7.0 / v3.0.0)** | Use v2.0.12 or newer. Earlier v2.0.11 was built from a branch that predates Victory Bogdy support and asks for `larp.exe`/`MiniXS.exe`; v2.0.12 recognises `victory-amd.exe` and patches v1.4.0, v2.2.0–v2.7.0 and v3.0.0. |
| **Windows SmartScreen warning** | Expected for unsigned binaries. Verify the SHA-256 above, then choose *More info → Run anyway* only if you trust the source. |

## Build from source

Prerequisites: [Rust](https://rustup.rs) (`cargo` on PATH) for the installer, and Visual Studio Build Tools (MSVC `cl.exe` + Windows SDK) only if you rebuild the proxy DLL.

**Rebuild the controller proxy** (open the *x64 Native Tools Command Prompt*, then):

```bat
cl -nologo -LD -W3 -GS- -DNDEBUG proxy\proxy.c proxy\proxy.def -Feproxy\xinput1_4.dll winmm.lib
```

After rebuilding, update `EXPECTED_PROXY_HASH` in `installer-rust/src/core.rs` to the new file's SHA-256 (`Get-FileHash proxy\xinput1_4.dll -Algorithm SHA256`) — the installer refuses mismatched payloads at install time.

**Build the installer:**

```powershell
cargo build --release --manifest-path installer-rust/Cargo.toml
Copy-Item installer-rust\target\release\larp-unlocker-installer.exe .\UltimateVintageUnlocker.exe
```

The exe icon is embedded by the `winresource` build dependency (`installer-rust/build.rs`) when the Windows SDK resource compiler is present. Run the test suite with:

```powershell
cargo test --manifest-path installer-rust/Cargo.toml
```

## Repository layout

| Path | Contents |
| --- | --- |
| `installer-rust/` | The native installer (Rust + egui): wizard GUI, file operations, exe patching, controller diagnostic |
| `proxy/` | Controller-proxy C source (`proxy.c`, `mapping.h`), `proxy.def` exports, and the prebuilt `xinput1_4.dll` payload |
| `xinput1_4.dll` | Bundled unlocker payload (embedded in the installer at build time) |
| `icon-patcher/` | Standalone Rust CLI that patches an exe icon (embedded GTA VI icon) |
| `assets/` | Project banner artwork |
| `docs/` | Project website (GitHub Pages) |

## License

Installer source code is MIT licensed (see [LICENSE](LICENSE)). The bundled DLL payloads, artwork and website assets are not covered by that license and are provided as-is without warranty. Use at your own risk, and only with content you are entitled to use.
