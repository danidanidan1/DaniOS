# Removes DaniOS for the current user and gives the Windows taskbar, desktop icons and lock screen back.
#   .\uninstall.ps1                 removes everything, settings too (calendar notes are copied to Documents first)
#   .\uninstall.ps1 -KeepSettings   leaves your settings and notes for a later install
param([switch]$KeepSettings)
$ErrorActionPreference = 'Stop'

$dest = Join-Path $env:LOCALAPPDATA 'DaniOS'
$list = Join-Path $dest 'installed.txt'
$run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
$approved = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run'

if (-not (Test-Path -LiteralPath $list)) { Write-Host "Nothing to remove: $list was not found."; return }

. (Join-Path $PSScriptRoot 'back-to-normal\stop.ps1')
Stop-DaniOS $dest

# autostart: only if it points at this copy
$entry = (Get-ItemProperty -Path $run -Name 'DaniMixer' -ErrorAction SilentlyContinue).DaniMixer
if ($entry -and $entry.ToLower().Contains(($dest + '\').ToLower())) {
    Remove-ItemProperty -Path $run -Name 'DaniMixer'
    # the note Task Manager keeps when start-up is switched off there
    if (Get-ItemProperty -Path $approved -Name 'DaniMixer' -ErrorAction SilentlyContinue) { Remove-ItemProperty -Path $approved -Name 'DaniMixer' }
}

# these need DaniMixer.exe, so they come before any file is removed
Restore-Taskbar $dest
Restore-Icons $dest
$wallBack = Restore-Wallpaper $dest
$lockBack = Restore-LockScreen $dest

# what the installer copied, and what the programs wrote themselves
$settings = @('look.txt', 'apps.txt', 'start.txt', 'calendar.txt', 'view.txt')
$files = @(Get-Content -LiteralPath $list) + @('crash.log', 'wall.log', 'lock.txt', 'calendar.new')
$files += @(Get-ChildItem -LiteralPath $dest -File -Filter '*.new' | Where-Object { $_.Name -like 'look.*' } | ForEach-Object { $_.Name })
$files += @(Get-ChildItem -LiteralPath $dest -File -Filter 'lock-*.png' | Where-Object { $_.Name -ne 'lock-before.png' } | ForEach-Object { $_.Name })
# the note about the old wallpaper (and our picture, still in use otherwise) goes only after the old one is back
if ($wallBack) {
    $files += 'wallpaper-before.txt', 'mode-before.txt'
    $files += @(Get-ChildItem -LiteralPath $dest -File -Filter 'desktop-*.png' | ForEach-Object { $_.Name })
}
# the Start menu entry, if it is ours
$link = Join-Path ([Environment]::GetFolderPath('Programs')) 'DaniOS Settings.lnk'
if ((Test-Path -LiteralPath $link) -and (New-Object -ComObject WScript.Shell).CreateShortcut($link).TargetPath.StartsWith($dest + '\', [StringComparison]::OrdinalIgnoreCase)) {
    Remove-Item -LiteralPath $link -Force -Confirm:$false
}
# the saved lock screen picture goes only after it is back in place
if ($lockBack) { $files += 'lock-before.png' }

if ($KeepSettings) {
    $files = @($files | Where-Object { $settings -notcontains $_ })
} else {
    $files += $settings
    $notes = Join-Path $dest 'calendar.txt'
    if ((Test-Path -LiteralPath $notes) -and (Get-Item -LiteralPath $notes).Length -gt 0) {
        $copy = Join-Path ([Environment]::GetFolderPath('MyDocuments')) ('DaniOS-calendar-{0:yyyyMMdd-HHmmss}.txt' -f (Get-Date))
        try {
            Copy-Item -LiteralPath $notes -Destination $copy
            Write-Host "Your calendar notes were copied to $copy"
        } catch {
            Write-Warning "Could not copy your calendar notes, so they stay in $notes"
            $files = @($files | Where-Object { $_ -ne 'calendar.txt' })
        }
    }
}

$left = @()
foreach ($rel in ($files | Select-Object -Unique)) {
    if (-not $rel -or $rel.Contains('..') -or [System.IO.Path]::IsPathRooted($rel)) { continue }
    $file = Join-Path $dest $rel
    if (-not (Test-Path -LiteralPath $file -PathType Leaf)) { continue }
    try {
        Remove-Item -LiteralPath $file -Force -Confirm:$false
    } catch {
        # explorer keeps danibar.dll open until you sign out, but a file in use can still be moved away
        $moved = $false
        if ($rel -ieq 'danibar.dll') {
            try {
                Move-Item -LiteralPath $file -Destination (Join-Path $env:TEMP ('DaniOS-danibar-{0}.dll' -f [guid]::NewGuid().ToString('N')))
                $moved = $true
                Write-Host "danibar.dll is still loaded by explorer: moved to $env:TEMP, delete it after signing out."
            } catch { }
        }
        if (-not $moved) { $left += $rel }
    }
}
if ($left.Count -eq 0) { Remove-Item -LiteralPath $list -Force -Confirm:$false }
else { [System.IO.File]::WriteAllLines($list, [string[]]$left) }

# empty folders only
foreach ($folder in 'back-to-normal', 'browser-boost', '') {
    $path = if ($folder) { Join-Path $dest $folder } else { $dest }
    if ((Test-Path -LiteralPath $path) -and -not (Get-ChildItem -LiteralPath $path -Force)) { Remove-Item -LiteralPath $path -Confirm:$false }
}

if ($left.Count -gt 0) { Write-Warning "Still in use: $($left -join ', '). Sign out, then run uninstall.ps1 again." }
if (Test-Path -LiteralPath $dest) { Write-Host "Some files are still in $dest." }
if (Test-Path -LiteralPath (Join-Path $env:ProgramData 'DaniOS\runs')) { Write-Host 'Windows tweaks are separate: optimizer\DaniOS.ps1 -Undo all takes them back.' }
Write-Host 'Uninstalled. If you loaded the browser extension, remove it on the extensions page of your browser.'
