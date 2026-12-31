# Turns YOUR OWN official Microsoft Windows 11 ISO into a DaniOS install ISO.
# DaniOS never downloads or ships Windows. You still need your own licence.
#
#   .\build-iso.ps1 -Iso C:\Win11.iso -Out C:\DaniOS.iso                     # lists the editions
#   .\build-iso.ps1 -Iso C:\Win11.iso -Out C:\DaniOS.iso -Edition Pro
#   options: -Profile Safe|Gaming|Lean|Lite  -WorkDir <folder on NTFS>  -LocalAccount  -WhatIf
#
# Exit codes: 0 ok, 1 failed, 2 bad arguments, 3 not administrator.
param(
    [string]$Iso,
    [string]$Edition,
    [string]$Out,
    [string]$Profile = 'Safe',
    [string]$WorkDir,
    [switch]$LocalAccount,
    [switch]$WhatIf
)
# only modules that need an administrator to change: a normal program can write in the user's own module folder
$env:PSModulePath = "$PSHOME\Modules;" + [Environment]::GetFolderPath('ProgramFiles') + '\WindowsPowerShell\Modules'
$ErrorActionPreference = 'Stop'
Set-StrictMode -Off
$repo = Split-Path $PSScriptRoot -Parent
. (Join-Path $PSScriptRoot 'lib.ps1')

function Stop-Bad([string]$Message, [int]$Code = 2) {
    Write-Host "ERROR: $Message" -ForegroundColor Red
    exit $Code
}

# ---- arguments
if (-not $Iso -or -not $Out) { Stop-Bad 'Use: build-iso.ps1 -Iso <your Windows 11 ISO> -Out <new ISO> -Edition <name or index> [-Profile Safe|Gaming|Lean|Lite]' }
$known = @('Safe', 'Gaming', 'Lean', 'Lite') | Where-Object { $_ -eq $Profile }
if (-not $known) { Stop-Bad "Unknown profile '$Profile'. Use Safe, Gaming, Lean or Lite." }
$Profile = $known
$Iso = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Iso)
$Out = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Out)
if (-not (Test-Path -LiteralPath $Iso -PathType Leaf)) { Stop-Bad "ISO not found: $Iso" }
if ([IO.Path]::GetExtension($Iso) -ne '.iso') { Stop-Bad '-Iso must be an .iso file.' }
if ([IO.Path]::GetExtension($Out) -ne '.iso') { Stop-Bad '-Out must end in .iso' }
if ($Iso -eq $Out) { Stop-Bad '-Out must be a different file than -Iso.' }
if (Test-Path -LiteralPath $Out) { Stop-Bad "-Out already exists, I do not overwrite files: $Out" }
$outDir = Split-Path $Out -Parent
if (-not (Test-Path -LiteralPath $outDir -PathType Container)) { Stop-Bad "Folder of -Out does not exist: $outDir" }
if (-not $WorkDir) { $WorkDir = $outDir }
$WorkDir = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($WorkDir)
if ($WorkDir.StartsWith('\\') -or $outDir.StartsWith('\\')) { Stop-Bad 'Use local drives, not network folders.' }
$workDrive = New-Object IO.DriveInfo ([IO.Path]::GetPathRoot($WorkDir))
$outDrive = New-Object IO.DriveInfo ([IO.Path]::GetPathRoot($Out))
if ($workDrive.DriveFormat -ne 'NTFS') { Stop-Bad "-WorkDir must be on an NTFS drive ($($workDrive.Name) is $($workDrive.DriveFormat))." }

# ---- administrator and free space
$identity = [Security.Principal.WindowsIdentity]::GetCurrent()
$isAdmin = (New-Object Security.Principal.WindowsPrincipal $identity).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
if (-not $isAdmin -and -not $WhatIf) { Stop-Bad 'Start PowerShell as administrator (needed to change the Windows image).' 3 }

$isoSize = (Get-Item -LiteralPath $Iso).Length
$needWork = [long](3 * $isoSize + 8GB)
$needOut = [long](1.1 * $isoSize + 1GB)
if ($workDrive.Name -eq $outDrive.Name) { $needWork += $needOut }
$short = @()
if ($workDrive.AvailableFreeSpace -lt $needWork) { $short += "$($workDrive.Name) needs about $([math]::Ceiling($needWork / 1GB)) GB free" }
if ($workDrive.Name -ne $outDrive.Name -and $outDrive.AvailableFreeSpace -lt $needOut) { $short += "$($outDrive.Name) needs about $([math]::Ceiling($needOut / 1GB)) GB free" }
if ($short -and -not $WhatIf) { Stop-Bad ('Not enough free space: ' + ($short -join '; ')) 1 }

Write-Host 'DaniOS never downloads or ships Windows: everything comes from your own ISO.'
Write-Host "Reading $Iso ..."
Write-Host "SHA-256: $((Get-FileHash -LiteralPath $Iso -Algorithm SHA256).Hash)"
Write-Host 'Compare it with the value on the Microsoft download page, if one is shown there.'

$apps = Get-AppRemovalList (Join-Path $repo 'optimizer\tweaks') $Profile
$features = @(Get-FeatureOffList (Join-Path $repo 'optimizer\tweaks') $Profile)
$files = @(Get-SetupFileList $repo)
$hasDesktop = [bool]($files | Where-Object { $_.Target -eq 'dist\DaniMixer.exe' })
$hasOptimizer = Test-Path -LiteralPath (Join-Path $repo 'optimizer\DaniOS.ps1')

if ($WhatIf) {
    Write-Host ''
    Write-Host 'DRY RUN. Nothing is mounted, copied or written.'
    if (-not $isAdmin) { Write-Host 'A real run needs an administrator PowerShell.' }
    foreach ($line in $short) { Write-Host "Not enough space: $line" }
    if (-not $hasOptimizer) { Write-Host 'PROBLEM: optimizer\DaniOS.ps1 is missing; a real run would stop.' }
    Write-Host "Edition: $(if ($Edition) { $Edition } else { '(none given: a real run lists the choices and stops)' })"
    Write-Host "Profile: $Profile.  Local account screen: $(if ($LocalAccount) { 'yes (-LocalAccount)' } else { 'normal Windows behaviour' })"
    Write-Host "Apps removed from the image ($($apps.Source)):"
    $apps.Names | ForEach-Object { Write-Host "  $_" }
    if ($apps.Skipped) { Write-Host "Protected, kept: $($apps.Skipped -join ', ')" }
    if ($features.Count) { Write-Host "Windows features switched off: $($features -join ', ')" }
    Write-Host 'Files added to \ProgramData\DaniOS\setup:'
    $files | ForEach-Object { Write-Host "  $($_.Target)" }
    if (-not $hasDesktop) { Write-Host 'No dist\ folder: the desktop will not be installed (run build.ps1 first).' }
    Write-Host "Answer file in the image: \$AnswerFile.  New ISO: $Out"
    exit 0
}

if (-not $hasOptimizer) { Stop-Bad 'optimizer\DaniOS.ps1 is missing. Use a complete copy of DaniOS.' 1 }
Import-Module Dism

$work = Join-Path $WorkDir ('danios-iso-' + [guid]::NewGuid().ToString('N'))
$media = Join-Path $work 'media'
$mount = Join-Path $work 'mount'
$partial = "$Out.partial.iso"
$isoMounted = $false
$imageMounted = $false
$code = 1

try {
    if ((Get-DiskImage -ImagePath $Iso).Attached) { throw 'This ISO is already mounted. Eject it first, then run again.' }
    $isoMounted = $true
    Mount-DiskImage -ImagePath $Iso -Access ReadOnly | Out-Null
    $letter = $null
    for ($i = 0; $i -lt 20 -and -not $letter; $i++) {
        $letter = (Get-DiskImage -ImagePath $Iso | Get-Volume).DriveLetter
        if (-not $letter) { Start-Sleep -Milliseconds 500 }
    }
    if (-not $letter) { throw 'The mounted ISO got no drive letter.' }
    $root = "${letter}:\"

    $problems = @(Test-MediaLayout $root)
    if (-not $problems) {
        $signature = Get-AuthenticodeSignature -LiteralPath (Join-Path $root 'setup.exe')
        if ($signature.Status -ne 'Valid' -or $signature.SignerCertificate.Subject -notmatch 'O=Microsoft Corporation') {
            $problems += 'setup.exe has no valid Microsoft signature'
        }
    }
    if ($problems) { throw ('This is not an unmodified Windows 11 ISO: ' + ($problems -join '; ')) }

    $source = Join-Path $root 'sources\install.wim'
    if (-not (Test-Path -LiteralPath $source)) { $source = Join-Path $root 'sources\install.esd' }
    $images = @(Get-WindowsImage -ImagePath $source)
    $chosen = Resolve-Edition $images $Edition
    if (-not $chosen) {
        if ($Edition) { Write-Host "Edition '$Edition' is not in this ISO." } else { Write-Host 'Say which edition with -Edition (the one your licence is for).' }
        $images | ForEach-Object { Write-Host ('  {0}  {1}' -f $_.ImageIndex, $_.ImageName) }
        $code = 2
        throw 'No edition chosen.'
    }
    $info = Get-WindowsImage -ImagePath $source -Index $chosen.ImageIndex
    $problems = @(Test-ImageInfo $info)
    if ($problems) { throw ('Unsupported image: ' + ($problems -join '; ')) }
    Write-Host "Edition: $($info.ImageName), build $($info.Version)"
    Write-Host 'The checks above are not proof that the ISO is original; get it from microsoft.com.'

    # administrators only, so that no other program can change the files while the ISO is made
    New-SecureDir $work -AdminsOnly
    New-Item -ItemType Directory $media, $mount | Out-Null
    Write-Host 'Copying the ISO files ...'
    & robocopy.exe $root $media /E /XF install.wim install.esd /R:1 /W:1 /NFL /NDL /NJH /NJS /NP | Out-Null
    if ($LASTEXITCODE -ge 8) { throw "Copy failed (robocopy code $LASTEXITCODE)." }
    Get-ChildItem -LiteralPath $media -Recurse -File -Force | Where-Object { $_.IsReadOnly } | ForEach-Object { $_.IsReadOnly = $false }

    $wim = Join-Path $media 'sources\install.wim'
    Write-Host 'Exporting the chosen edition (takes a while) ...'
    Export-WindowsImage -SourceImagePath $source -SourceIndex $chosen.ImageIndex -DestinationImagePath $wim -CompressionType Max -CheckIntegrity | Out-Null
    Dismount-DiskImage -ImagePath $Iso | Out-Null
    $isoMounted = $false

    Write-Host 'Mounting the Windows image ...'
    $imageMounted = $true
    Mount-WindowsImage -ImagePath $wim -Index 1 -Path $mount | Out-Null

    Write-Host "Removing apps ($($apps.Source)). Undo cannot bring these back; get them again from the Microsoft Store."
    $provisioned = @(Get-AppxProvisionedPackage -Path $mount)
    foreach ($name in $apps.Names) {
        foreach ($package in @($provisioned | Where-Object { $_.DisplayName -like $name })) {
            if (Test-ProtectedApp $package.DisplayName) { continue }
            try {
                Remove-AppxProvisionedPackage -Path $mount -PackageName $package.PackageName | Out-Null
                Write-Host "  removed $($package.DisplayName)  (Store search: https://apps.microsoft.com/search?query=$($package.DisplayName))"
            } catch { Write-Warning "Could not remove $($package.DisplayName): $($_.Exception.Message)" }
        }
    }

    foreach ($name in $features) {
        # still in the image: Settings, Optional features switches it on again
        try {
            $feature = Get-WindowsOptionalFeature -Path $mount -FeatureName $name
            if ($feature -and $feature.State -eq 'Enabled') {
                Disable-WindowsOptionalFeature -Path $mount -FeatureName $name | Out-Null
                Write-Host "  switched off $name"
            }
        } catch { Write-Warning "Could not switch off ${name}: $($_.Exception.Message)" }
    }

    Write-Host 'Adding DaniOS ...'
    $danios = Join-Path $mount 'ProgramData\DaniOS'
    New-Item -ItemType Directory -Force (Join-Path $danios 'setup') | Out-Null
    # only administrators may change what will later run with administrator rights
    & icacls.exe $danios /inheritance:r /grant '*S-1-5-18:(OI)(CI)F' '*S-1-5-32-544:(OI)(CI)F' '*S-1-5-32-545:(OI)(CI)RX' | Out-Null
    if ($LASTEXITCODE -ne 0) { throw 'Could not set the permissions of the DaniOS folder.' }
    foreach ($file in $files) {
        $to = Join-Path (Join-Path $danios 'setup') $file.Target
        New-Item -ItemType Directory -Force (Split-Path $to -Parent) | Out-Null
        Copy-Item -LiteralPath $file.Source -Destination $to -Force
    }

    # the optimizer only trusts this folder if Administrators (or SYSTEM) own it
    & icacls.exe $danios /setowner '*S-1-5-32-544' /T /Q | Out-Null
    if ($LASTEXITCODE -ne 0) { throw 'Could not set the owner of the DaniOS folder.' }

    # Inside the image, not as autounattend.xml on the ISO: setup ignores a file there that has nothing
    # for its first part (windowsPE), and we do not want to answer anything in that part.
    $template = [IO.File]::ReadAllText((Join-Path $PSScriptRoot 'unattend.template.xml'))
    $answer = Get-Answerfile $template $Profile $LocalAccount.IsPresent
    $answerPath = Join-Path $mount $AnswerFile
    New-Item -ItemType Directory -Force (Split-Path $answerPath -Parent) | Out-Null
    [IO.File]::WriteAllText($answerPath, $answer, (New-Object Text.UTF8Encoding $false))

    Write-Host 'Saving the image ...'
    Dismount-WindowsImage -Path $mount -Save | Out-Null
    $imageMounted = $false

    New-IsoFile $media $partial 'DANIOS'
    Move-Item -LiteralPath $partial -Destination $Out
    Write-Host ''
    Write-Host "Done: $Out" -ForegroundColor Green
    Write-Host 'For your own use: do not share this ISO, it contains Windows.'
    $code = 0
} catch {
    Write-Host "ERROR: $($_.Exception.Message)" -ForegroundColor Red
} finally {
    # runs after errors and Ctrl+C too
    $stuck = $false
    if ($imageMounted) {
        Write-Host 'Cleaning up the mounted image ...'
        try { Dismount-WindowsImage -Path $mount -Discard | Out-Null }
        catch {
            try { $stuck = [bool](@(Get-WindowsImage -Mounted) | Where-Object { $_.Path -eq $mount }) } catch { $stuck = $true }
        }
    }
    if ($isoMounted) { try { Dismount-DiskImage -ImagePath $Iso | Out-Null } catch { Write-Warning "Eject the ISO by hand: $Iso" } }
    if (Test-Path -LiteralPath $partial) { Remove-Item -LiteralPath $partial -Force -ErrorAction SilentlyContinue }
    if ($stuck) {
        # never delete a folder that still has an image mounted in it
        Write-Host "The image is still mounted in $mount. In an administrator PowerShell (after a restart if needed):" -ForegroundColor Yellow
        Write-Host "  Dismount-WindowsImage -Path `"$mount`" -Discard"
        Write-Host '  Clear-WindowsCorruptMountPoint'
        Write-Host "Then delete the folder $work"
    } elseif (Test-Path -LiteralPath $work) {
        try { Remove-Item -LiteralPath $work -Recurse -Force }
        catch { Write-Warning "Could not delete the work folder, delete it by hand: $work" }
    }
}
exit $code
