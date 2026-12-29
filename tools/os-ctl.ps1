param(
    [Parameter(Mandatory = $true)]
    [ValidateSet("sync-color", "clean", "status", "restart-smooth", "argus", "anim-fast", "smooth-style", "find")]
    [string]$Action,
    [string]$Query = "",
    [double]$Tint = 0.3,
    [ValidateSet("relaxed", "normal", "snappy")]
    [string]$Speed = "normal"
)

$ErrorActionPreference = "Continue"

function Get-WallpaperAccent {
    $reg = Get-ItemProperty "HKCU:\Software\WallpaperEngine" -ErrorAction SilentlyContinue
    if (-not $reg -or -not $reg.installPath) { return $null }
    $cfg = Join-Path (Split-Path $reg.installPath -Parent) "config.json"
    if (-not (Test-Path $cfg)) { return $null }
    try {
        $j = Get-Content $cfg -Raw | ConvertFrom-Json
        $wall = $null
        foreach ($prop in $j.PSObject.Properties) {
            $sel = $prop.Value.general.wallpaperconfig.selectedwallpapers
            if ($sel -and $sel.Monitor0.file) { $wall = $sel.Monitor0.file; break }
        }
        if (-not $wall) { return $null }
        $dir = Split-Path $wall -Parent
        $preview = @("preview.jpg","preview.jpeg","preview.png","preview.webp","preview.gif") |
            ForEach-Object { Join-Path $dir $_ } |
            Where-Object { Test-Path $_ } |
            Select-Object -First 1
        if (-not $preview) { return $null }
        Add-Type -AssemblyName System.Drawing
        $bmp = [System.Drawing.Bitmap]::FromFile($preview)
        $sx = [Math]::Max(1, [int]($bmp.Width / 40))
        $sy = [Math]::Max(1, [int]($bmp.Height / 40))
        $rS = 0; $gS = 0; $bS = 0; $wS = 0
        for ($y = 0; $y -lt $bmp.Height; $y += $sy) {
            for ($x = 0; $x -lt $bmp.Width; $x += $sx) {
                $c = $bmp.GetPixel($x, $y)
                $mx = [Math]::Max($c.R, [Math]::Max($c.G, $c.B))
                $mn = [Math]::Min($c.R, [Math]::Min($c.G, $c.B))
                $sat = if ($mx -gt 0) { ($mx - $mn) / [double]$mx } else { 0.0 }
                $lum = ($mx + $mn) / 510.0
                $w = $sat * (1.0 - [Math]::Abs(2.0 * $lum - 1.0))
                if ($w -gt 0.08) { $rS += $c.R * $w; $gS += $c.G * $w; $bS += $c.B * $w; $wS += $w }
            }
        }
        $bmp.Dispose()
        if ($wS -le 0) { return @{ Hex = "#6094f1"; R = 96; G = 148; B = 241 } }
        $r = [Math]::Min(255, [int](($rS / $wS) * 1.25))
        $g = [Math]::Min(255, [int](($gS / $wS) * 1.25))
        $b = [Math]::Min(255, [int](($bS / $wS) * 1.25))
        return @{
            Hex = ("#{0:x2}{1:x2}{2:x2}" -f $r, $g, $b)
            R = $r; G = $g; B = $b
            Abgr = [int](0xff000000 -bor ($b -shl 16) -bor ($g -shl 8) -bor $r)
            Argb = [int](0xc4000000 -bor ($r -shl 16) -bor ($g -shl 8) -bor $b)
        }
    } catch { return $null }
}

switch ($Action) {
    "status" {
        $os = Get-CimInstance Win32_OperatingSystem
        $usedRam = [Math]::Round(($os.TotalVisibleMemorySize - $os.FreePhysicalMemory) / 1MB, 2)
        $totRam = [Math]::Round($os.TotalVisibleMemorySize / 1MB, 2)
        $cpu = (Get-CimInstance Win32_Processor | Measure-Object LoadPercentage -Average).Average
        $cFree = [Math]::Round((Get-PSDrive C).Free / 1GB, 2)
        Write-Host "CPU: ${cpu}% | RAM: $usedRam / $totRam GB | C:\ Free: ${cFree} GB" -ForegroundColor Cyan
        Get-CimInstance Win32_VideoController | Select-Object Name, DriverVersion | Format-Table -AutoSize
        Write-Host "Top 10 Processes by RAM:" -ForegroundColor Yellow
        Get-Process | Sort-Object WorkingSet64 -Descending | Select-Object -First 10 Name, Id, @{N='MB';E={[Math]::Round($_.WorkingSet64/1MB,1)}} | Format-Table -AutoSize
        Write-Host "Custom OS Stack:" -ForegroundColor Yellow
        Get-Process -Name "smooth","argus*","Files*","Everything","windhawk","wallpaper64","glazewm" -ErrorAction SilentlyContinue |
            Select-Object Name, Id, @{N='MB';E={[Math]::Round($_.WorkingSet64/1MB,1)}} | Format-Table -AutoSize
    }
    "sync-color" {
        $a = Get-WallpaperAccent
        if (-not $a) { Write-Host "Could not detect Wallpaper Engine preview."; exit 1 }
        Set-ItemProperty "HKCU:\Software\Microsoft\Windows\DWM" -Name "AccentColor" -Value $a.Abgr -Type DWord -ErrorAction SilentlyContinue
        Set-ItemProperty "HKCU:\Software\Microsoft\Windows\DWM" -Name "ColorizationColor" -Value $a.Argb -Type DWord -ErrorAction SilentlyContinue
        $glaze = "$env:USERPROFILE\.glzr\glazewm\config.yaml"
        if (Test-Path $glaze) {
            $raw = Get-Content $glaze -Raw
            $raw = $raw -replace "(?m)(focused_window:\s*\r?\n\s*border:\s*\r?\n\s*enabled:\s*true\s*\r?\n\s*color:\s*)'#[0-9a-fA-F]{6}'", "`$1'$($a.Hex)'"
            Set-Content $glaze -Value $raw -NoNewline
        }
        $wt = Get-ChildItem "$env:LOCALAPPDATA\Packages\Microsoft.WindowsTerminal*\LocalState\settings.json" -ErrorAction SilentlyContinue | Select-Object -First 1
        if ($wt) {
            $j = Get-Content $wt.FullName -Raw | ConvertFrom-Json
            foreach ($s in $j.schemes) {
                if ($s.name -eq "Lunar Glass") { $s.cursorColor = $a.Hex; $s.blue = $a.Hex }
            }
            $j | ConvertTo-Json -Depth 12 | Set-Content $wt.FullName -Encoding UTF8
        }
        Write-Host "Synced Windows DWM, GlazeWM, and Windows Terminal to $($a.Hex)!" -ForegroundColor Green
    }
    "clean" {
        $beforeFree = [Math]::Round((Get-PSDrive C).Free / 1GB, 2)
        $beforeRam = [Math]::Round((Get-CimInstance Win32_OperatingSystem).FreePhysicalMemory / 1MB, 2)
        Remove-Item "$env:TEMP\*" -Recurse -Force -ErrorAction SilentlyContinue
        # Clear Smooth temp logs if any
        Remove-Item "$env:LOCALAPPDATA\Smooth\out.txt","$env:LOCALAPPDATA\Smooth\err.txt" -Force -ErrorAction SilentlyContinue
        [System.GC]::Collect()
        $afterFree = [Math]::Round((Get-PSDrive C).Free / 1GB, 2)
        $afterRam = [Math]::Round((Get-CimInstance Win32_OperatingSystem).FreePhysicalMemory / 1MB, 2)
        Write-Host "Cleaned temp files! C:\ Free: ${beforeFree} GB -> ${afterFree} GB | Free RAM: ${beforeRam} GB -> ${afterRam} GB" -ForegroundColor Green
    }
    "anim-fast" {
        Set-ItemProperty "HKCU:\Control Panel\Desktop" -Name "MenuShowDelay" -Value "0" -Type String -ErrorAction SilentlyContinue
        Set-ItemProperty "HKCU:\Control Panel\Desktop\WindowMetrics" -Name "MinAnimate" -Value "1" -Type String -ErrorAction SilentlyContinue
        Write-Host "Tuned crisp UI animations (MenuShowDelay=0, smooth DWM window animations)." -ForegroundColor Green
    }
    "smooth-style" {
        $cfg = "$env:LOCALAPPDATA\Smooth\config.toml"
        $raw = Get-Content $cfg -Raw
        $t = [Math]::Round([Math]::Max(0.3, [Math]::Min(0.95, $Tint)), 2)
        $raw = $raw -replace '(?m)^tint\s*=.*$', "tint = $t"
        $raw = $raw -replace '(?m)^speed\s*=.*$', "speed = `"$Speed`""
        Set-Content $cfg -Value $raw -NoNewline
        Write-Host "Updated Smooth config: tint=$t, speed=$Speed" -ForegroundColor Green
    }
    "restart-smooth" {
        Stop-Process -Name "smooth" -Force -ErrorAction SilentlyContinue
        Start-Sleep -Milliseconds 350
        Invoke-CimMethod -ClassName Win32_Process -MethodName Create -Arguments @{ CommandLine = '"C:\Users\thera\Downloads\smooth.exe"' } | Out-Null
        Start-Sleep -Milliseconds 800
        Get-Process -Name "smooth" -ErrorAction SilentlyContinue | Select-Object Name, Id, @{N='MB';E={[Math]::Round($_.WorkingSet64/1MB,1)}}
    }
    "argus" {
        Invoke-CimMethod -ClassName Win32_Process -MethodName Create -Arguments @{ CommandLine = '"C:\Users\thera\AppData\Local\Argus\Argus.exe"' } | Out-Null
    }
    "find" {
        $ev = "C:\Program Files\Everything\Everything.exe"
        if (Test-Path $ev) {
            Start-Process $ev -ArgumentList "-search `"$Query`""
        } else {
            Write-Host "Everything.exe not found at $ev"
        }
    }
}
