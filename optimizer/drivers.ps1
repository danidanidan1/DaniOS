# Finds and installs the drivers that Windows Update has for this PC. Nothing else is downloaded:
# every driver comes from Microsoft's own update service and is signed.
#   drivers.ps1              shows devices without a driver, the drivers on offer and the graphics card
#   drivers.ps1 -Install     installs the offered drivers (administrator)
# Exit code: 0 ok, 1 something failed, 3 not an administrator
param([switch]$Install)
# only modules that need an administrator to change: a normal program can write in the user's own module folder
$env:PSModulePath = "$PSHOME\Modules;" + [Environment]::GetFolderPath('ProgramFiles') + '\WindowsPowerShell\Modules'
Set-StrictMode -Version 2
$ErrorActionPreference = 'Stop'

function Test-Admin {
    $p = New-Object Security.Principal.WindowsPrincipal ([Security.Principal.WindowsIdentity]::GetCurrent())
    return $p.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
}

if ($Install -and -not (Test-Admin)) { Write-Host 'Administrator rights are needed to install drivers.'; exit 3 }

# 22 = switched off by the user, 45 = not connected right now
$bad = @(Get-CimInstance Win32_PnPEntity | Where-Object { $_.ConfigManagerErrorCode -and @(22, 45) -notcontains $_.ConfigManagerErrorCode })
if ($bad.Count) {
    Write-Host "Devices with a problem: $($bad.Count)"
    foreach ($d in $bad) { Write-Host "  $($d.Name) (code $($d.ConfigManagerErrorCode)) $($d.DeviceID)" }
} else { Write-Host 'Every connected device has a working driver.' }

$failed = 0
try {
    $session = New-Object -ComObject Microsoft.Update.Session
    $session.ClientApplicationID = 'DaniOS drivers'
    Write-Host 'Asking Windows Update for drivers ...'
    $found = $session.CreateUpdateSearcher().Search("IsInstalled=0 and IsHidden=0 and Type='Driver'").Updates
    $list = New-Object -ComObject Microsoft.Update.UpdateColl
    for ($i = 0; $i -lt $found.Count; $i++) {
        $u = $found.Item($i)
        $size = [math]::Round($u.MaxDownloadSize / 1MB)
        $note = ''
        if ($u.EulaAccepted) { [void]$list.Add($u) }
        else { $note = ' (skipped: it has a licence to accept, use Windows Update)' }
        Write-Host "  $($u.Title), $(if ($size) { "up to $size MB" } else { "under 1 MB" })$note"
    }
    if ($found.Count -eq 0) { Write-Host 'Windows Update has no new drivers for this PC.' }

    if ($Install -and $list.Count) {
        Write-Host "Downloading $($list.Count) driver(s) ..."
        $get = $session.CreateUpdateDownloader()
        $get.Updates = $list
        [void]$get.Download()
        $ready = New-Object -ComObject Microsoft.Update.UpdateColl
        for ($i = 0; $i -lt $list.Count; $i++) {
            if ($list.Item($i).IsDownloaded) { [void]$ready.Add($list.Item($i)) } else { $failed++; Write-Host "  not downloaded: $($list.Item($i).Title)" }
        }
        if ($ready.Count) {
            Write-Host 'Installing (the screen may flicker) ...'
            $put = $session.CreateUpdateInstaller()
            $put.Updates = $ready
            # nearly every driver says it "can ask questions"; quiet means it fails instead of waiting for an answer
            $put.ForceQuiet = $true
            $result = $put.Install()
            for ($i = 0; $i -lt $ready.Count; $i++) {
                $code = $result.GetUpdateResult($i).ResultCode     # 2 = done, 3 = done with remarks
                if ($code -eq 2 -or $code -eq 3) { Write-Host "  installed: $($ready.Item($i).Title)" }
                else { $failed++; Write-Host "  FAILED (code $code): $($ready.Item($i).Title)" }
            }
            if ($result.RebootRequired) { Write-Host 'Restart the PC to finish.' }
        }
    } elseif ($list.Count) { Write-Host 'Run again with -Install as administrator to install them.' }
} catch {
    $failed++
    Write-Host "Windows Update could not be asked: $($_.Exception.Message)"
    Write-Host 'Check the internet connection and try again later. Windows also looks for drivers by itself.'
}

# For games the newest graphics driver comes from the maker. We only say where; we do not download it.
$pages = @{ 'VEN_10DE' = 'NVIDIA: https://www.nvidia.com/drivers'; 'VEN_1002' = 'AMD: https://www.amd.com/support'; 'VEN_8086' = 'Intel: https://www.intel.com/content/www/us/en/support/detect.html' }
foreach ($card in @(Get-CimInstance Win32_VideoController)) {
    foreach ($id in $pages.Keys) {
        if ([string]$card.PNPDeviceID -match $id) { Write-Host "Graphics card: $($card.Name), driver $($card.DriverVersion). Newest game driver from $($pages[$id])" }
    }
}
if ($failed) { exit 1 }
exit 0
