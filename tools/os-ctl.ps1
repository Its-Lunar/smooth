param(
    [Parameter(Mandatory = $true)]
    [ValidateSet("sync-color", "clean", "status", "restart-smooth", "argus", "anim-fast", "smooth-style", "find", "game-on", "game-off", "benchmark", "startup-audit", "update")]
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
        if ($wS -le 0) { return @{ Hex = "#6094f1"; Abgr = [int]0xfff19460; Argb = [int]0xc46094f1 } }
        $r = [Math]::Min(255, [int](($rS / $wS) * 1.25))
        $g = [Math]::Min(255, [int](($gS / $wS) * 1.25))
        $b = [Math]::Min(255, [int](($bS / $wS) * 1.25))
        # DWM AccentColor expects ABGR; ColorizationColor expects ARGB
        return @{
            Hex  = ("#{0:x2}{1:x2}{2:x2}" -f $r, $g, $b)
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
        Write-Host "cpu: ${cpu}% | ram: $usedRam / $totRam GB | c: ${cFree} GB free"
        Get-CimInstance Win32_VideoController | Select-Object Name, DriverVersion | Format-Table -AutoSize
        Get-Process | Sort-Object WorkingSet64 -Descending | Select-Object -First 10 Name, Id, @{N='MB';E={[Math]::Round($_.WorkingSet64/1MB,1)}} | Format-Table -AutoSize
        Get-Process -Name "smooth","argus*","Files*","Everything","windhawk","wallpaper64","glazewm" -ErrorAction SilentlyContinue |
            Select-Object Name, Id, @{N='MB';E={[Math]::Round($_.WorkingSet64/1MB,1)}} | Format-Table -AutoSize
    }
    "sync-color" {
        $a = Get-WallpaperAccent
        if (-not $a) { Write-Host "no Wallpaper Engine preview found"; exit 1 }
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
        Write-Host "synced accent to $($a.Hex)"
    }
    "clean" {
        $beforeFree = [Math]::Round((Get-PSDrive C).Free / 1GB, 2)
        Remove-Item "$env:TEMP\*" -Recurse -Force -ErrorAction SilentlyContinue
        Remove-Item "$env:LOCALAPPDATA\Smooth\out.txt","$env:LOCALAPPDATA\Smooth\err.txt" -Force -ErrorAction SilentlyContinue
        $afterFree = [Math]::Round((Get-PSDrive C).Free / 1GB, 2)
        Write-Host "c: free $beforeFree GB -> $afterFree GB"
    }
    "anim-fast" {
        Set-ItemProperty "HKCU:\Control Panel\Desktop" -Name "MenuShowDelay" -Value "0" -Type String -ErrorAction SilentlyContinue
        Set-ItemProperty "HKCU:\Control Panel\Desktop\WindowMetrics" -Name "MinAnimate" -Value "1" -Type String -ErrorAction SilentlyContinue
        Write-Host "menu delay set to 0ms"
    }
    "smooth-style" {
        $cfg = "$env:LOCALAPPDATA\Smooth\config.toml"
        if (-not (Test-Path $cfg)) { Write-Host "smooth config not found"; exit 1 }
        $raw = Get-Content $cfg -Raw
        $t = [Math]::Round([Math]::Max(0.3, [Math]::Min(0.95, $Tint)), 2)
        $raw = $raw -replace '(?m)^tint\s*=.*$', "tint = $t"
        $raw = $raw -replace '(?m)^speed\s*=.*$', "speed = `"$Speed`""
        Set-Content $cfg -Value $raw -NoNewline
        Write-Host "smooth: tint=$t speed=$Speed"
    }
    "restart-smooth" {
        $exe = Join-Path $env:USERPROFILE "Downloads\smooth.exe"
        if (-not (Test-Path $exe)) { $exe = "$env:LOCALAPPDATA\LunarOS\smooth.exe" }
        if (-not (Test-Path $exe)) { Write-Host "smooth.exe not found"; exit 1 }
        $item = Get-Item -LiteralPath $exe -Force
        if ($item.Attributes -band [System.IO.FileAttributes]::ReparsePoint) { Write-Host "refusing reparse point: $exe"; exit 1 }
        Stop-Process -Name "smooth" -Force -ErrorAction SilentlyContinue
        Start-Sleep -Milliseconds 350
        Invoke-CimMethod -ClassName Win32_Process -MethodName Create -Arguments @{ CommandLine = "`"$exe`"" } | Out-Null
        Start-Sleep -Milliseconds 800
        Get-Process -Name "smooth" -ErrorAction SilentlyContinue | Select-Object Name, Id, @{N='MB';E={[Math]::Round($_.WorkingSet64/1MB,1)}}
    }
    "argus" {
        $exe = "$env:LOCALAPPDATA\Argus\Argus.exe"
        if (-not (Test-Path $exe)) { Write-Host "Argus.exe not found"; exit 1 }
        $item = Get-Item -LiteralPath $exe -Force
        if ($item.Attributes -band [System.IO.FileAttributes]::ReparsePoint) { Write-Host "refusing reparse point: $exe"; exit 1 }
        Invoke-CimMethod -ClassName Win32_Process -MethodName Create -Arguments @{ CommandLine = "`"$exe`"" } | Out-Null
    }
    "find" {
        $ev = "C:\Program Files\Everything\Everything.exe"
        if (-not (Test-Path $ev)) { Write-Host "Everything.exe not found"; exit 1 }
        $item = Get-Item -LiteralPath $ev -Force
        if ($item.Attributes -band [System.IO.FileAttributes]::ReparsePoint) { Write-Host "refusing reparse point: $ev"; exit 1 }
        $safeQuery = $Query.Replace('"', '')
        Start-Process -FilePath $ev -ArgumentList @("-search", $safeQuery)
    }
    "game-on" {
        $we = Get-ItemProperty "HKCU:\Software\WallpaperEngine" -ErrorAction SilentlyContinue
        if ($we -and $we.installPath -and (Test-Path $we.installPath)) {
            Start-Process $we.installPath -ArgumentList "-control", "pause" -WindowStyle Hidden -ErrorAction SilentlyContinue
            Write-Host "paused wallpaper engine"
        }
        New-Item "HKCU:\Software\Microsoft\GameBar" -Force -ErrorAction SilentlyContinue | Out-Null
        Set-ItemProperty "HKCU:\Software\Microsoft\GameBar" -Name "AllowAutoGameMode" -Value 1 -Type DWord -ErrorAction SilentlyContinue
        Set-ItemProperty "HKCU:\Software\Microsoft\GameBar" -Name "AutoGameModeEnabled" -Value 1 -Type DWord -ErrorAction SilentlyContinue
        $hp = powercfg /list | Select-String "High performance" | Select-Object -First 1
        if ($hp -and $hp.Line -match '([0-9a-fA-F\-]{36})') {
            powercfg /setactive $matches[1] | Out-Null
            Write-Host "power plan: high performance"
        }
        $freeRam = [Math]::Round((Get-CimInstance Win32_OperatingSystem).FreePhysicalMemory / 1MB, 2)
        Write-Host "game mode on ($freeRam GB free)"
    }
    "game-off" {
        $we = Get-ItemProperty "HKCU:\Software\WallpaperEngine" -ErrorAction SilentlyContinue
        if ($we -and $we.installPath -and (Test-Path $we.installPath)) {
            Start-Process $we.installPath -ArgumentList "-control", "play" -WindowStyle Hidden -ErrorAction SilentlyContinue
            Write-Host "resumed wallpaper engine"
        }
        $bal = powercfg /list | Select-String "Balanced" | Select-Object -First 1
        if ($bal -and $bal.Line -match '([0-9a-fA-F\-]{36})') {
            powercfg /setactive $matches[1] | Out-Null
            Write-Host "power plan: balanced"
        }
        Write-Host "game mode off"
    }
    "benchmark" {
        $os = Get-CimInstance Win32_OperatingSystem
        $snap = [PSCustomObject]@{
            timestamp      = (Get-Date).ToString("o")
            ram_total_mb   = [Math]::Round($os.TotalVisibleMemorySize / 1024, 1)
            ram_used_mb    = [Math]::Round(($os.TotalVisibleMemorySize - $os.FreePhysicalMemory) / 1024, 1)
            process_count  = (Get-Process).Count
            c_free_gb      = [Math]::Round((Get-PSDrive C).Free / 1GB, 2)
            smooth_mb      = [Math]::Round(((Get-Process -Name "smooth" -ErrorAction SilentlyContinue | Measure-Object WorkingSet64 -Sum).Sum / 1MB), 1)
            explorer_mb    = [Math]::Round(((Get-Process -Name "explorer" -ErrorAction SilentlyContinue | Measure-Object WorkingSet64 -Sum).Sum / 1MB), 1)
            lunar_stack_mb = [Math]::Round(((Get-Process -Name "smooth","argus*","Everything","windhawk" -ErrorAction SilentlyContinue | Measure-Object WorkingSet64 -Sum).Sum / 1MB), 1)
        }
        $dir = Join-Path $env:LOCALAPPDATA "LunarOS"
        New-Item -ItemType Directory -Force -Path $dir | Out-Null
        $out = Join-Path $dir "benchmark.json"
        $snap | ConvertTo-Json | Set-Content -Path $out -Encoding UTF8
        $snap | Format-List
        Write-Host "saved: $out"
    }
    "startup-audit" {
        $run = Get-ItemProperty "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run" -ErrorAction SilentlyContinue
        if ($run) {
            $run.PSObject.Properties | Where-Object { $_.Name -notlike "PS*" } | ForEach-Object {
                $rawCmd = [string]$_.Value
                $exePath = if ($rawCmd -match '^\s*"([^"]+)"') { $matches[1] } else { ($rawCmd.Trim() -split '\s+')[0] }
                $exeName = [System.IO.Path]::GetFileNameWithoutExtension($exePath)
                $mb = if ($exeName) { [Math]::Round(((Get-Process -Name $exeName -ErrorAction SilentlyContinue | Measure-Object WorkingSet64 -Sum).Sum / 1MB), 1) } else { 0.0 }
                [PSCustomObject]@{ Name = $_.Name; RunningMB = $mb; Command = $rawCmd }
            } | Sort-Object RunningMB -Descending | Format-Table -AutoSize
        }
    }
    "update" {
        $current = "v2.0.0"
        Write-Host "checking releases (current: $current)..."
        try {
            $rel = Invoke-RestMethod -Uri "https://api.github.com/repos/Its-Lunar/LunarOS/releases/latest" -Headers @{ "User-Agent" = "LunarOS-Updater/2.0" } -TimeoutSec 15
            $latest = [string]$rel.tag_name
            if (-not $latest -or $latest -eq $current) {
                Write-Host "already on latest ($current)"
                exit 0
            }
            $ver = $latest.TrimStart('v')
            $expectedName = "LunarOS_${ver}_x64-setup.exe"
            $asset = $rel.assets | Where-Object { $_.name -eq $expectedName -or $_.name -eq "LunarOS-Installer.exe" } | Select-Object -First 1
            $sums = $rel.assets | Where-Object { $_.name -eq "SHA256SUMS.txt" } | Select-Object -First 1
            if (-not $asset -or -not $sums -or -not ($asset.browser_download_url -like "https://github.com/Its-Lunar/LunarOS/releases/download/*") -or -not ($sums.browser_download_url -like "https://github.com/Its-Lunar/LunarOS/releases/download/*")) {
                Write-Host "new release $latest found at $($rel.html_url) (verify SHA256SUMS.txt manually)"
                exit 0
            }
            $sumsText = Invoke-RestMethod -Uri $sums.browser_download_url -TimeoutSec 15
            $expectedHash = $null
            foreach ($line in ($sumsText -split "`r?`n")) {
                if ($line -match '^\s*([0-9a-fA-F]{64})\s+\*?(.+?)\s*$' -and $matches[2] -eq $asset.name) {
                    $expectedHash = $matches[1].ToLower()
                    break
                }
            }
            if (-not $expectedHash) {
                Write-Host "missing SHA256 entry for $($asset.name); aborting download"
                exit 1
            }
            $out = Join-Path $env:USERPROFILE "Downloads\$($asset.name)"
            Invoke-WebRequest -Uri $asset.browser_download_url -OutFile $out -TimeoutSec 120
            $actualHash = (Get-FileHash -Path $out -Algorithm SHA256).Hash.ToLower()
            if ($actualHash -ne $expectedHash) {
                Remove-Item $out -Force -ErrorAction SilentlyContinue
                Write-Host "SHA256 mismatch for $($asset.name); removed file"
                exit 1
            }
            Write-Host "downloaded and verified $out (sha256 OK)"
        } catch {
            Write-Host "update check failed: $($_.Exception.Message)"
            exit 1
        }
    }
}
