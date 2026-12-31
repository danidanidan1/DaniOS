# Checks that are possible without DISM, without mounting and without administrator rights.
# Writes only inside a new folder under %TEMP% (or -Scratch), removed at the end.
param([string]$Scratch = $env:TEMP)
$ErrorActionPreference = 'Stop'
$iso = Split-Path $PSScriptRoot -Parent
$repo = Split-Path $iso -Parent
. (Join-Path $iso 'lib.ps1')
$script:fails = 0
$script:total = 0
function Check([string]$Name, $Condition) {
    $script:total++
    if ($Condition) { Write-Host "ok   $Name" } else { $script:fails++; Write-Host "FAIL $Name" -ForegroundColor Red }
}
$tmp = Join-Path $Scratch ('danios-iso-test-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Force $tmp | Out-Null
try {
    # ---- scripts
    $scripts = @(Get-ChildItem -LiteralPath $iso -Recurse -Filter '*.ps1')
    foreach ($s in $scripts) {
        $errors = $null
        [void][System.Management.Automation.Language.Parser]::ParseFile($s.FullName, [ref]$null, [ref]$errors)
        Check "parses: $($s.Name)" (-not $errors)
        Check "ASCII only: $($s.Name)" (-not ([IO.File]::ReadAllBytes($s.FullName) | Where-Object { $_ -gt 127 }))
    }

    # ---- arguments (child processes, -WhatIf only)
    $fake = Join-Path $tmp 'fake.iso'
    [IO.File]::WriteAllText($fake, 'not an iso')
    $new = Join-Path $tmp 'out.iso'
    function Run([string[]]$Arguments) {
        $script:output = & powershell.exe -NoProfile -ExecutionPolicy Bypass -File (Join-Path $iso 'build-iso.ps1') @Arguments 2>&1 | Out-String
        return $LASTEXITCODE
    }
    Check 'no arguments: exit 2' ((Run @()) -eq 2)
    Check 'missing ISO: exit 2' ((Run @('-Iso', "$tmp\no.iso", '-Out', $new, '-WhatIf')) -eq 2)
    Check 'wrong profile: exit 2' ((Run @('-Iso', $fake, '-Out', $new, '-Profile', 'Turbo', '-WhatIf')) -eq 2)
    Check 'Out not .iso: exit 2' ((Run @('-Iso', $fake, '-Out', "$tmp\a.img", '-WhatIf')) -eq 2)
    Check 'Out equals Iso: exit 2' ((Run @('-Iso', $fake, '-Out', $fake, '-WhatIf')) -eq 2)
    Check 'dry run: exit 0' ((Run @('-Iso', $fake, '-Out', $new, '-Edition', 'Pro', '-Profile', 'lean', '-WhatIf')) -eq 0)
    Check 'dry run says so' ($script:output -match 'DRY RUN')
    Check 'dry run wrote nothing' (@(Get-ChildItem -LiteralPath $tmp).Count -eq 1)

    # ---- answer file
    $template = [IO.File]::ReadAllText((Join-Path $iso 'unattend.template.xml'))
    foreach ($local in $false, $true) {
        $text = Get-Answerfile $template 'Gaming' $local
        $xml = [xml]$text
        $label = "answer file (local account $local)"
        Check "$label is well-formed, root unattend" ($xml.DocumentElement.LocalName -eq 'unattend' -and $xml.DocumentElement.NamespaceURI -eq 'urn:schemas-microsoft-com:unattend')
        $passes = @($xml.unattend.settings | ForEach-Object { $_.pass })
        Check "$label only uses oobeSystem" ($passes.Count -eq 1 -and $passes[0] -ceq 'oobeSystem')
        $components = @($xml.unattend.settings.component)
        Check "$label component is Shell-Setup amd64" ($components.Count -eq 1 -and $components[0].name -ceq 'Microsoft-Windows-Shell-Setup' -and $components[0].processorArchitecture -ceq 'amd64')
        $allowed = 'unattend', 'settings', 'component', 'OOBE', 'ProtectYourPC', 'HideOEMRegistrationScreen', 'HideOnlineAccountScreens', 'FirstLogonCommands', 'SynchronousCommand', 'Order', 'Description', 'CommandLine'
        $unknown = @($xml.SelectNodes('//*') | Where-Object { $allowed -cnotcontains $_.LocalName })
        Check "$label has no unexpected element" ($unknown.Count -eq 0)
        $body = $xml.DocumentElement.InnerXml -replace '<!--[\s\S]*?-->', ''
        Check "$label no disk, password, key or bypass" ($body -notmatch '(?i)DiskConfiguration|WillWipeDisk|ImageInstall|Password|ProductKey|UserAccounts|AutoLogon|BypassTPM|BypassSecureBoot|BypassCPU|BypassRAM|LabConfig|BypassNRO|SkipRearm|slmgr')
        Check "$label profile filled in" ($text -match '-Profile Gaming' -and $text -notmatch '\{\{')
        Check "$label local account switch" (($body -match 'HideOnlineAccountScreens') -eq $local)
    }

    # ---- editions, from sample Get-WindowsImage data
    $images = @(
        [pscustomobject]@{ ImageIndex = 1; ImageName = 'Windows 11 Home' }
        [pscustomobject]@{ ImageIndex = 4; ImageName = 'Windows 11 Education' }
        [pscustomobject]@{ ImageIndex = 6; ImageName = 'Windows 11 Pro' }
        [pscustomobject]@{ ImageIndex = 7; ImageName = 'Windows 11 Pro N' }
    )
    Check 'edition by index' ((Resolve-Edition $images '6').ImageName -eq 'Windows 11 Pro')
    Check 'edition by full name' ((Resolve-Edition $images 'windows 11 home').ImageIndex -eq 1)
    Check 'edition by short name' ((Resolve-Edition $images 'Pro').ImageIndex -eq 6)
    Check 'unknown edition: none' ($null -eq (Resolve-Edition $images 'Ultimate'))
    Check 'unknown index: none' ($null -eq (Resolve-Edition $images '2'))
    Check 'missing edition: none' ($null -eq (Resolve-Edition $images ''))
    $good = [pscustomobject]@{ Version = '10.0.26100.1'; Architecture = 9; InstallationType = 'Client' }
    Check 'Windows 11 accepted' (@(Test-ImageInfo $good).Count -eq 0)
    Check 'Windows 10 refused' (@(Test-ImageInfo ([pscustomobject]@{ Version = '10.0.19045.1'; Architecture = 9; InstallationType = 'Client' })).Count -eq 1)
    Check 'ARM refused' (@(Test-ImageInfo ([pscustomobject]@{ Version = '10.0.26100.1'; Architecture = 12; InstallationType = 'Client' })).Count -eq 1)
    Check 'server refused' (@(Test-ImageInfo ([pscustomobject]@{ Version = '10.0.26100.1'; Architecture = 9; InstallationType = 'Server' })).Count -eq 1)

    # ---- media layout
    $mediaDir = Join-Path $tmp 'media dir'
    foreach ($f in 'setup.exe', 'bootmgr', 'boot\etfsboot.com', 'efi\boot\bootx64.efi', 'efi\microsoft\boot\efisys.bin', 'sources\boot.wim', 'sources\install.wim') {
        $p = Join-Path $mediaDir $f
        New-Item -ItemType Directory -Force (Split-Path $p -Parent) | Out-Null
        [IO.File]::WriteAllBytes($p, (New-Object byte[] 4096))
    }
    Check 'clean media layout accepted' (@(Test-MediaLayout $mediaDir).Count -eq 0)
    [IO.File]::WriteAllText((Join-Path $mediaDir 'autounattend.xml'), '<x/>')
    Check 'changed media refused' (@(Test-MediaLayout $mediaDir).Count -eq 1)

    # ---- app list
    $none = Get-AppRemovalList (Join-Path $tmp 'nothing') 'Safe'
    Check 'fallback list without tweak files' ($none.Source -like '*fallback*' -and $none.Names.Count -gt 0 -and $none.Skipped.Count -eq 0)
    $tweaks = Join-Path $tmp 'tweaks'
    New-Item -ItemType Directory $tweaks | Out-Null
    [IO.File]::WriteAllText((Join-Path $tweaks 'a.json'), '[{"id":"a","profiles":["Lean"],"actions":[{"type":"appx","name":"Microsoft.BingNews"},{"type":"appx","name":"Microsoft.WindowsStore"}]},{"id":"b","profiles":["Safe"],"actions":[{"type":"registry"}]}]')
    $lean = Get-AppRemovalList $tweaks 'Lean'
    Check 'apps read from tweaks, Store protected' (($lean.Names -join ',') -eq 'Microsoft.BingNews' -and ($lean.Skipped -join ',') -eq 'Microsoft.WindowsStore')
    Check 'profile without apps removes none' ((Get-AppRemovalList $tweaks 'Safe').Names.Count -eq 0)
    foreach ($p in 'Safe', 'Gaming', 'Lean', 'Lite') {
        $real = Get-AppRemovalList (Join-Path $repo 'optimizer\tweaks') $p
        Check "real list ($p, $($real.Source), $($real.Names.Count) apps) has nothing protected" ($real.Skipped.Count -eq 0)
    }
    foreach ($n in 'Microsoft.XboxIdentityProvider', 'Microsoft.XboxGameOverlay', 'Microsoft.Windows.ShellExperienceHost', 'Microsoft.GamingServices', 'Microsoft.HEVCVideoExtension', 'Microsoft.DesktopAppInstaller', 'Microsoft.SecHealthUI') {
        Check "protected: $n" (Test-ProtectedApp $n)
    }

    # ---- features
    [IO.File]::WriteAllText((Join-Path $tweaks 'a.json'), '[{"id":"f","profiles":["Lean"],"actions":[{"type":"feature","name":"WorkFolders-Client","state":"Disabled"},{"type":"feature","name":"Windows-Defender-Default-Definitions","state":"Disabled"},{"type":"feature","name":"NetFx3","state":"Enabled"}]}]')
    Check 'features read from tweaks, protected ones left out' ((@(Get-FeatureOffList $tweaks 'Lean') -join ',') -eq 'WorkFolders-Client')
    Check 'features only from the chosen profile' (@(Get-FeatureOffList $tweaks 'Safe').Count -eq 0)
    Check 'real features (Lite)' ((@(Get-FeatureOffList (Join-Path $repo 'optimizer\tweaks') 'Lite') -join ',') -eq 'Printing-XPSServices-Features,WorkFolders-Client')

    # ---- file list
    $files = @(Get-SetupFileList $repo)
    $targets = @($files | ForEach-Object { $_.Target })
    foreach ($need in 'first-logon.ps1', 'install.ps1', 'back-to-normal\stop.ps1') { Check "file list has $need" ($targets -contains $need) }
    Check 'file list has the optimizer' ($targets -contains 'optimizer\DaniOS.ps1')
    Check 'file list sources exist' (-not ($files | Where-Object { -not (Test-Path -LiteralPath $_.Source -PathType Leaf) }))
    Check 'no Windows files, sources or tests in the list' (-not ($targets | Where-Object { $_ -match '(?i)\.(wim|esd|iso|rs)$|(^|\\)tests\\|target\\' }))

    # ---- first logon dry run
    $out = & powershell.exe -NoProfile -ExecutionPolicy Bypass -File (Join-Path $iso 'first-logon.ps1') -Profile Lean -WhatIf | Out-String
    Check 'first-logon dry run' ($LASTEXITCODE -eq 0 -and $out -match '-Apply -Profile Lean -Yes')
    $code = [IO.File]::ReadAllText((Join-Path $iso 'first-logon.ps1'))
    Check 'first-logon never restarts' ($code -notmatch '(?i)Restart-Computer|shutdown(\.exe)? /')

    # ---- forbidden content anywhere in iso\
    $all = (Get-ChildItem -LiteralPath $iso -Recurse -File | Where-Object { $_.DirectoryName -ne $PSScriptRoot } | ForEach-Object { [IO.File]::ReadAllText($_.FullName) }) -join "`n"
    Check 'no product key pattern' ($all -notmatch '\b[A-Z0-9]{5}(-[A-Z0-9]{5}){4}\b')
    Check 'no activation or requirement bypass' ($all -notmatch '(?i)slmgr|massgrave|kms38|BypassTPMCheck|BypassSecureBootCheck|AllowUpgradesWithUnsupported')
    Check 'no download from the internet' ($all -notmatch '(?i)Invoke-WebRequest|Invoke-RestMethod|DownloadFile|Start-BitsTransfer')
    Check 'no user folders in files' ($all -notmatch '(?i)C:\\Users\\')

    # ---- ISO writer (built-in IMAPI2FS) with dummy boot files
    $made = Join-Path $tmp 'made.iso'
    New-IsoWithImapi $mediaDir $made 'DANIOS'
    $bytes = [IO.File]::ReadAllBytes($made)
    $ascii = [Text.Encoding]::ASCII
    Check 'ISO written' ($bytes.Length -gt 34816)
    $record = 17 * 2048
    Check 'El Torito boot record' ($ascii.GetString($bytes, $record + 7, 23) -eq 'EL TORITO SPECIFICATION')
    $catalog = [BitConverter]::ToUInt32($bytes, $record + 71) * 2048
    Check 'BIOS entry: platform 0, bootable' ($bytes[$catalog + 1] -eq 0 -and $bytes[$catalog + 32] -eq 0x88)
    Check 'UEFI entry: platform 0xEF, bootable' ($bytes[$catalog + 65] -eq 0xEF -and $bytes[$catalog + 96] -eq 0x88)
    Check 'UDF present' ($ascii.GetString($bytes, 16 * 2048, 20 * 2048).Contains('NSR0'))
} finally {
    Remove-Item -LiteralPath $tmp -Recurse -Force
}
Write-Host "$($script:total - $script:fails) of $($script:total) passed"
if ($script:fails) { exit 1 }
