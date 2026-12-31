# Stops DaniOS, switches its desktop parts off and shows the Windows taskbar again.
# Works from the install folder and from dist\ (the programs are one folder up).
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'stop.ps1')
$folder = Split-Path $PSScriptRoot -Parent

Stop-DaniOS $folder

# so that the next start does not turn them on again
$look = Join-Path $folder 'look.txt'
if (Test-Path -LiteralPath $look) {
    $keep = @(Get-Content -LiteralPath $look | Where-Object { $_ -notmatch '^(bar|wall|start|lock|volume|toasts|mixer|kept|chosen)=' -and $_.Trim() })
    [System.IO.File]::WriteAllLines($look, [string[]](@('bar=0', 'wall=0', 'start=0', 'lock=0', 'volume=0', 'toasts=0', 'mixer=0') + $keep))
}

Restore-Taskbar $folder
Restore-Icons $folder
[void](Restore-Wallpaper $folder)
if (Restore-LockScreen $folder) {
    # forget the last theme picture, so that switching the lock screen on again works
    foreach ($name in 'lock.txt', 'lock-before.png') {
        $file = Join-Path $folder $name
        if (Test-Path -LiteralPath $file) { Remove-Item -LiteralPath $file -Force -Confirm:$false }
    }
}
Write-Host 'Windows is back to normal.'
Write-Host 'Desktop icons still hidden? Right click the desktop, View, Show desktop icons.'
