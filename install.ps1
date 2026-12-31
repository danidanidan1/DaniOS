# Installs DaniOS for the current user only, without administrator rights.
#   .\install.ps1              copy the built files and start
#   .\install.ps1 -Autostart   also start with Windows
param([switch]$Autostart)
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
$look = Join-Path $dest 'look.txt'
if (-not (Test-Path -LiteralPath $look)) {
    [System.IO.File]::WriteAllLines($look, [string[]]@('bar=0', 'wall=0', 'start=0', 'lock=0', 'volume=0', 'toasts=0'))
    if ($installed -notcontains 'look.txt') { $installed += 'look.txt' }
}
[System.IO.File]::WriteAllLines($list, [string[]]$installed)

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
