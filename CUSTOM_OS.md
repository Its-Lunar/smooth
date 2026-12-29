# Custom OS Command Playbook (`CUSTOM_OS.md`)

Reusable commands and workflows for managing **Its-Lunar/smooth**, **Its-Lunar/Argus**, **Files**, **GlazeWM**, **Everything**, **Wallpaper Engine**, and **Windows 11 performance/theming** from one place.

Run any action with:
```powershell
powershell -ExecutionPolicy Bypass -File "C:\Users\thera\.gemini\antigravity\scratch\smooth\tools\os-ctl.ps1" -Action <action>
```

## Quick Actions

| User Phrase / Goal | Action | What It Does |
|---|---|---|
| "sync color / match wallpaper" | `-Action sync-color` | Extracts the dominant accent colour from your active Wallpaper Engine preview, updates Windows DWM `AccentColor` & `ColorizationColor`, updates GlazeWM focused border, and updates Windows Terminal `Lunar Glass` cursor/blue accent. Smooth follows Wallpaper Engine automatically (`accent = ""`). |
| "clean RAM / clear temp / free disk" | `-Action clean` | Safely clears user `%TEMP%`, Smooth stale temp files, Windows Terminal logs, and empties Recycle Bin? (no — leaves Recycle Bin untouched unless asked!), trims idle working sets safely, and prints before/after RAM + `C:\` free space. |
| "check RAM / CPU / GPU / stats" | `-Action status` | Prints live CPU, RAM used/free, top 10 processes by RAM, GPU info, `C:\` free space, and status of `smooth`, `argus`, `Everything`, `windhawk`, `wallpaper64`, and `glazewm`. |
| "find <name>" | `-Action find -Query "<name>"` | Instant file lookup via Everything (`es.exe` if installed, else targeted fast search) or opens Everything with your query. |
| "restart smooth" | `-Action restart-smooth` | Cleanly stops and relaunches `C:\Users\thera\Downloads\smooth.exe` detached via WMI so it stays alive. |
| "open argus / task manager" | `-Action argus` | Launches `C:\Users\thera\AppData\Local\Argus\Argus.exe`. |
| "set smooth tint / speed" | `-Action smooth-style -Tint 0.25 -Speed snappy` | Updates `look.tint` (`0.3..0.95`) and `look.speed` (`relaxed`/`normal`/`snappy`) in `C:\Users\thera\AppData\Local\Smooth\config.toml`. |
| "animation tune (Windows)" | `-Action anim-fast` | Tunes Windows UI animations (`MenuShowDelay = 0`, smooth drag/cursor feel, crisp menu speed) while keeping Smooth's GPU-composited springs buttery smooth. |

## Repo & Build Commands

### Rebuild Smooth (Fast Dev vs. Tiny Release)
```powershell
Set-Location "C:\Users\thera\.gemini\antigravity\scratch\smooth"
cargo build --profile fast   # ~30-60s, for rapid iteration
cargo build --release        # LTO fat, opt-level z, stripped (~4.2 MB)
```

### Push Changes to Fork (`Its-Lunar/smooth`)
```powershell
Set-Location "C:\Users\thera\.gemini\antigravity\scratch\smooth"
git status -s
git add -A
git commit -m "chore: update custom os config and docs"
git push
```

### Elevated Performance Script (Run in Admin PowerShell)
```powershell
Checkpoint-Computer -Description "Before Custom OS Tweaks" -RestorePointType "MODIFY_SETTINGS"
powershell -ExecutionPolicy Bypass -File "$env:USERPROFILE\Downloads\Optimize-Windows-Admin.ps1"
```

## Key File Locations
- **Smooth binary:** `C:\Users\thera\Downloads\smooth.exe` (backup: `smooth.exe.bak`)
- **Smooth config:** `C:\Users\thera\AppData\Local\Smooth\config.toml`
- **Smooth fork repo:** `C:\Users\thera\.gemini\antigravity\scratch\smooth` (`custom/liquid-glass-vinyl-we`)
- **Argus binary:** `C:\Users\thera\AppData\Local\Argus\Argus.exe`
- **Files launcher:** `C:\Users\thera\AppData\Local\Files\Files.App.Launcher.exe` (revert: `UnsetFilesAsDefault.reg`)
- **GlazeWM config:** `C:\Users\thera\.glzr\glazewm\config.yaml`
- **Windows Terminal:** `C:\Users\thera\AppData\Local\Packages\Microsoft.WindowsTerminal_8wekyb3d8bbwe\LocalState\settings.json`
- **Admin optimizer:** `C:\Users\thera\Downloads\Optimize-Windows-Admin.ps1`
