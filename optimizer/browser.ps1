# Installs another browser and then, if Windows allows it, removes Microsoft Edge the official way.
#   browser.ps1                                  shows the browsers and whether Edge can be removed
#   browser.ps1 -Install Chrome|Brave|Firefox    installs it with winget (administrator)
#   browser.ps1 -Install Chrome -RemoveEdge      ... and then uninstalls Edge (administrator)
# Edge is only removed when Windows marks it as removable (for example in the European Union) and
# another browser is really there. Nothing is forced. WebView2 always stays: other apps need it.
# Exit code: 0 ok, 1 something failed, 2 bad arguments, 3 not an administrator, 4 Windows does not allow removing Edge,
# 5 Edge has to be removed by hand in Settings (the page is opened)
param([string]$Install = '', [switch]$RemoveEdge)
# only modules that need an administrator to change: a normal program can write in the user's own module folder
$env:PSModulePath = "$PSHOME\Modules;" + [Environment]::GetFolderPath('ProgramFiles') + '\WindowsPowerShell\Modules'
Set-StrictMode -Version 2
$ErrorActionPreference = 'Stop'

# asked from Windows itself; the variables of the same name could have been changed
$programs = [Environment]::GetFolderPath('ProgramFiles')
$programs86 = [Environment]::GetFolderPath('ProgramFilesX86')

$ids = @{ Chrome = 'Google.Chrome'; Brave = 'Brave.Brave'; Firefox = 'Mozilla.Firefox' }
$exes = @{
    Chrome  = 'Google\Chrome\Application\chrome.exe'
    Brave   = 'BraveSoftware\Brave-Browser\Application\brave.exe'
    Firefox = 'Mozilla Firefox\firefox.exe'
}
if ($Install -and -not $ids.ContainsKey($Install)) { Write-Host 'Use -Install Chrome, Brave or Firefox.'; exit 2 }

function Test-Admin {
    $p = New-Object Security.Principal.WindowsPrincipal ([Security.Principal.WindowsIdentity]::GetCurrent())
    return $p.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
}

function Get-Browsers {
    foreach ($name in 'Chrome', 'Brave', 'Firefox') {
        foreach ($root in $programs, $programs86, [Environment]::GetFolderPath('LocalApplicationData')) {
            if ($root -and (Test-Path -LiteralPath (Join-Path $root $exes[$name]))) { $name; break }
        }
    }
}

# winget by its full path inside Microsoft's own package. Never through PATH: this script runs as
# administrator, and a normal program could have put its own winget.exe there.
function Get-Winget {
    $apps = Join-Path $programs 'WindowsApps\'
    foreach ($p in @(Get-AppxPackage -Name Microsoft.DesktopAppInstaller | Sort-Object { [version]$_.Version } -Descending)) {
        if ($p.PublisherId -ne '8wekyb3d8bbwe' -or [string]$p.SignatureKind -notmatch '^(Store|System)$') { continue }
        $exe = Join-Path $p.InstallLocation 'winget.exe'
        if ($exe.StartsWith($apps, [StringComparison]::OrdinalIgnoreCase) -and (Test-Path -LiteralPath $exe)) { return $exe }
    }
    return $null
}

function Get-Edge {
    $key = 'HKLM:\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\Microsoft Edge'
    if (-not (Test-Path -LiteralPath $key)) { return $null }
    $p = Get-ItemProperty -LiteralPath $key
    $blocked = $p.PSObject.Properties['NoRemove'] -and $p.NoRemove -eq 1
    return [pscustomobject]@{ Version = [string]$p.DisplayVersion; Removable = -not $blocked }
}

if (($Install -or $RemoveEdge) -and -not (Test-Admin)) { Write-Host 'Administrator rights are needed.'; exit 3 }

if ($Install) {
    if (@(Get-Browsers) -contains $Install) { Write-Host "$Install is already installed." }
    else {
        $winget = Get-Winget
        if (-not $winget) { Write-Host 'winget (App Installer) is missing. Open the Microsoft Store once, update it and try again.'; exit 1 }
        Write-Host "Installing $Install from its maker with winget ..."
        & $winget install --id $ids[$Install] --exact --source winget --silent --accept-source-agreements --accept-package-agreements | Out-Null
        if (@(Get-Browsers) -notcontains $Install) { Write-Host "$Install was not installed (winget code $LASTEXITCODE). Edge stays."; exit 1 }
        Write-Host "$Install is installed. Windows asks you which browser to use as default."
    }
}

$others = @(Get-Browsers)
$edge = Get-Edge
Write-Host "Other browsers: $(if ($others.Count) { $others -join ', ' } else { 'none' })"
if ($null -eq $edge) { Write-Host 'Microsoft Edge is not installed.'; exit 0 }
Write-Host "Microsoft Edge $($edge.Version): $(if ($edge.Removable) { 'can be removed' } else { 'Windows does not allow removing it in this region' })"
if (-not $RemoveEdge) { exit 0 }

if (-not $others.Count) { Write-Host 'Edge stays: install another browser first.'; exit 1 }
if (-not $edge.Removable) { Write-Host 'Edge stays. The tweak edge-background keeps it from running by itself.'; exit 4 }
# the maker's own uninstaller, found under Program Files and not taken from a text in the registry
$setup = Join-Path $programs86 "Microsoft\Edge\Application\$($edge.Version)\Installer\setup.exe"
if ($edge.Version -notmatch '^[0-9.]+$' -or -not (Test-Path -LiteralPath $setup)) { Write-Host 'The Edge uninstaller was not found. Use Settings, Apps.'; exit 1 }
$sign = Get-AuthenticodeSignature -LiteralPath $setup
if ($sign.Status -ne 'Valid' -or $sign.SignerCertificate.Subject -notmatch 'O=Microsoft Corporation') { Write-Host 'The Edge uninstaller is not signed by Microsoft, stopping.'; exit 1 }
Write-Host 'Removing Microsoft Edge ...'
$p = Start-Process -FilePath $setup -ArgumentList '--uninstall --msedge --channel=stable --system-level --verbose-logging' -PassThru
if (-not $p.WaitForExit(300000)) { Write-Host 'The uninstaller is still open; finish it on the screen.'; exit 1 }
if ($null -ne (Get-Edge)) {
    # its uninstaller often only listens to Settings. We do not trick it: the last click is yours.
    Write-Host "The Edge uninstaller did not go on (code $($p.ExitCode)). Settings opens now: Installed apps, Microsoft Edge, the three dots, Uninstall."
    Start-Process -FilePath (Join-Path ([Environment]::GetFolderPath('Windows')) 'explorer.exe') -ArgumentList 'ms-settings:appsfeatures'
    exit 5
}
Write-Host 'Microsoft Edge was removed. You can get it back from https://www.microsoft.com/edge'
exit 0
