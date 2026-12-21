# ExeIconPatcher

Patch the icon of **any** Windows `.exe` (or `.dll`) to the GTA VI logo — or to any `.ico` you supply — by replacing its `RT_ICON` / `RT_GROUP_ICON` resources. No rebasing, no compression changes: it uses the standard `BeginUpdateResource` / `UpdateResource` APIs, so the patched file stays a valid PE.

## Usage

```powershell
# Patch in place (backup created first: <target>.icon-backup)
.\ExeIconPatcher.exe C:\Games\MyGame.exe

# Write a patched copy instead (original untouched)
.\ExeIconPatcher.exe C:\Games\MyGame.exe --output C:\Games\MyGame.GTA6.exe

# Use your own .ico
.\ExeIconPatcher.exe C:\Games\MyGame.exe C:\path\to\my.ico
.\ExeIconPatcher.exe C:\Games\MyGame.exe --icon C:\path\to\my.ico --no-backup
```

- Default icon: the embedded GTA VI icon (16–256 px PNG frames).
- In-place mode backs up the original first (`<file>.icon-backup`, numbered if taken); `--no-backup` skips that.
- Works on exes with an existing icon (old icon resources are removed), exes with none, and DLLs.
- Signed targets are detected and warned about — patching invalidates an Authenticode signature.
- Close the target program first; a running/locked exe cannot be patched.

## Taskbar note

The file/Explorer icon always comes from the PE resources this tool patches. The **taskbar button while the program runs** uses the window icon the program sets at runtime: apps that don't set one (or set it from their own embedded icon resource) show the patched logo in the taskbar too. Apps that explicitly set a different runtime icon (e.g. egui/eframe's default icon unless `.with_icon(...)` is used) keep showing that icon until rebuilt — no static patch can override a runtime-set window icon. If Explorer/the taskbar still shows the old cached icon after patching, refresh the icon cache (`ie4uinit.exe -show`) and, for pinned shortcuts, unpin/re-pin the app.

## Build

```powershell
cargo build --release --manifest-path icon-patcher/Cargo.toml
cargo test --manifest-path icon-patcher/Cargo.toml
```

The default embedded icon is `../installer-rust/assets/app.ico` (shared with the installer build).
