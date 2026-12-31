# Installs DaniOS for the current user only, without administrator rights.
#   .\install.ps1              copy the built files and start
#   .\install.ps1 -Autostart   also start with Windows
#   .\install.ps1 -Look basic   normal Windows with only our picture as wallpaper and a clear taskbar
#   .\install.ps1 -Look simple  our desktop with a still picture and little memory (short: -Simple), for weak PCs
#   .\install.ps1 -Look fancy   our desktop with the moving background
#   .\install.ps1 -NoTasks      without the task manager (same as -TaskManager Off)
# -Look DaniOS means our desktop: fancy, or simple together with -Simple.
param(
    [switch]$Autostart,
    [switch]$Simple,
    [ValidateSet('basic', 'simple', 'fancy', 'DaniOS')][string]$Look,
    [ValidateSet('On', 'Off')][string]$TaskManager,
    [switch]$NoTasks
)
$ErrorActionPreference = 'Stop'

$dist = Join-Path $PSScriptRoot 'dist'
$dest = Join-Path $env:LOCALAPPDATA 'DaniOS'
$list = Join-Path $dest 'installed.txt'
$exe = Join-Path $dest 'DaniMixer.exe'
$run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'

if (-not (Test-Path -LiteralPath (Join-Path $dist 'DaniMixer.exe'))) { throw 'Nothing to install yet. Run build.ps1 first.' }

. (Join-Path $PSScriptRoot 'back-to-normal\stop.ps1')
Stop-DaniOS $dest   # an older copy of ours, if it runs

New-Item -ItemType Directory -Force $dest | Out-Null
$installed = @()
if (Test-Path -LiteralPath $list) { $installed = @(Get-Content -LiteralPath $list) }

foreach ($file in Get-ChildItem -LiteralPath $dist -Recurse -File) {
    $rel = $file.FullName.Substring($dist.Length + 1)
    $to = Join-Path $dest $rel
    # DaniOS.exe is the launcher: it only works next to these scripts, so it is not copied.
    if ($rel -ieq 'DaniOS.exe' -or ($rel -ieq 'DaniTasks.exe' -and ($NoTasks -or $TaskManager -eq 'Off'))) {
        # left out: also take away the one an earlier install put there
        if (($installed -contains $rel) -and (Test-Path -LiteralPath $to)) { Remove-Item -LiteralPath $to -Force -Confirm:$false }
        $installed = @($installed | Where-Object { $_ -ne $rel })
        continue
    }
    New-Item -ItemType Directory -Force (Split-Path $to -Parent) | Out-Null
    try {
        Copy-Item -LiteralPath $file.FullName -Destination $to -Force
    } catch {
        # explorer keeps danibar.dll open after the clear taskbar has been used
        if ($rel -ieq 'danibar.dll') { Write-Warning 'danibar.dll is in use and was not updated. Sign out and run install.ps1 again.' }
        else { throw }
    }
    if ($installed -notcontains $rel) { $installed += $rel }
}

# First install: everything that changes the look or behaviour of Windows starts switched off.
$settings = Join-Path $dest 'look.txt'
if (-not (Test-Path -LiteralPath $settings)) {
    [System.IO.File]::WriteAllLines($settings, [string[]]@('bar=0', 'wall=0', 'start=0', 'lock=0', 'volume=0', 'toasts=0'))
    if ($installed -notcontains 'look.txt') { $installed += 'look.txt' }
}
[System.IO.File]::WriteAllLines($list, [string[]]$installed)

# Without a choice a weak PC still gets the simple look by itself on a first start.
$choice = ''
if ($Look -and $Look -ne 'DaniOS') { $choice = $Look.ToLower() }
elseif ($Simple) { $choice = 'simple' }
elseif ($Look -eq 'DaniOS') { $choice = 'fancy' }
elseif (@(Get-Content -LiteralPath $settings) -contains 'basic=1') { $choice = 'basic' }   # again after uninstall -KeepSettings
if ($choice) { Start-Process -FilePath $exe -ArgumentList '--look', $choice -Wait }

# a way to the settings that works also when nothing of ours is running
$link = Join-Path ([Environment]::GetFolderPath('Programs')) 'DaniOS Settings.lnk'
$shell = New-Object -ComObject WScript.Shell
if (-not (Test-Path -LiteralPath $link)) {
    $shortcut = $shell.CreateShortcut($link)
    $shortcut.TargetPath = $exe
    $shortcut.Arguments = '--settings'
    $shortcut.WorkingDirectory = $dest
    $shortcut.Save()
}

if ($Autostart) {
    # the same entry the "Start with Windows" switch inside the program uses
    Set-ItemProperty -Path $run -Name 'DaniMixer' -Value "`"$exe`" --hidden"
}

$other = @(Get-Process -Name DaniMixer -ErrorAction SilentlyContinue)
if ($other.Count -gt 0) {
    Write-Warning 'Another copy of DaniMixer is running from a different folder, so this one was not started.'
} else {
    Start-Process -FilePath $exe -WorkingDirectory $dest
}
Write-Host "Installed in $dest"
