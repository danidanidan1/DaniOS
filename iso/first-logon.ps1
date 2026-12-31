# Runs once, at the first logon after installing from a DaniOS ISO (started by the answer file,
# in its own window, so the desktop is usable right away). It never restarts the PC and never
# retries by itself. To run the tweaks later: optimizer\DaniOS.ps1 in this folder.
param(
    [string]$Profile = 'Safe',
    [switch]$WhatIf
)
# only modules that need an administrator to change: a normal program can write in the user's own module folder
$env:PSModulePath = "$PSHOME\Modules;" + [Environment]::GetFolderPath('ProgramFiles') + '\WindowsPowerShell\Modules'
$ErrorActionPreference = 'Continue'
if (@('Safe', 'Gaming', 'Lean', 'Lite') -notcontains $Profile) { $Profile = 'Safe' }
$setup = $PSScriptRoot
$logDir = Join-Path $env:ProgramData 'DaniOS\logs'
$done = Join-Path $env:ProgramData 'DaniOS\first-logon.done'
$optimizer = Join-Path $setup 'optimizer\DaniOS.ps1'
$install = Join-Path $setup 'install.ps1'
$drivers = Join-Path $setup 'optimizer\drivers.ps1'
$hasDesktop = Test-Path -LiteralPath (Join-Path $setup 'dist\DaniMixer.exe')

if ($WhatIf) {
    Write-Host "Would run: $optimizer -Apply -Profile $Profile -Yes"
    Write-Host "Would install drivers: $drivers -Install"
    Write-Host "Would install the desktop: $hasDesktop"
    exit 0
}
if (Test-Path -LiteralPath $done) { exit 0 }

$identity = [Security.Principal.WindowsIdentity]::GetCurrent()
$isAdmin = (New-Object Security.Principal.WindowsPrincipal $identity).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)

try { New-Item -ItemType Directory -Force $logDir -ErrorAction Stop | Out-Null } catch { }
$log = Join-Path $logDir 'first-logon.log'
try { Add-Content -LiteralPath $log -Value '' -ErrorAction Stop } catch { $log = Join-Path $env:TEMP 'danios-first-logon.log' }

function Say([string]$Text) {
    Write-Host $Text
    Add-Content -LiteralPath $log -Value "$(Get-Date -Format 'HH:mm:ss') $Text" -ErrorAction SilentlyContinue
}

Say 'DaniOS is finishing the setup. You can already use the PC. Please do not restart for a few minutes.'
$problems = 0

Say "Step 1 of 3: applying the $Profile tweaks ..."
try {
    $arguments = "-NoProfile -ExecutionPolicy Bypass -File `"$optimizer`" -Apply -Profile $Profile -Yes"
    if ($isAdmin) {
        & powershell.exe -NoProfile -ExecutionPolicy Bypass -File $optimizer -Apply -Profile $Profile -Yes 2>&1 | ForEach-Object { Say "  $_" }
        $result = $LASTEXITCODE
    } else {
        Say '  Windows will ask for permission once.'
        $process = Start-Process powershell.exe -ArgumentList $arguments -Verb RunAs -Wait -PassThru
        $result = $process.ExitCode
    }
    if ($result -ne 0) { $problems++; Say "  Some tweaks did not apply (code $result)." }
} catch { $problems++; Say "  Tweaks skipped: $($_.Exception.Message)" }

if ($hasDesktop) {
    Say 'Step 2 of 3: installing the DaniOS desktop ...'
    try {
        for ($i = 0; $i -lt 60 -and -not (Get-Process explorer -ErrorAction SilentlyContinue); $i++) { Start-Sleep -Seconds 2 }
        if ($isAdmin) {
            # the desktop must run as a normal program, not as administrator
            $task = 'DaniOS desktop setup'
            $action = New-ScheduledTaskAction -Execute 'powershell.exe' -Argument "-NoProfile -WindowStyle Hidden -ExecutionPolicy Bypass -File `"$install`" -Autostart" -ErrorAction Stop
            $principal = New-ScheduledTaskPrincipal -UserId $identity.Name -LogonType Interactive -RunLevel Limited -ErrorAction Stop
            $settings = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries
            Register-ScheduledTask -TaskName $task -Action $action -Principal $principal -Settings $settings -Force -ErrorAction Stop | Out-Null
            try {
                Start-ScheduledTask -TaskName $task -ErrorAction Stop
                $result = 267011    # "has not run yet"
                for ($i = 0; $i -lt 90; $i++) {
                    Start-Sleep -Seconds 2
                    $result = (Get-ScheduledTaskInfo -TaskName $task).LastTaskResult
                    if ($result -ne 267011 -and $result -ne 267009) { break }   # 267009 = still running
                }
            } finally { Unregister-ScheduledTask -TaskName $task -Confirm:$false }
        } else {
            & powershell.exe -NoProfile -ExecutionPolicy Bypass -File $install -Autostart 2>&1 | ForEach-Object { Say "  $_" }
            $result = $LASTEXITCODE
        }
        if ($result -ne 0) { $problems++; Say "  The desktop installer returned $result. You can run it later: $install" }
    } catch { $problems++; Say "  Desktop not installed: $($_.Exception.Message)" }
} else {
    Say 'Step 2 of 3: no desktop files on this ISO, skipped.'
}

Say 'Step 3 of 3: looking for drivers with Windows Update ...'
try {
    if ($isAdmin) {
        & powershell.exe -NoProfile -ExecutionPolicy Bypass -File $drivers -Install 2>&1 | ForEach-Object { Say "  $_" }
        if ($LASTEXITCODE -ne 0) { Say '  Some drivers are still missing. Windows Update keeps looking by itself.' }
    } else { Say '  Skipped: not an administrator. Windows Update looks for drivers by itself.' }
} catch { Say "  Drivers skipped: $($_.Exception.Message)" }

# Windows runs the answer file command only once; this marker also stops a second run by hand.
Set-Content -LiteralPath $done -Value (Get-Date -Format 's') -ErrorAction SilentlyContinue

if ($problems) { Say "Finished with $problems problem(s). Windows works normally. Log: $log"; Start-Sleep -Seconds 60 }
else { Say "Finished. Some changes need a restart; restart when it suits you. Log: $log"; Start-Sleep -Seconds 20 }
