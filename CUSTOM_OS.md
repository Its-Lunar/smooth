# Custom OS notes

Commands for managing `Its-Lunar/smooth`, `Its-Lunar/Argus`, Files, GlazeWM, Everything, Wallpaper Engine, and Windows settings from one place.

Run via:
```powershell
powershell -ExecutionPolicy Bypass -File "W:\Projects\smooth\tools\os-ctl.ps1" -Action <action>
```

## Actions

- `status` - CPU, RAM, GPU, free space, top RAM apps, running stack
- `clean` - clears `%TEMP%` and stale Smooth logs
- `sync-color` - reads the Wallpaper Engine accent and updates DWM, GlazeWM, and Terminal
- `anim-fast` - sets `MenuShowDelay = 0` and keeps smooth window animations on
- `smooth-style -Tint 0.3 -Speed snappy` - updates tint (`0.3..0.95`) and speed (`relaxed`/`normal`/`snappy`)
- `restart-smooth` - stops and relaunches `C:\Users\thera\Downloads\smooth.exe` detached
- `argus` - opens Argus
- `find -Query "name"` - opens Everything with a search query

## Build Smooth

```powershell
Set-Location "W:\Projects\smooth"
cargo build --profile fast   # quick dev build
cargo build --release        # stripped ~4.2 MB build
```

## Paths

- Smooth binary: `C:\Users\thera\Downloads\smooth.exe` (backup: `smooth.exe.bak`)
- Smooth config: `C:\Users\thera\AppData\Local\Smooth\config.toml`
- Smooth repo: `W:\Projects\smooth` (`custom/liquid-glass-vinyl-we`)
- Argus binary: `C:\Users\thera\AppData\Local\Argus\Argus.exe`
- Files launcher: `C:\Users\thera\AppData\Local\Files\Files.App.Launcher.exe`
- GlazeWM config: `C:\Users\thera\.glzr\glazewm\config.yaml`
- Admin tweaks: `C:\Users\thera\Downloads\Optimize-Windows-Admin.ps1`
